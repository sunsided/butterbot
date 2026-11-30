//! What happens to the robot off the ground: a thread watches the sensor under the robot
//! and, while that sees no ground, reads the accelerometer and works out whether the
//! robot was picked up, shaken, or lies on a side.

use crate::base::{Base, BusDevice};
use crate::threads::with_external_stacks;
use butterbot_base_board::{Event, ProximitySensor, ProximityState};
use butterbot_behaviour::drive::Surroundings;
use butterbot_behaviour::motion::{Lifted, Motion};
use butterbot_protocol::BottomSensorMode;
use sc7a20::{FIFO_DEPTH, Sample, Sc7a20};
use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;
use std::time::{Duration, Instant};

/// How often the thread looks for reports of the base board while the robot stands.
const GROUND_EVERY: Duration = Duration::from_millis(100);

/// How long the accelerometer collects samples for one batch.
const BATCH_EVERY: Duration = Duration::from_millis(320);

/// Stack of the thread, in bytes.
const STACK_BYTES: usize = 6 * 1024;

/// How the sensor under the robot is used; the robot changes it with the settings.
#[derive(Clone)]
pub struct BottomSensor(Arc<AtomicU8>);

impl BottomSensor {
    /// The use of the sensor, to begin with.
    #[must_use]
    pub fn new(mode: BottomSensorMode) -> Self {
        Self(Arc::new(AtomicU8::new(mode as u8)))
    }

    /// Changes the use of the sensor.
    pub fn set(&self, mode: BottomSensorMode) {
        self.0.store(mode as u8, Ordering::Relaxed);
    }

    /// The use of the sensor.
    #[must_use]
    pub fn get(&self) -> BottomSensorMode {
        BottomSensorMode::from_wire(self.0.load(Ordering::Relaxed).into())
            .unwrap_or(BottomSensorMode::Reduced)
    }
}

/// A sensor that has not reported, in [`Ground`].
const UNKNOWN: u8 = 0;

/// A sensor that sees something close, in [`Ground`].
const COVERED: u8 = 1;

/// A sensor that sees nothing close, in [`Ground`].
const UNCOVERED: u8 = 2;

/// What the thread knows about the ground and what is in front of the robot, for the
/// routines in which the robot drives.
#[derive(Clone, Default)]
pub struct Ground(Arc<GroundState>);

/// What [`Ground`] shares.
#[derive(Default)]
struct GroundState {
    /// What the sensor to the front sees.
    front: AtomicU8,
    /// What the sensor under the robot sees.
    bottom: AtomicU8,
    /// Whether the robot counts as off the ground.
    lifted: AtomicBool,
    /// How many full readings of the sensors came so far.
    readings: AtomicU32,
}

impl Ground {
    /// What the two sensors saw last.
    #[must_use]
    pub fn surroundings(&self) -> Surroundings {
        let covered = |sensor: &AtomicU8| match sensor.load(Ordering::Relaxed) {
            COVERED => Some(true),
            UNCOVERED => Some(false),
            _ => None,
        };

        Surroundings {
            front_covered: covered(&self.0.front),
            bottom_covered: covered(&self.0.bottom),
        }
    }

    /// Whether the robot counts as off the ground.
    #[must_use]
    pub fn is_lifted(&self) -> bool {
        self.0.lifted.load(Ordering::Relaxed)
    }

    /// How many full readings of the sensors came so far; a change tells that a
    /// requested reading arrived.
    #[must_use]
    pub fn readings(&self) -> u32 {
        self.0.readings.load(Ordering::Relaxed)
    }

    /// Notes what a sensor sees.
    fn note(sensor: &AtomicU8, state: ProximityState) {
        let value = match state {
            ProximityState::Covered => COVERED,
            ProximityState::Uncovered => UNCOVERED,
            ProximityState::Unknown => UNKNOWN,
        };

        sensor.store(value, Ordering::Relaxed);
    }
}

/// What the thread needs of the hardware.
///
/// One value instead of four arguments on purpose: with four, the last one arrived as
/// garbage on the robot (Rust `esp` toolchain 1.97 for Xtensa; it was the first argument
/// passed on the stack instead of in a register).
pub struct Sensors {
    /// The base, for its distance sensors.
    pub base: Base,
    /// What the base board reports.
    pub base_events: Receiver<Event>,
    /// The accelerometer.
    pub accelerometer: Sc7a20<BusDevice>,
    /// How the sensor under the robot is used.
    pub bottom_sensor: BottomSensor,
    /// Where the thread notes what the sensors see.
    pub ground: Ground,
}

