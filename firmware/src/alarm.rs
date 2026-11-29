//! The alarm module at work: a thread reads its motion sensor, drives its indicator
//! light, and reports motion while the alarm is armed.

use crate::threads::with_external_stacks;
use butterbot_behaviour::alarm::{Sensor, indicator};
use esp_idf_svc::hal::gpio::Gpio38;
use esp_idf_svc::sys;
use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;
use std::time::{Duration, Instant};

/// GPIO of the motion sensor (`CTRL_1`): high while it sees motion. The LED module uses
/// the same pin for its lights; only one of the two is plugged in at a time.
const SENSOR_PIN: i32 = 39;

/// GPIO of the indicator light of the module (`CTRL_2`): low shows red, high green.
const INDICATOR_PIN: i32 = 38;

/// Time between two readings of the sensor.
const EVERY: Duration = Duration::from_millis(20);

/// Stack of the thread, in bytes.
const STACK_BYTES: usize = 4 * 1024;

/// What the robot and the thread share.
#[derive(Default)]
struct Shared {
    /// Whether the alarm module is plugged in.
    plugged: AtomicBool,
    /// Whether the alarm is armed.
    armed: AtomicBool,
}

/// The handle of the alarm.
#[derive(Clone)]
pub struct Alarm(Arc<Shared>);

impl Alarm {
    /// Starts the thread. It takes the pin of the indicator; the pin of the sensor
    /// belongs to the LED module's lights while that module is plugged in.
    ///
    /// The receiver gets `true` when the armed sensor sees motion and `false` when the
    /// motion is over.
    ///
    /// # Errors
    ///
    /// Fails if the thread cannot be created.
    pub fn start(indicator_pin: Gpio38<'static>) -> io::Result<(Self, Receiver<bool>)> {
        let shared = Arc::new(Shared::default());
        let (motions, receiver) = channel();
        let builder = thread::Builder::new()
            .name("alarm".into())
            .stack_size(STACK_BYTES);
        let for_thread = Arc::clone(&shared);

        with_external_stacks(|| {
            builder.spawn(move || {
                run(&for_thread, &motions, indicator_pin);
            })
        })?;

        Ok((Self(shared), receiver))
    }

    /// Tells the thread whether the alarm module is plugged in. Taking it off disarms.
    pub fn set_plugged(&self, plugged: bool) {
        if !plugged {
            self.0.armed.store(false, Ordering::Relaxed);
        }

        self.0.plugged.store(plugged, Ordering::Relaxed);
    }

    /// Arms or disarms the alarm.
    pub fn arm(&self, armed: bool) {
        self.0.armed.store(armed, Ordering::Relaxed);
    }
}

/// Follows the module until nobody listens any more. The pin of the indicator is held so
/// that nothing else can take it; it is driven through its number.
fn run(shared: &Shared, motions: &Sender<bool>, _indicator_pin: Gpio38<'static>) {
    let started = Instant::now();
    let mut sensor: Option<Sensor> = None;
    let mut motion_since: Option<Instant> = None;
    let mut was_armed = false;

    loop {
        thread::sleep(EVERY);

        let plugged = shared.plugged.load(Ordering::Relaxed);
        let armed = shared.armed.load(Ordering::Relaxed);

        if plugged != sensor.is_some() {
            connect(plugged);
            sensor = plugged.then(|| Sensor::new(level()));
            motion_since = None;
        }

        let Some(sensor) = sensor.as_mut() else {
            continue;
        };

        // Motion from before the alarm was armed is no intruder.
        if armed != was_armed {
            was_armed = armed;
            motion_since = None;
        }

        let now = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);

        if let Some(active) = sensor.update(level(), now)
            && armed
        {
            log::info!("alarm: motion {active}");
            motion_since = active.then(Instant::now);

            if motions.send(active).is_err() {
                return;
            }
        }

        let motion_for = motion_since
            .map(|since| u64::try_from(since.elapsed().as_millis()).unwrap_or(u64::MAX));

        set_indicator(indicator(armed, motion_for));
    }
}

/// Whether the sensor pin is high.
fn level() -> bool {
    // SAFETY: plain read of a pin that is an input.
    unsafe { sys::gpio_get_level(SENSOR_PIN) != 0 }
}

/// Switches the indicator.
fn set_indicator(on: bool) {
    // SAFETY: plain write to a pin this thread owns.
    unsafe { sys::gpio_set_level(INDICATOR_PIN, u32::from(on)) };
}

/// Sets the two pins up for the module, or lets go of them when it is taken off.
fn connect(plugged: bool) {
    let (pull, direction) = if plugged {
        (
            sys::gpio_pull_mode_t_GPIO_PULLDOWN_ONLY,
            sys::gpio_mode_t_GPIO_MODE_OUTPUT,
        )
    } else {
        (
            sys::gpio_pull_mode_t_GPIO_FLOATING,
            sys::gpio_mode_t_GPIO_MODE_INPUT,
        )
    };

    // SAFETY: plain GPIO calls. The sensor pin is an input whenever the LED module is
    // not plugged in; the indicator pin belongs to this thread. Level before direction,
    // so the indicator starts dark.
    unsafe {
        sys::gpio_set_pull_mode(SENSOR_PIN, pull);
        sys::gpio_set_level(INDICATOR_PIN, 0);
        sys::gpio_set_direction(INDICATOR_PIN, direction);
    }
}
