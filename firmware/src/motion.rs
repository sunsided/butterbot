//! What happens to the robot off the ground: a thread watches the sensor under the robot
//! and, while that sees no ground, reads the accelerometer and works out whether the
//! robot was picked up, shaken, or lies on a side.

use crate::base::{Base, BusDevice};
use crate::threads::with_external_stacks;
use butterbot_base_board::{Event, ProximitySensor, ProximityState};
use butterbot_behaviour::motion::{Lifted, Motion};
use sc7a20::{FIFO_DEPTH, Sample, Sc7a20};
use std::io;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;
use std::time::{Duration, Instant};

/// How often the thread looks for reports of the base board while the robot stands.
const GROUND_EVERY: Duration = Duration::from_millis(100);

/// How long the accelerometer collects samples for one batch.
const BATCH_EVERY: Duration = Duration::from_millis(320);

/// Stack of the thread, in bytes.
const STACK_BYTES: usize = 6 * 1024;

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
}

/// Starts the thread. It takes everything the base board reports; reports other than
/// those of the sensor under the robot are only logged.
///
/// # Errors
///
/// Fails if the thread cannot be created.
pub fn watch(
    base: Base,
    base_events: Receiver<Event>,
    accelerometer: Sc7a20<BusDevice>,
) -> io::Result<Receiver<Motion>> {
    let (motions, receiver) = channel();
    let mut watch = Watch {
        base,
        base_events,
        accelerometer,
        motions,
        lifted: false,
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
                Event::ProximityReading { bottom, .. } if bottom != ProximityState::Unknown => {
                    self.lifted = bottom == ProximityState::Uncovered;
                }
                Event::ProximityChange {
                    sensor: ProximitySensor::Bottom,
                    covered,
                } => self.lifted = !covered,
                _ => {}
            }
        }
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

        let mut lifted = Lifted::new(millis_since(started), false);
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
