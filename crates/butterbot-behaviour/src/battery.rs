//! The battery: how full it is, worked out from the voltage at the ADC as `Battery` of
//! the C++ firmware does, and what the robot says and tells the controller about it.

use butterbot_phrases::Phrase;

/// Ratio of the voltage divider in front of the ADC.
const DIVIDER: f32 = 4.0;

/// Correction of a reading before calibration, in mV.
const DEFAULT_OFFSET_MV: f32 = 50.0;

/// What the 2.5 V reference reads on a perfect board, in mV.
const REFERENCE_MV: f32 = 2_500.0;

/// The reading at which the battery counts as empty, in mV.
const EMPTY_MV: f32 = 3_550.0;

/// The reading at which the battery counts as full, in mV.
const FULL_MV: f32 = 4_100.0;

/// How much a new reading counts against the ones before.
const SMOOTHING: f32 = 0.2;

/// The charge in percent at which each level begins, and the end of the last one.
const LIMITS: [i32; 8] = [0, 4, 15, 30, 50, 70, 90, 100];

/// How far the charge must pass a limit before the level changes, in percent.
const MARGIN: i32 = 3;

/// How full the battery is, in the numbering of the messages to the controller.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u8)]
pub enum Level {
    /// Under 4 %: the robot has to switch off.
    Critical = 0,
    /// Under 15 %: the robot warns.
    VeryLow = 1,
    /// Under 30 %.
    Low = 2,
    /// Under 50 %.
    Mid = 3,
    /// Under 70 %.
    High = 4,
    /// Under 90 %.
    VeryHigh = 5,
    /// 90 % and more.
    Full = 6,
}

impl Level {
    /// All levels, lowest first.
    const ALL: [Self; 7] = [
        Self::Critical,
        Self::VeryLow,
        Self::Low,
        Self::Mid,
        Self::High,
        Self::VeryHigh,
        Self::Full,
    ];

    /// The level a charge in percent belongs to, without regard to the level before.
    fn of(percent: i32) -> usize {
        (0..Self::ALL.len())
            .find(|&level| percent >= LIMITS[level] && percent <= LIMITS[level + 1])
            .unwrap_or(Self::ALL.len() - 1)
    }
}

/// Turns ADC readings into the charge of the battery.
#[derive(Debug, Clone)]
pub struct Gauge {
    /// Correction added to every reading, in mV.
    offset_mv: f32,
    /// The smoothed ADC reading, in mV; `None` before the first reading.
    smoothed_mv: Option<f32>,
    /// The index of the level in [`Level::ALL`].
    level: usize,
}

impl Default for Gauge {
    fn default() -> Self {
        Self::new()
    }
}

impl Gauge {
    /// A gauge without readings, with the correction of an uncalibrated board.
    #[must_use]
    pub fn new() -> Self {
        Self {
            offset_mv: DEFAULT_OFFSET_MV,
            smoothed_mv: None,
            level: 0,
        }
    }

    /// Takes the correction from the mean ADC reading of the 2.5 V reference, in mV.
    pub fn calibrate(&mut self, reference_reading_mv: f32) {
        self.offset_mv += REFERENCE_MV - reference_reading_mv * DIVIDER;
    }

    /// Takes an ADC reading in mV and returns the charge in percent. A `fresh` reading
    /// forgets the ones before; it is for a battery whose voltage just jumped, as when
    /// the charger is plugged in or pulled.
    pub fn read(&mut self, reading_mv: f32, fresh: bool) -> f32 {
        let smoothed = match self.smoothed_mv {
            Some(before) if !fresh => SMOOTHING * reading_mv + (1.0 - SMOOTHING) * before,
            _ => reading_mv,
        };
        let battery_mv = (smoothed * DIVIDER + self.offset_mv).clamp(EMPTY_MV, FULL_MV);
        let percent = (battery_mv - EMPTY_MV) / (FULL_MV - EMPTY_MV) * 100.0;

        self.smoothed_mv = Some(smoothed);

        // 0 to 100, cut to whole percent as in the C++ firmware.
        #[expect(clippy::cast_possible_truncation, reason = "see the comment above")]
        let whole = percent as i32;
        let lowest = LIMITS[self.level] - if self.level > 0 { MARGIN } else { 0 };
        let highest = LIMITS[self.level + 1] + MARGIN;

        if fresh || whole < lowest || whole > highest {
            self.level = Level::of(whole);
        }

        percent
    }

    /// How full the battery is.
    #[must_use]
    pub fn level(&self) -> Level {
        Level::ALL[self.level]
    }
}

/// Whether the charger is connected, in the numbering of the messages to the controller
/// and of the base board.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Charge {
    /// No charger.
    Unplugged = 0,
    /// The battery is charging.
    Charging = 1,
    /// The charger is connected and the battery is full.
    Full = 2,
}

/// Something about the battery the robot comments on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Remark {
    /// The battery is nearly empty.
    Low,
    /// The charger was connected.
    Charging,
    /// The battery became full on the charger.
    ChargingFull,
}

impl Remark {
    /// What the robot says.
    #[must_use]
    pub fn phrase(self) -> Phrase {
        match self {
            Self::Low => Phrase::BatteryLow,
            Self::Charging => Phrase::BatteryCharging,
            Self::ChargingFull => Phrase::BatteryChargingFull,
        }
    }

    /// The payload of the message to the controller (`BatteryData` of the C++ firmware):
    /// the wording and what happened.
    #[must_use]
    pub fn message(self, wording: u8) -> [u8; 2] {
        let state = match self {
            Self::Low => 1,
            Self::Charging => 2,
            Self::ChargingFull => 3,
        };

        [wording, state]
    }
}

/// Why the robot switches itself off.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShutdownReason {
    /// It was told to, by voice or with the power button.
    Command,
    /// The battery is empty.
    Battery,
}

impl ShutdownReason {
    /// What the robot says before it goes.
    #[must_use]
    pub fn phrase(self) -> Phrase {
        match self {
            Self::Command => Phrase::TurningOff,
            Self::Battery => Phrase::BatteryCritical,
        }
    }

    /// The payload of the message to the controller (`ShutdownData` of the C++
    /// firmware): the wording and the reason.
    #[must_use]
    pub fn message(self, wording: u8) -> [u8; 2] {
        [wording, u8::from(self == Self::Battery)]
    }
}

/// The payload of the battery report to the controller (`BatteryLevelData` of the C++
/// firmware).
#[must_use]
pub fn status_message(level: Level, charge: Charge) -> [u8; 2] {
    [level as u8, charge as u8]
}
