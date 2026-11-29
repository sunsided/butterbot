//! The base board at work: the motors and the sensors under the robot.
//!
//! The base board stops the motors unless their command is repeated in time. A thread of its
//! own does that, so that whoever drives may block, for example while the robot speaks. The
//! same thread collects what the base board reports.

use crate::threads::with_external_stacks;
use butterbot_base_board::{BaseBoard, ChargingState, Event, MAX_EVENTS, MOTOR_KEEP_ALIVE_MS};
use embedded_hal_bus::i2c::MutexDevice;
use esp_idf_svc::hal::delay::FreeRtos;
use esp_idf_svc::hal::i2c::I2cDriver;
use std::io;
use std::sync::atomic::{AtomicI8, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

/// The main I²C bus, shared between the chips on it.
pub type SharedBus = &'static Mutex<I2cDriver<'static>>;

/// One chip's access to the shared bus.
pub type BusDevice = MutexDevice<'static, I2cDriver<'static>>;

/// Makes the main I²C bus shareable. The bus lives as long as the program.
#[must_use]
pub fn share(bus: I2cDriver<'static>) -> SharedBus {
    Box::leak(Box::new(Mutex::new(bus)))
}

/// Time between two repeats of the motor command.
const KEEP_ALIVE: Duration = Duration::from_millis(MOTOR_KEEP_ALIVE_MS as u64);

/// How long the base board needs to stop watching its distance sensors.
const PROXIMITY_SETTLE: Duration = Duration::from_millis(3);

/// Stack of the thread, in bytes.
const STACK_SIZE: usize = 4 * 1024;

/// Why the base did not start.
#[derive(Debug)]
pub enum Error {
    /// The base board does not answer as expected.
    Board(String),
    /// The thread cannot be created.
    Thread(io::Error),
}

impl core::fmt::Display for Error {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Board(error) => write!(f, "base board: {error}"),
            Self::Thread(error) => write!(f, "base board thread: {error}"),
        }
    }
}

impl std::error::Error for Error {}

/// What the handles and the thread share.
struct Shared {
    /// The base board.
    board: Mutex<BaseBoard<BusDevice>>,
    /// The speed the left motor is commanded to, -100 to 100.
    left: AtomicI8,
    /// The speed the right motor is commanded to, -100 to 100.
    right: AtomicI8,
}

impl Shared {
    /// Sends the commanded speeds to the base board.
    fn command(&self) {
        let (left, right) = (
            self.left.load(Ordering::Relaxed),
            self.right.load(Ordering::Relaxed),
        );
        let mut board = self.board.lock().unwrap_or_else(PoisonError::into_inner);

        if let Err(error) = board.set_motors(left, right) {
            log::error!("cannot command the motors: {error:?}");
        }
    }
}

/// Handle to the base. Cheap to clone; all clones command the same motors.
#[derive(Clone)]
pub struct Base {
    /// What this handle shares with the thread.
    shared: Arc<Shared>,
}

impl Base {
    /// Resets the base board, which stops the motors, and starts the thread that keeps motor
    /// commands alive. Returns the handle and what the base board reports from now on.
    ///
    /// # Errors
    ///
    /// See [`Error`].
    pub fn start(bus: SharedBus) -> Result<(Self, Receiver<Event>), Error> {
        let mut board = BaseBoard::new(MutexDevice::new(bus));

        board
            .reset(&mut FreeRtos)
            .map_err(|error| Error::Board(format!("{error:?}")))?;

        let shared = Arc::new(Shared {
            board: Mutex::new(board),
            left: AtomicI8::new(0),
            right: AtomicI8::new(0),
        });
        let (events, receiver) = channel();
        let for_thread = Arc::clone(&shared);

        let builder = thread::Builder::new()
            .name("base".into())
            .stack_size(STACK_SIZE);

        with_external_stacks(|| builder.spawn(move || run(&for_thread, &events)))
            .map_err(Error::Thread)?;

        Ok((Self { shared }, receiver))
    }

    /// Commands the motors, each from -100 (full speed backwards) to 100. The command holds
    /// until the next one; `(0, 0)` stops.
    pub fn set_speeds(&self, left: i8, right: i8) {
        self.shared.left.store(left, Ordering::Relaxed);
        self.shared.right.store(right, Ordering::Relaxed);
        self.shared.command();
    }

    /// Stops the motors.
    pub fn stop(&self) {
        self.set_speeds(0, 0);
    }

    /// Whether the charger is connected and what the battery does on it. `None` if the
    /// base board does not answer.
    #[must_use]
    pub fn charging_state(&self) -> Option<ChargingState> {
        let mut board = self
            .shared
            .board
            .lock()
            .unwrap_or_else(PoisonError::into_inner);

        board.charging_state().ok()
    }

    /// Whether the robot is off the charger. If the base board does not answer, it counts
    /// as off the charger, as in the C++ firmware.
    #[must_use]
    pub fn is_unplugged(&self) -> bool {
        let mut board = self
            .shared
            .board
            .lock()
            .unwrap_or_else(PoisonError::into_inner);

        !matches!(
            board.charging_state(),
            Ok(ChargingState::Charging | ChargingState::Full)
        )
    }

    /// Makes the base board report when one of its distance sensors sees something else,
    /// and asks what they see now.
    pub fn watch_proximity(&self) {
        let mut board = self
            .shared
            .board
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let asked = board
            .set_proximity_scanning(true)
            .and_then(|()| board.request_proximity_state());

        if let Err(error) = asked {
            log::error!("cannot watch the distance sensors: {error:?}");
        }
    }

    /// Asks the base board what its distance sensors see; it answers with a report.
    pub fn request_proximity(&self) {
        let mut board = self
            .shared
            .board
            .lock()
            .unwrap_or_else(PoisonError::into_inner);

        if let Err(error) = board.request_proximity_state() {
            log::warn!("cannot ask the distance sensors: {error:?}");
        }
    }

    /// Makes the base board take what its distance sensors see now as the normal state:
    /// stops the watching, and starts it again.
    pub fn rebaseline_proximity(&self) {
        let mut board = self
            .shared
            .board
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let stopped = board.set_proximity_scanning(false);

        thread::sleep(PROXIMITY_SETTLE);

        if let Err(error) = stopped.and_then(|()| board.set_proximity_scanning(true)) {
            log::error!("cannot restart the distance sensors: {error:?}");
        }
    }
}

/// The loop of the thread: repeats the motor command while the motors run, and passes on
/// what the base board reports. Ends when nobody listens for reports any more.
fn run(shared: &Shared, events: &Sender<Event>) {
    loop {
        thread::sleep(KEEP_ALIVE);

        let moving =
            shared.left.load(Ordering::Relaxed) != 0 || shared.right.load(Ordering::Relaxed) != 0;

        if moving {
            shared.command();
        }

        let mut reported = [Event::Unknown([0; Event::WIRE_LEN]); MAX_EVENTS];
        let count = {
            let mut board = shared.board.lock().unwrap_or_else(PoisonError::into_inner);

            board.read_events(&mut reported)
        };

        match count {
            Ok(count) => {
                for event in &reported[..count] {
                    if events.send(*event).is_err() {
                        return;
                    }
                }
            }
            Err(error) => log::warn!("cannot read the base board events: {error:?}"),
        }
    }
}
