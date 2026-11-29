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
use esp_idf_svc::sys;
use std::io;
use std::sync::atomic::{AtomicBool, AtomicI8, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

/// The main I²C bus, shared between the chips on it.
pub type SharedBus = &'static Mutex<I2cDriver<'static>>;

/// One chip's access to the shared bus.
pub type BusDevice = MutexDevice<'static, I2cDriver<'static>>;

/// Makes the main I²C bus shareable. The bus lives as long as the program.
#[must_use]
pub fn share(bus: I2cDriver<'static>) -> SharedBus {
    Box::leak(Box::new(Mutex::new(bus)))
}

/// GPIO of the data line of the main I²C bus.
const BUS_DATA_PIN: i32 = 47;

/// GPIO of the clock line of the main I²C bus.
const BUS_CLOCK_PIN: i32 = 48;

/// Frees the main I²C bus before its driver starts. A chip that was cut off in the
/// middle of a transfer, for example by a restart of this firmware, keeps the data line
/// low and blocks every transfer; clock pulses let it finish. Returns whether both lines
/// are high afterwards.
#[must_use]
pub fn free_bus() -> bool {
    let levels = || {
        // SAFETY: plain reads of pins that are inputs here.
        unsafe {
            (
                sys::gpio_get_level(BUS_DATA_PIN),
                sys::gpio_get_level(BUS_CLOCK_PIN),
            )
        }
    };

    // SAFETY: the pins are free until the I²C driver takes them; open drain with pull-ups
    // is how the bus is driven anyway. The calls only fail for pins that do not exist.
    unsafe {
        for pin in [BUS_DATA_PIN, BUS_CLOCK_PIN] {
            sys::gpio_reset_pin(pin);
            sys::gpio_set_level(pin, 1);
            sys::gpio_set_direction(pin, sys::gpio_mode_t_GPIO_MODE_INPUT_OUTPUT_OD);
            sys::gpio_set_pull_mode(pin, sys::gpio_pull_mode_t_GPIO_PULLUP_ONLY);
        }
    }

    thread::sleep(Duration::from_millis(1));

    let before = levels();

    if before != (1, 1) {
        for _ in 0..32 {
            // SAFETY: as above.
            unsafe { sys::gpio_set_level(BUS_CLOCK_PIN, 0) };
            thread::sleep(Duration::from_millis(1));
            // SAFETY: as above.
            unsafe { sys::gpio_set_level(BUS_CLOCK_PIN, 1) };
            thread::sleep(Duration::from_millis(1));
        }

        log::warn!(
            "I2C bus was blocked: data and clock read {before:?}, after clock pulses {:?}",
            levels()
        );
    }

    let free = levels() == (1, 1);

    // SAFETY: as above; hands the pins back in their reset state.
    unsafe {
        sys::gpio_reset_pin(BUS_DATA_PIN);
        sys::gpio_reset_pin(BUS_CLOCK_PIN);
    }

    free
}

/// Time between two repeats of the motor command.
const KEEP_ALIVE: Duration = Duration::from_millis(MOTOR_KEEP_ALIVE_MS as u64);

/// How long the base board needs to stop watching its distance sensors.
const PROXIMITY_SETTLE: Duration = Duration::from_millis(3);

/// How often the thread looks whether something is due.
const TICK: Duration = Duration::from_millis(10);

/// How long after a change of the motor speeds the distance sensors take a new
/// reference: running motors change what the sensors read.
const REBASELINE_AFTER: Duration = Duration::from_millis(100);

/// GPIO of the line the base board holds high while it has something to report
/// (`MOTOR_BRD_INT`).
const EVENTS_PIN: i32 = 20;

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
    /// Whether the base board watches its distance sensors.
    scanning: AtomicBool,
    /// Whether the reference of the distance sensors stays when the motors change. It
    /// does while the sensor under the robot guards against the end of the ground, which
    /// a new reference would interrupt.
    keep_baseline: AtomicBool,
    /// When the distance sensors are to take a new reference.
    rebaseline_at: Mutex<Option<Instant>>,
}

