//! What the robot remembers across restarts, and how it is stored: as the 16 bytes of
//! `SettingsStruct` of the C++ firmware, so that either firmware reads what the other
//! stored.

use crate::climate::Scale;
use crate::dice::{THRESHOLD, Word, word};
use butterbot_phrases::Phrase;
use butterbot_protocol::{ActivityMode, BottomSensorMode, FrontSensorMode};

/// The stored settings.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    /// The scale in which the robot tells the temperature.
    pub scale: Scale,
    /// Time from flash to flash of the LED module's strobe, in seconds.
    pub strobe_period_s: f32,
    /// Time from breath to breath of the LED module, in seconds.
    pub breathe_period_s: f32,
    /// Whether the gas module was plugged in before and has its reference.
    pub gas_configured: bool,
    /// Use of the front distance sensor.
    pub front_sensor: FrontSensorMode,
    /// Use of the bottom distance sensor.
    pub bottom_sensor: BottomSensorMode,
    /// How much the robot does on its own.
    pub activity: ActivityMode,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            scale: Scale::Celsius,
            strobe_period_s: 0.4,
            breathe_period_s: 2.0,
            gas_configured: false,
            front_sensor: FrontSensorMode::On,
            bottom_sensor: BottomSensorMode::Reduced,
            activity: ActivityMode::Active,
        }
    }
}

impl Settings {
    /// The size of the stored settings, in bytes.
    pub const LEN: usize = 16;

    /// The bytes to store: a flag that is always set, the scale, two bytes of padding,
    /// the two periods as little-endian floats, then one byte per remaining setting.
    #[must_use]
    pub fn encode(&self) -> [u8; Self::LEN] {
        let mut bytes = [0; Self::LEN];

        bytes[0] = 1;
        bytes[1] = self.scale as u8;
        bytes[4..8].copy_from_slice(&self.strobe_period_s.to_le_bytes());
        bytes[8..12].copy_from_slice(&self.breathe_period_s.to_le_bytes());
        bytes[12] = u8::from(self.gas_configured);
        bytes[13] = self.front_sensor as u8;
        bytes[14] = self.bottom_sensor as u8;
        bytes[15] = self.activity as u8;

        bytes
    }

    /// Reads stored settings. Bytes that are missing, and values that mean nothing, give
    /// the default of that setting.
    #[must_use]
    pub fn decode(stored: &[u8]) -> Self {
        let default = Self::default();
        let mut bytes = default.encode();
        let len = stored.len().min(Self::LEN);

        bytes[..len].copy_from_slice(&stored[..len]);

        let period = |at: usize, default: f32| {
            let value =
                f32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]);

            if value.is_finite() && value > 0.0 {
                value
            } else {
                default
            }
        };

        Self {
            scale: match bytes[1] {
                1 => Scale::Fahrenheit,
                2 => Scale::Kelvin,
                _ => Scale::Celsius,
            },
            strobe_period_s: period(4, default.strobe_period_s),
            breathe_period_s: period(8, default.breathe_period_s),
            gas_configured: bytes[12] != 0,
            front_sensor: FrontSensorMode::from_wire(bytes[13].into())
                .unwrap_or(default.front_sensor),
            bottom_sensor: BottomSensorMode::from_wire(bytes[14].into())
                .unwrap_or(default.bottom_sensor),
            activity: ActivityMode::from_wire(bytes[15].into()).unwrap_or(default.activity),
        }
    }
}

/// What the robot says when its activity is set.
#[must_use]
pub fn activity_phrase(activity: ActivityMode) -> Phrase {
    match activity {
        ActivityMode::Off => Phrase::SettingsActivityOff,
        ActivityMode::Chill => Phrase::SettingsActivityChill,
        ActivityMode::Active => Phrase::SettingsActivityActive,
        ActivityMode::Hyper => Phrase::SettingsActivityHyper,
    }
}

/// What the robot says when the use of the front sensor is set.
#[must_use]
pub fn front_sensor_phrase(mode: FrontSensorMode) -> Phrase {
    match mode {
        FrontSensorMode::Off => Phrase::SettingsFrontSensorOff,
        FrontSensorMode::On => Phrase::SettingsFrontSensorOn,
    }
}

/// What the robot says when the use of the bottom sensor is set.
#[must_use]
pub fn bottom_sensor_phrase(mode: BottomSensorMode) -> Phrase {
    match mode {
        BottomSensorMode::Off => Phrase::SettingsBottomSensorOff,
        BottomSensorMode::Reduced => Phrase::SettingsBottomSensorReduced,
        BottomSensorMode::On => Phrase::SettingsBottomSensorOn,
    }
}

/// The activity a voice command asks for by its detail: 1 to 4. Detail 0 means that the
/// robot has to ask.
#[must_use]
pub fn activity_of_detail(detail: u8) -> Option<ActivityMode> {
    ActivityMode::from_wire(u32::from(detail).checked_sub(1)?)
}

/// The answers to the question how active the robot should be.
pub const ACTIVITIES: [Word<ActivityMode>; 5] = [
    word("off", "eF", "eF", THRESHOLD, ActivityMode::Off),
    word(
        "turn it off",
        "TkN gT eF",
        "eF",
        THRESHOLD,
        ActivityMode::Off,
    ),
    word("chill", "pgL", "pgL", THRESHOLD, ActivityMode::Chill),
    word("active", "aKTgV", "aKTgV", THRESHOLD, ActivityMode::Active),
    word("hyper", "hiPk", "hiPk", THRESHOLD, ActivityMode::Hyper),
];

/// The payload of the message about a changed setting (`SettingsChangeData` of the C++
/// firmware): the phrase and its wording.
#[must_use]
pub fn change_message(phrase: Phrase, wording: u8) -> [u8; 3] {
    let [low, high] = (phrase as u16).to_le_bytes();

    [low, high, wording]
}