/// What the thread works with.
struct Watch {
    /// The base, for its distance sensors.
    base: Base,
    /// What the base board reports.
    base_events: Receiver<Event>,
    /// The accelerometer.
    accelerometer: Sc7a20<BusDevice>,
    /// Where the thread reports.
    motions: Sender<Motion>,
    /// Whether the sensor under the robot sees no ground.
    lifted: bool,
    /// How the sensor under the robot is used.
    bottom_sensor: BottomSensor,
    /// Where the thread notes what the sensors see.
    ground: Ground,
}

/// Starts the thread. It takes everything the base board reports; reports other than
/// those of the sensor under the robot are only logged.
///
/// # Errors
///
/// Fails if the thread cannot be created.
pub fn watch(sensors: Sensors) -> io::Result<Receiver<Motion>> {
    let (motions, receiver) = channel();
    let mut watch = Watch {
        base: sensors.base,
        base_events: sensors.base_events,
        accelerometer: sensors.accelerometer,
        motions,
        lifted: false,
        bottom_sensor: sensors.bottom_sensor,
        ground: sensors.ground,
    };
    let builder = thread::Builder::new()
        .name("motion".into())
        .stack_size(STACK_BYTES);

    with_external_stacks(|| builder.spawn(move || watch.run()))?;

    Ok(receiver)
}

impl Watch {
    /// Watches until nobody listens any more.
    fn run(&mut self) {
        let started = Instant::now();

        self.base.watch_proximity();

        loop {
            thread::sleep(GROUND_EVERY);
            self.take_reports();

            if self.lifted && !self.off_the_ground(started) {
                return;
            }
        }
    }

    /// Takes what the base board reported and notes whether the robot is off the ground.
    fn take_reports(&mut self) {
        for event in self.base_events.try_iter() {
            log::info!("base board: {event:?}");

            match event {
                Event::ProximityReading { front, bottom } => {
                    Ground::note(&self.ground.0.front, front);
                    Ground::note(&self.ground.0.bottom, bottom);
                    self.ground.0.readings.fetch_add(1, Ordering::Relaxed);

                    if bottom != ProximityState::Unknown {
                        self.lifted = bottom == ProximityState::Uncovered;
                    }
                }
                Event::ProximityChange { sensor, covered } => {
                    let (noted, state) = match sensor {
                        ProximitySensor::Front => (&self.ground.0.front, covered),
                        ProximitySensor::Bottom => (&self.ground.0.bottom, covered),
                    };

                    noted.store(if state { COVERED } else { UNCOVERED }, Ordering::Relaxed);

                    if sensor == ProximitySensor::Bottom {
                        self.lifted = !covered;
                    }
                }
                _ => {}
            }
        }

        // With the sensor switched off, the robot always counts as on the ground.
        if self.bottom_sensor.get() == BottomSensorMode::Off {
            self.lifted = false;
        }

        self.ground.0.lifted.store(self.lifted, Ordering::Relaxed);
    }

    /// Follows the robot while it is off the ground. Returns `false` if nobody listens
    /// any more.
    fn off_the_ground(&mut self, started: Instant) -> bool {
        if let Err(error) = self.accelerometer.start_fifo() {
            log::error!("cannot start the accelerometer: {error:?}");
            self.lifted = false;
            return true;
        }

        log::info!("off the ground");

        let trusted = self.bottom_sensor.get() == BottomSensorMode::On;
        let mut lifted = Lifted::new(millis_since(started), trusted);
        let mut samples = [Sample::default(); FIFO_DEPTH];
        let mut listening = true;

        while self.lifted && listening {
            thread::sleep(BATCH_EVERY);
            self.take_reports();

            if !self.lifted {
                break;
            }

            let Ok(count) = self.accelerometer.read_fifo(&mut samples) else {
                continue;
            };

            let batch = samples.map(|sample| [sample.x, sample.y, sample.z]);
            let outcome = lifted.batch(&batch[..count], millis_since(started));
            let shaken = outcome.shaken.then_some(Motion::Shake);

            for motion in shaken.into_iter().chain(outcome.motion) {
                log::info!("motion: {motion:?}");
                listening &= self.motions.send(motion).is_ok();
            }

            if outcome.put_down {
                self.lifted = false;
                self.base.rebaseline_proximity();
            }
        }

        log::info!("on the ground");

        if let Err(error) = self.accelerometer.stop_fifo() {
            log::warn!("cannot stop the accelerometer: {error:?}");
        }

        listening
    }
}

/// The milliseconds since `started`.
fn millis_since(started: Instant) -> u64 {
    u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX)
}
