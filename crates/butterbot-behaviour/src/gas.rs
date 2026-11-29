//! The gas module: an air quality sensor on the analog input of the module connector.

use butterbot_phrases::Phrase;

/// The sensor voltage in mV above which the air counts as good.
const OK_ABOVE_MV: u16 = 1_100;

/// How long a new gas module has to stay plugged in before the robot counts it as set
/// up, in milliseconds: the sensor has to warm up once.
pub const SETUP_MS: u64 = 10 * 60 * 1_000;

/// Whether a sensor voltage in mV means good air.
#[must_use]
pub fn is_ok(reading_mv: u16) -> bool {
    reading_mv > OK_ABOVE_MV
}

/// What the robot says about the air; `None` stands for a missing module.
#[must_use]
pub fn phrase(ok: Option<bool>) -> Phrase {
    match ok {
        None => Phrase::GasModuleMissing,
        Some(true) => Phrase::AirQualityOK,
        Some(false) => Phrase::AirQualityBad,
    }
}

/// The payload of the message to the controller about the air (`GasData` of the C++
/// firmware): the wording, whether the module is missing, and whether the air is good.
#[must_use]
pub fn message(wording: u8, ok: Option<bool>) -> [u8; 3] {
    [wording, u8::from(ok.is_none()), u8::from(ok == Some(true))]
}
