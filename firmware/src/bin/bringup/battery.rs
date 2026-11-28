//! Battery voltage from the ADC, with the conversion of the C++ firmware (`Battery.cpp`).
//!
//! The battery reaches the ADC through a divider. A switch can put a 2.5 V reference on the
//! same input instead; measuring it once gives the offset that corrects later readings.

use esp_idf_svc::sys::EspError;
use std::time::Duration;

/// Ratio of the voltage divider in front of the ADC.
const DIVIDER: f32 = 4.0;

/// Offset before calibration, in mV.
const DEFAULT_OFFSET_MV: f32 = 50.0;

/// What the reference reads on a perfect board, in mV.
pub const REFERENCE_MV: f32 = 2500.0;

/// Reading at which the battery counts as empty, in mV. Not a true voltage, see `Battery.h`.
const EMPTY_MV: f32 = 3550.0;

/// Reading at which the battery counts as full, in mV.
const FULL_MV: f32 = 4100.0;

/// Number of ADC readings averaged into one value.
const READS: u16 = 10;

/// Pause between two ADC readings.
const READ_INTERVAL: Duration = Duration::from_millis(10);

/// Time the input needs to settle after the reference switch changed.
pub const SETTLE: Duration = Duration::from_millis(100);

/// The conversion from ADC readings to the battery voltage.
pub struct Battery {
    /// Correction added to every reading, in mV.
    offset_mv: f32,
}

impl Battery {
    /// Creates the conversion with the offset of an uncalibrated board.
    pub const fn new() -> Self {
        Self {
            offset_mv: DEFAULT_OFFSET_MV,
        }
    }

    /// Takes the offset from the reference and returns what the reference read, in mV.
    ///
    /// The caller has to switch the reference on before and off after the call.
    ///
    /// # Errors
    ///
    /// Fails if the ADC fails; the offset stays as it was.
    pub fn calibrate(
        &mut self,
        read_tap: &mut impl FnMut() -> Result<u16, EspError>,
    ) -> Result<f32, EspError> {
        std::thread::sleep(SETTLE);
        // The C++ firmware throws one round of readings away before it measures.
        average(read_tap)?;
        let reference_mv = average(read_tap)? * DIVIDER;
        self.offset_mv += REFERENCE_MV - reference_mv;

        Ok(reference_mv)
    }

    /// Reads the battery voltage in mV.
    ///
    /// # Errors
    ///
    /// Fails if the ADC fails.
    pub fn read(
        &self,
        read_tap: &mut impl FnMut() -> Result<u16, EspError>,
    ) -> Result<f32, EspError> {
        Ok(average(read_tap)? * DIVIDER + self.offset_mv)
    }

    /// Converts a battery voltage to the charge in percent, from 0 to 100.
    pub fn percent(battery_mv: f32) -> f32 {
        ((battery_mv - EMPTY_MV) / (FULL_MV - EMPTY_MV) * 100.0).clamp(0.0, 100.0)
    }
}

/// Averages a few ADC readings, in mV at the ADC input.
fn average(read_tap: &mut impl FnMut() -> Result<u16, EspError>) -> Result<f32, EspError> {
    let mut sum = 0.0;

    for _ in 0..READS {
        sum += f32::from(read_tap()?);
        std::thread::sleep(READ_INTERVAL);
    }

    Ok(sum / f32::from(READS))
}
