//! Phase 2, first step: the speaker path.
//!
//! Enables the amplifier through the I/O expander and plays three short beeps over I²S, with
//! the format of the C++ firmware: 16 kHz, 16 bit, mono, MSB-aligned. Proves the pins, the
//! format and the amplifier switch before any decoder is added.

use esp_idf_svc::hal::delay::BLOCK;
use esp_idf_svc::hal::gpio::AnyIOPin;
use esp_idf_svc::hal::i2c::{I2cConfig, I2cDriver};
use esp_idf_svc::hal::i2s::config::{
    Config, DataBitWidth, SlotMode, StdClkConfig, StdConfig, StdGpioConfig, StdSlotConfig,
};
use esp_idf_svc::hal::i2s::{I2sDriver, I2sTx};
use esp_idf_svc::hal::peripherals::Peripherals;
use esp_idf_svc::hal::units::FromValueType;
use esp_idf_svc::sys;
use std::error::Error;
use std::f32::consts::TAU;
use std::time::Duration;
use tca9555_ng::Tca9555;

/// Sample rate of the speaker path, in Hz.
const SAMPLE_RATE_HZ: u16 = 16_000;

/// Pitch of the beep, in Hz.
const TONE_HZ: f32 = 440.0;

/// Peak of the beep as a fraction of full scale. A tenth is already clearly audible in a
/// quiet room.
const AMPLITUDE: f32 = 0.02;

/// Length of one beep and of the silence after it, in samples: 0.3 s.
const BEEP_SAMPLES: u16 = 4_800;

/// Number of beeps.
const BEEPS: usize = 3;

/// Expander pin that enables the speaker amplifier, high for on.
const EXPANDER_AMP_ENABLE: u16 = 1 << 4;

fn main() -> Result<(), Box<dyn Error>> {
    sys::link_patches();
    esp_idf_svc::log::EspLogger::initialize_default();

    let peripherals = Peripherals::take()?;
    let pins = peripherals.pins;

    let i2c_config = I2cConfig::new().baudrate(400.kHz().into());
    let i2c = I2cDriver::new(peripherals.i2c0, pins.gpio47, pins.gpio48, &i2c_config)?;
    let mut expander = Tca9555::new(i2c);
    expander.make_outputs(EXPANDER_AMP_ENABLE, 0)?;

    // Pins.hpp of the C++ firmware: I2S_BCK_PIN = 45, I2S_WS_PIN = 5, I2S_DATA_OUT_PIN = 3.
    let config = StdConfig::new(
        Config::default(),
        StdClkConfig::from_sample_rate_hz(u32::from(SAMPLE_RATE_HZ)),
        StdSlotConfig::msb_slot_default(DataBitWidth::Bits16, SlotMode::Mono),
        StdGpioConfig::default(),
    );
    let mut speaker = I2sDriver::new_std_tx(
        peripherals.i2s1,
        &config,
        pins.gpio45,
        pins.gpio3,
        None::<AnyIOPin>,
        pins.gpio5,
    )?;
    speaker.tx_enable()?;

    expander.set_high(EXPANDER_AMP_ENABLE)?;
    log::info!("amplifier on, playing {BEEPS} beeps");

    for _ in 0..BEEPS {
        play(&mut speaker, &tone(BEEP_SAMPLES, AMPLITUDE))?;
        play(&mut speaker, &tone(BEEP_SAMPLES, 0.0))?;
    }

    expander.set_low(EXPANDER_AMP_ENABLE)?;
    log::info!("amplifier off, done");

    loop {
        std::thread::sleep(Duration::from_secs(1));
    }
}

/// Renders a sine of [`TONE_HZ`] as 16-bit samples; an amplitude of zero gives silence.
fn tone(samples: u16, amplitude: f32) -> Vec<i16> {
    let step = TAU * TONE_HZ / f32::from(SAMPLE_RATE_HZ);

    (0..samples)
        .map(|index| to_sample((f32::from(index) * step).sin() * amplitude))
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

/// Sends samples to the speaker and returns when all of them are queued.
fn play(speaker: &mut I2sDriver<'_, I2sTx>, samples: &[i16]) -> Result<(), sys::EspError> {
    let bytes: Vec<u8> = samples
        .iter()
        .flat_map(|sample| sample.to_le_bytes())
        .collect();

    speaker.write_all(&bytes, BLOCK)
}
