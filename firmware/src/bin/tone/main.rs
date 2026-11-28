//! Phase 2, first step: the speaker path.
//!
//! Enables the amplifier through the I/O expander and plays three short beeps. Proves the
//! pins, the I²S format and the amplifier switch before any decoder is added.

use butterbot_firmware::speaker::{EXPANDER_AMP_ENABLE, SAMPLE_RATE_HZ, Speaker};
use esp_idf_svc::hal::i2c::{I2cConfig, I2cDriver};
use esp_idf_svc::hal::peripherals::Peripherals;
use esp_idf_svc::hal::units::FromValueType;
use esp_idf_svc::sys;
use std::error::Error;
use std::f32::consts::TAU;
use std::time::Duration;
use tca9555_ng::Tca9555;

/// Pitch of the beep, in Hz.
const TONE_HZ: f32 = 440.0;

/// Level of the beep as a fraction of full scale. A tenth is already clearly audible in a
/// quiet room.
const GAIN: f32 = 0.02;

/// Length of one beep and of the silence after it, in samples: 0.3 s.
const BEEP_SAMPLES: u16 = 4_800;

/// Number of beeps.
const BEEPS: usize = 3;

fn main() -> Result<(), Box<dyn Error>> {
    sys::link_patches();
    esp_idf_svc::log::EspLogger::initialize_default();

    let peripherals = Peripherals::take()?;
    let pins = peripherals.pins;

    let i2c_config = I2cConfig::new().baudrate(400.kHz().into());
    let i2c = I2cDriver::new(peripherals.i2c0, pins.gpio47, pins.gpio48, &i2c_config)?;
    let mut expander = Tca9555::new(i2c);
    expander.make_outputs(EXPANDER_AMP_ENABLE, 0)?;

    let mut speaker = Speaker::new(peripherals.i2s1, pins.gpio45, pins.gpio5, pins.gpio3)?;
    let beep = sine(BEEP_SAMPLES);

    expander.set_high(EXPANDER_AMP_ENABLE)?;
    log::info!("amplifier on, playing {BEEPS} beeps");

    for _ in 0..BEEPS {
        speaker.play(&beep, GAIN)?;
        speaker.play(&beep, 0.0)?;
    }

    expander.set_low(EXPANDER_AMP_ENABLE)?;
    log::info!("amplifier off, done");

    loop {
        std::thread::sleep(Duration::from_secs(1));
    }
}

/// Renders a full-scale sine of [`TONE_HZ`].
fn sine(samples: u16) -> Vec<i16> {
    let step = TAU * TONE_HZ / f32::from(SAMPLE_RATE_HZ);

    (0..samples)
        .map(|index| to_sample((f32::from(index) * step).sin()))
        .collect()
}

/// Converts a level between -1 and 1 to a 16-bit sample.
#[expect(
    clippy::cast_possible_truncation,
    reason = "the level is clamped to the range of i16"
)]
fn to_sample(level: f32) -> i16 {
    (level.clamp(-1.0, 1.0) * f32::from(i16::MAX)) as i16
}
