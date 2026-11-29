//! The temperature and humidity module: what its sensor (AHT20) measured, in which scale
//! the robot tells the temperature, and what it tells the controller.

use butterbot_phrases::Phrase;

/// The I²C command that starts a measurement.
pub const MEASURE: [u8; 3] = [0xAC, 0x33, 0x00];

/// How long a measurement takes, in milliseconds.
pub const MEASURE_MS: u64 = 80;

/// The scale in which the robot tells the temperature, in the numbering of the messages
/// to the controller (`TempHumScale` of the C++ firmware).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(u8)]
pub enum Scale {
    /// Degrees Celsius; what the robot starts with.
    #[default]
    Celsius = 0,
    /// Degrees Fahrenheit.
    Fahrenheit = 1,
    /// Kelvin.
    Kelvin = 2,
}

impl Scale {
    /// What the robot says when it is switched to this scale.
    #[must_use]
    pub fn phrase(self) -> Phrase {
        match self {
            Self::Celsius => Phrase::TempHumScaleCelsius,
            Self::Fahrenheit => Phrase::TempHumScaleFahrenheit,
            Self::Kelvin => Phrase::TempHumScaleKelvin,
        }
    }

    /// A temperature of whole degrees Celsius in this scale, rounded towards zero as in
    /// the C++ firmware.
    #[must_use]
    pub fn convert(self, celsius: i16) -> i16 {
        match self {
            Self::Celsius => celsius,
            Self::Fahrenheit => celsius * 9 / 5 + 32,
            Self::Kelvin => celsius + 273,
        }
    }

    /// A temperature that is in this scale already, as the robot says it.
    #[must_use]
    pub fn spoken(self, temperature: i16) -> String {
        match self {
            Self::Celsius => format!("{temperature} degrees Celsius"),
            Self::Fahrenheit => format!("{temperature} degrees Fahrenheit"),
            Self::Kelvin => format!("{temperature} Kelvin"),
        }
    }

    /// The payload of the message that tells the controller about the switch to this
    /// scale (`TempHumScaleData` of the C++ firmware).
    #[must_use]
    pub fn message(self, wording: u8) -> [u8; 2] {
        [wording, self as u8]
    }
}

/// What the sensor measured.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reading {
    /// The temperature in whole degrees Celsius, rounded towards zero.
    pub celsius: i16,
    /// The relative humidity in whole percent.
    pub humidity: u8,
}

impl Reading {
    /// Reads the six bytes the sensor answers after a measurement: a status byte, then 20
    /// bits of humidity and 20 bits of temperature.
    #[must_use]
    pub fn decode(data: [u8; 6]) -> Self {
        let [_, h2, h1, shared, t1, t0] = data.map(u32::from);
        let humidity = h2 << 12 | h1 << 4 | shared >> 4;
        let temperature = (shared & 0x0F) << 16 | t1 << 8 | t0;

        // Both values have 20 bits, so the results are 0 to 99 and -50 to 149.
        #[expect(clippy::cast_possible_truncation, reason = "see the comment above")]
        Self {
            celsius: ((i64::from(temperature) * 200 - 50 * 0x10_0000) / 0x10_0000) as i16,
            humidity: (humidity * 100 / 0x10_0000) as u8,
        }
    }
}

/// The payload of the message that tells the controller the reading, with the temperature
/// in `scale` (`TempHumModuleData` of the C++ firmware). Without a reading the module is
/// missing.
#[must_use]
pub fn message(wording: u8, reading: Option<Reading>, scale: Scale) -> [u8; 6] {
    let temperature = reading.map_or(0, |reading| scale.convert(reading.celsius));
    let [low, high] = temperature.to_le_bytes();
    let humidity = reading.map_or(0, |reading| reading.humidity);

    [
        wording,
        u8::from(reading.is_none()),
        low,
        high,
        humidity,
        scale as u8,
    ]
}
