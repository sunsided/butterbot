//! The speaker: 16-bit mono samples over I²S, in the format of the C++ firmware.
//!
//! The amplifier behind it has an enable line on the I/O expander. Switching it is left to
//! the caller, who owns the expander.

use esp_idf_svc::hal::delay::BLOCK;
use esp_idf_svc::hal::gpio::{AnyIOPin, InputPin, OutputPin};
use esp_idf_svc::hal::i2s::config::{
    Config, DataBitWidth, SlotMode, StdClkConfig, StdConfig, StdGpioConfig, StdSlotConfig,
};
use esp_idf_svc::hal::i2s::{I2s, I2sDriver, I2sTx};
use esp_idf_svc::sys::EspError;

/// Sample rate of the speaker path, in Hz.
pub const SAMPLE_RATE_HZ: u16 = 16_000;

/// Expander pin that enables the speaker amplifier, high for on.
pub const EXPANDER_AMP_ENABLE: u16 = 1 << 4;

/// The I²S output to the speaker amplifier.
pub struct Speaker<'d> {
    /// The I²S transmitter, enabled.
    i2s: I2sDriver<'d, I2sTx>,
}

impl<'d> Speaker<'d> {
    /// Starts the I²S output: 16 kHz, 16 bit, mono, MSB-aligned.
    ///
    /// The C++ firmware uses I2S1 with BCK on 45, WS on 5 and data on 3.
    ///
    /// # Errors
    ///
    /// Fails if the I²S driver cannot be set up.
    pub fn new(
        i2s: impl I2s + 'd,
        bclk: impl InputPin + OutputPin + 'd,
        ws: impl InputPin + OutputPin + 'd,
        dout: impl OutputPin + 'd,
    ) -> Result<Self, EspError> {
        let config = StdConfig::new(
            // Without this the driver repeats its last buffers while nothing is written.
            Config::default().auto_clear(true),
            StdClkConfig::from_sample_rate_hz(u32::from(SAMPLE_RATE_HZ)),
            StdSlotConfig::msb_slot_default(DataBitWidth::Bits16, SlotMode::Mono),
            StdGpioConfig::default(),
        );

        let mut i2s = I2sDriver::new_std_tx(i2s, &config, bclk, dout, None::<AnyIOPin>, ws)?;
        i2s.tx_enable()?;

        Ok(Self { i2s })
    }

    /// Plays samples at the given gain and returns when all of them are queued.
    ///
    /// A gain of `1.0` plays the samples as they are; results beyond full scale are clipped.
    ///
    /// # Errors
    ///
    /// Fails if the I²S driver rejects the data.
    pub fn play(&mut self, samples: &[i16], gain: f32) -> Result<(), EspError> {
        let bytes: Vec<u8> = samples
            .iter()
            .flat_map(|&sample| scale(sample, gain).to_le_bytes())
            .collect();

        self.i2s.write_all(&bytes, BLOCK)
    }
}

/// Applies a gain to one sample, clipping at full scale.
#[expect(
    clippy::cast_possible_truncation,
    reason = "the value is clamped to the range of i16"
)]
fn scale(sample: i16, gain: f32) -> i16 {
    (f32::from(sample) * gain).clamp(f32::from(i16::MIN), f32::from(i16::MAX)) as i16
}
