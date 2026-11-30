//! The battery of the controller: the gauge is corrected against a 2.5 V reference at
//! start, as `Battery::calibrate` of the C++ firmware does it.

use butterbot_behaviour::battery::Gauge;
use esp_idf_svc::hal::delay::FreeRtos;
use esp_idf_svc::hal::gpio::{Output, PinDriver};
use esp_idf_svc::sys::EspError;

/// How many readings of the reference are thrown away, and then how many are averaged.
const REFERENCE_READS: u16 = 10;

/// Pause between two readings of the reference, in ms.
const REFERENCE_EVERY_MS: u32 = 10;

/// Time the input needs after the reference is switched off, in ms.
const SETTLE_MS: u32 = 1_000;

/// Returns a gauge that is corrected and has a first reading.
///
/// `read` gives the voltage at the battery input in mV. `reference` is the pin that puts
/// the reference on that input; the bootloader of the stock firmware has set it high, and
/// it is low after this.
///
/// # Errors
///
/// Fails if the input cannot be read or the pin cannot be driven.
pub fn start(
    read: &mut impl FnMut() -> Result<u16, EspError>,
    reference: &mut PinDriver<'static, Output>,
) -> Result<Gauge, EspError> {
    let mut gauge = Gauge::controller();
    let mut sum = 0.0;

    reference.set_high()?;
    FreeRtos::delay_ms(SETTLE_MS / 10);

    for round in 0..2 * REFERENCE_READS {
        let reading = f32::from(read()?);

        if round >= REFERENCE_READS {
            sum += reading;
        }

        FreeRtos::delay_ms(REFERENCE_EVERY_MS);
    }

    let reference_mv = sum / f32::from(REFERENCE_READS);

    gauge.calibrate(reference_mv);
    reference.set_low()?;
    FreeRtos::delay_ms(SETTLE_MS);

    // Twice, for a steady first value.
    gauge.read(f32::from(read()?), true);
    let percent = gauge.read(f32::from(read()?), true);

    log::info!(
        "battery: the reference reads {reference_mv:.0} mV at the input; {percent:.0} %, {:?}",
        gauge.level()
    );

    Ok(gauge)
}
