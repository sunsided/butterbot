//! The alarm module: a motion sensor that, once armed by voice, makes the robot call out
//! an intruder, and an indicator light on the module.

use butterbot_phrases::Phrase;

/// How long the sensor has to stay quiet after its last change before the new level
/// counts, in milliseconds.
const DEBOUNCE_MS: u64 = 200;

/// How long the indicator is on, and then off, while the sensor sees motion, in
/// milliseconds.
const BLINK_MS: u64 = 500;

/// Turns the raw level of the motion sensor into settled changes.
#[derive(Debug, Clone)]
pub struct Sensor {
    /// The level at the last reading.
    raw: bool,
    /// When the raw level last changed, in milliseconds; `None` once that change was
    /// dealt with.
    changed_at_ms: Option<u64>,
    /// The settled level: whether the sensor sees motion.
    active: bool,
}

impl Sensor {
    /// A sensor that starts at `level`, which is no news.
    #[must_use]
    pub fn new(level: bool) -> Self {
        Self {
            raw: level,
            changed_at_ms: None,
            active: level,
        }
    }

    /// Takes a reading at `now_ms`. Returns the new settled level when it changed.
    pub fn update(&mut self, level: bool, now_ms: u64) -> Option<bool> {
        if level != self.raw {
            self.raw = level;
            self.changed_at_ms = Some(now_ms);
            return None;
        }

        let since = self.changed_at_ms?;

        if now_ms.saturating_sub(since) < DEBOUNCE_MS {
            return None;
        }

        self.changed_at_ms = None;

        if level == self.active {
            return None;
        }

        self.active = level;

        Some(level)
    }
}

/// Whether the indicator of the module is lit: dark while the alarm is off, lit while it
/// is armed, blinking since `motion_for_ms` while the sensor sees motion.
#[must_use]
pub fn indicator(armed: bool, motion_for_ms: Option<u64>) -> bool {
    match motion_for_ms {
        _ if !armed => false,
        Some(elapsed) => elapsed % (2 * BLINK_MS) < BLINK_MS,
        None => true,
    }
}

/// What the robot says when the sensor sees motion, or sees none any more.
#[must_use]
pub fn intruder_phrase(detected: bool) -> Phrase {
    if detected {
        Phrase::IntruderYes
    } else {
        Phrase::IntruderNo
    }
}

/// What the robot answers when it is told to arm or disarm the alarm.
#[must_use]
pub fn command_phrase(arm: bool, missing: bool) -> Phrase {
    match (missing, arm) {
        (true, _) => Phrase::PIRModuleMissing,
        (false, true) => Phrase::IntruderDetectionOn,
        (false, false) => Phrase::IntruderDetectionOff,
    }
}

/// The payload of the messages to the controller about the alarm: the wording and a
/// flag. The flag is "detected" for an intruder (`IntruderData` of the C++ firmware) and
/// "module missing" for a command (`PIRModuleData`).
#[must_use]
pub fn message(wording: u8, flag: bool) -> [u8; 2] {
    [wording, u8::from(flag)]
}
