//! The two PDM microphones of the robot.

use esp_idf_svc::hal::delay::BLOCK;
use esp_idf_svc::hal::gpio::{InputPin, OutputPin};
use esp_idf_svc::hal::i2s::config::{
    Config, DataBitWidth, PdmRxClkConfig, PdmRxConfig, PdmRxGpioConfig, PdmRxSlotConfig, SlotMode,
};
use esp_idf_svc::hal::i2s::{I2s, I2sDriver, I2sRx};
use esp_idf_svc::sys::EspError;

/// Sample rate of the microphones and of everything esp-sr processes, in Hz.
const SAMPLE_RATE_HZ: u32 = 16_000;

/// The microphones as one stereo stream of 16-bit samples.
pub struct Microphones<'d> {
    /// The I²S receiver in PDM mode, enabled.
    i2s: I2sDriver<'d, I2sRx>,
    /// Scratch space for the bytes of one read.
    bytes: Vec<u8>,
}

impl<'d> Microphones<'d> {
    /// Starts the microphones.
    ///
    /// The C++ firmware uses I2S0 with the clock on 46 and the data on 1.
    ///
    /// # Errors
    ///
    /// Fails if the I²S driver cannot be set up.
    pub fn new(
        i2s: impl I2s + 'd,
        clk: impl OutputPin + 'd,
        din: impl InputPin + 'd,
    ) -> Result<Self, EspError> {
        let config = PdmRxConfig::new(
            Config::default(),
            PdmRxClkConfig::from_sample_rate_hz(SAMPLE_RATE_HZ),
            PdmRxSlotConfig::from_bits_per_sample_and_slot_mode(
                DataBitWidth::Bits16,
                SlotMode::Stereo,
            ),
            PdmRxGpioConfig::new(false),
        );

        let mut i2s = I2sDriver::new_pdm_rx(i2s, &config, clk, din)?;
        i2s.rx_enable()?;

        Ok(Self {
            i2s,
            bytes: Vec::new(),
        })
    }

    /// Fills `samples` with interleaved samples of both microphones.
    ///
    /// # Errors
    ///
    /// Fails if the I²S driver reports an error.
    pub fn read(&mut self, samples: &mut [i16]) -> Result<(), EspError> {
        self.bytes.resize(size_of_val(samples), 0);

        let mut filled = 0;

        while filled < self.bytes.len() {
            filled += self.i2s.read(&mut self.bytes[filled..], BLOCK)?;
        }

        for (sample, pair) in samples.iter_mut().zip(self.bytes.chunks_exact(2)) {
            *sample = i16::from_le_bytes([pair[0], pair[1]]);
        }

        Ok(())
    }
}