impl Shared {
    /// Sends the commanded speeds to the base board.
    fn command(&self) {
        let (left, right) = (
            self.left.load(Ordering::Relaxed),
            self.right.load(Ordering::Relaxed),
        );
        let mut board = self.board.lock().unwrap_or_else(PoisonError::into_inner);

        // A failed command is not sent again at once: the thread repeats it anyway, and
        // the base board stops the motors by itself when nothing comes.
        if let Err(error) = board.set_motors(left, right) {
            log::error!("cannot command the motors: {error:?}");
        }
    }

    /// Changes the commanded speeds. Unless the reference of the distance sensors is to
    /// stay, the base board stops watching them for the change and takes a new
    /// reference a moment later, as the C++ firmware does.
    fn change_speeds(&self, left: i8, right: i8) {
        let unchanged = self.left.swap(left, Ordering::Relaxed) == left;
        let unchanged = (self.right.swap(right, Ordering::Relaxed) == right) && unchanged;

        if unchanged {
            return;
        }

        let rebaseline =
            self.scanning.load(Ordering::Relaxed) && !self.keep_baseline.load(Ordering::Relaxed);

        if rebaseline {
            let mut board = self.board.lock().unwrap_or_else(PoisonError::into_inner);

            if let Err(error) = board.set_proximity_scanning(false) {
                log::warn!("cannot pause the distance sensors: {error:?}");
            }

            thread::sleep(PROXIMITY_SETTLE);
        }

        self.command();

        if rebaseline {
            let mut at = self
                .rebaseline_at
                .lock()
                .unwrap_or_else(PoisonError::into_inner);

            *at = Some(Instant::now() + REBASELINE_AFTER);
        }
    }

    /// Makes the distance sensors take a new reference, if they are watched.
    fn rebaseline(&self) {
        if !self.scanning.load(Ordering::Relaxed) {
            return;
        }

        let mut board = self.board.lock().unwrap_or_else(PoisonError::into_inner);
        let stopped = board.set_proximity_scanning(false);

        thread::sleep(PROXIMITY_SETTLE);

        if let Err(error) = stopped.and_then(|()| board.set_proximity_scanning(true)) {
            log::error!("cannot restart the distance sensors: {error:?}");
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
            scanning: AtomicBool::new(false),
            keep_baseline: AtomicBool::new(false),
            rebaseline_at: Mutex::new(None),
        });
        let events_pin = sys::gpio_config_t {
            pin_bit_mask: 1 << EVENTS_PIN,
            mode: sys::gpio_mode_t_GPIO_MODE_INPUT,
            pull_down_en: sys::gpio_pulldown_t_GPIO_PULLDOWN_ENABLE,
            ..Default::default()
        };

        // SAFETY: the configuration is valid and lives for the call; nothing else uses
        // the pin.
        sys::esp!(unsafe { sys::gpio_config(&raw const events_pin) })
            .map_err(|error| Error::Board(error.to_string()))?;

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
        self.shared.change_speeds(left, right);
    }

    /// Sets whether the reference of the distance sensors stays when the motors change;
    /// it should while the sensor under the robot alone guards against the end of the
    /// ground.
    pub fn keep_baseline(&self, keep: bool) {
        self.shared.keep_baseline.store(keep, Ordering::Relaxed);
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

        match asked {
            Ok(()) => self.shared.scanning.store(true, Ordering::Relaxed),
            Err(error) => log::error!("cannot watch the distance sensors: {error:?}"),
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
        self.shared.rebaseline();
    }
}

/// The loop of the thread: repeats the motor command while the motors run, and passes on
/// what the base board reports. Ends when nobody listens for reports any more.
fn run(shared: &Shared, events: &Sender<Event>) {
    let mut commanded = Instant::now();

    loop {
        thread::sleep(TICK);

        let moving =
            shared.left.load(Ordering::Relaxed) != 0 || shared.right.load(Ordering::Relaxed) != 0;

        if moving && commanded.elapsed() >= KEEP_ALIVE {
            shared.command();
            commanded = Instant::now();
        }

        let due = {
            let mut at = shared
                .rebaseline_at
                .lock()
                .unwrap_or_else(PoisonError::into_inner);

            at.take_if(|at| Instant::now() >= *at).is_some()
        };

        if due {
            shared.rebaseline();
        }

        // SAFETY: plain read of a pin that `Base::start` made an input.
        if unsafe { sys::gpio_get_level(EVENTS_PIN) } == 0 {
            continue;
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
