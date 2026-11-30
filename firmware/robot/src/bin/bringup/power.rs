//! The power button and switching the robot off.

pub use butterbot_firmware::power::off;
#[cfg(feature = "power-button-check")]
use esp_idf_svc::sys;
use std::time::{Duration, Instant};

/// How long the button has to be held to switch the robot off.
const HOLD: Duration = Duration::from_secs(2);

/// How long after power-on the button has to stay held for the robot to stay on.
#[cfg(feature = "power-button-check")]
const POWER_ON_HOLD: Duration = Duration::from_secs(1);

/// Presses shorter than this are contact bounce.
const BOUNCE: Duration = Duration::from_millis(30);

/// What the button did since the last update.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Press {
    /// Nothing.
    None,
    /// The button was pressed and released again.
    Short,
    /// The button is held for [`HOLD`]. Reported once per press.
    Hold,
}

/// Turns the level of the power button into presses.
pub struct Button {
    /// `false` until the button was seen released. On battery the robot boots with the
    /// button still held from switching it on, and that press must not count.
    armed: bool,
    /// When the current press began; `None` while released.
    pressed_since: Option<Instant>,
    /// `true` once the current press was reported as [`Press::Hold`].
    hold_reported: bool,
}

impl Button {
    /// Creates the button state. Presses count after the button was released once.
    pub const fn new() -> Self {
        Self {
            armed: false,
            pressed_since: None,
            hold_reported: false,
        }
    }

    /// Takes the current level of the button and reports what happened.
    pub fn update(&mut self, pressed: bool, now: Instant) -> Press {
        if !self.armed {
            self.armed = !pressed;
            return Press::None;
        }

        match (self.pressed_since, pressed) {
            (None, true) => {
                self.pressed_since = Some(now);
                Press::None
            }
            (Some(since), true) if !self.hold_reported && now - since >= HOLD => {
                self.hold_reported = true;
                Press::Hold
            }
            (Some(since), false) => {
                let short = !self.hold_reported && now - since >= BOUNCE;
                self.pressed_since = None;
                self.hold_reported = false;

                if short { Press::Short } else { Press::None }
            }
            _ => Press::None,
        }
    }
}

/// Switches the robot off again unless the power button stays held for [`POWER_ON_HOLD`]
/// after power-on, so that a bump against the button does not start the robot.
///
/// The time counts from the start of the chip, not from this call: the boot itself already
/// took a good part of it.
#[cfg(feature = "power-button-check")]
pub fn confirm_power_on(mut pressed: impl FnMut() -> bool) {
    while uptime() < POWER_ON_HOLD {
        if !pressed() {
            log::info!("power button released after {:?}, not starting", uptime());
            off(pressed);
        }

        std::thread::sleep(Duration::from_millis(10));
    }
}

/// The time since the chip started.
///
/// Taken from the log clock, which counts from the start of the bootloader. The system timer
/// would miss the boot: it starts shortly before the application does.
#[cfg(feature = "power-button-check")]
fn uptime() -> Duration {
    // SAFETY: plain query of the log timestamp, valid at any time.
    let millis = unsafe { sys::esp_log_timestamp() };

    Duration::from_millis(u64::from(millis))
}
