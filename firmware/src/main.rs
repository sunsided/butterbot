//! Phase 0a spike: microphones into the esp-sr audio front end, voice activity on the log.
//!
//! Proves on hardware that the Rust firmware boots on ESP-IDF, sees the PSRAM, reads the
//! PDM microphones and runs the closed-source esp-sr front end.

mod afe;

use afe::{Afe, VoiceActivity};
use esp_idf_svc::hal::delay::BLOCK;
use esp_idf_svc::hal::gpio::{InputPin, OutputPin};
use esp_idf_svc::hal::i2s::config::{
    Config, DataBitWidth, PdmRxClkConfig, PdmRxConfig, PdmRxGpioConfig, PdmRxSlotConfig, SlotMode,
};
use esp_idf_svc::hal::i2s::{I2s, I2sDriver, I2sRx};
use esp_idf_svc::hal::peripherals::Peripherals;
use esp_idf_svc::sys;
use std::error::Error;
use std::sync::Arc;
use std::thread;

/// Sample rate of the microphones and of everything esp-sr processes, in Hz.
const SAMPLE_RATE_HZ: u32 = 16_000;

/// Stack size of the two audio threads, in bytes.
const AUDIO_STACK_BYTES: usize = 8 * 1024;

fn main() -> Result<(), Box<dyn Error>> {
    sys::link_patches();
    esp_idf_svc::log::EspLogger::initialize_default();
    log_psram();

    let peripherals = Peripherals::take()?;
    let pins = peripherals.pins;
    // Pins.hpp of the C++ firmware: I2S_CLK_MIC = 46, I2S_DATA_IN_PIN = 1.
    let microphones = open_microphones(peripherals.i2s0, pins.gpio46, pins.gpio1)?;

    let afe = Arc::new(Afe::new()?);
    log::info!(
        "audio front end running, {} samples per feed",
        afe.feed_len()
    );

    let feeder = Arc::clone(&afe);
    thread::Builder::new()
        .name("afe-feed".into())
        .stack_size(AUDIO_STACK_BYTES)
        .spawn(move || feed_microphones(microphones, &feeder))?;

    report_voice_activity(&afe);
    Ok(())
}

/// Logs how much PSRAM the heap sees; zero means the PSRAM did not come up.
fn log_psram() {
    // SAFETY: plain query of the heap allocator, valid at any time after boot.
    let bytes = unsafe { sys::heap_caps_get_total_size(sys::MALLOC_CAP_SPIRAM) };
    log::info!("PSRAM: {bytes} bytes");
}

/// Starts the two PDM microphones as one stereo stream of 16-bit samples.
fn open_microphones<'d>(
    i2s: impl I2s + 'd,
    clk: impl OutputPin + 'd,
    din: impl InputPin + 'd,
) -> Result<I2sDriver<'d, I2sRx>, sys::EspError> {
    let config = PdmRxConfig::new(
        Config::default(),
        PdmRxClkConfig::from_sample_rate_hz(SAMPLE_RATE_HZ),
        PdmRxSlotConfig::from_bits_per_sample_and_slot_mode(DataBitWidth::Bits16, SlotMode::Stereo),
        PdmRxGpioConfig::new(false),
    );

    let mut microphones = I2sDriver::new_pdm_rx(i2s, &config, clk, din)?;
    microphones.rx_enable()?;

    Ok(microphones)
}

/// Reads microphone blocks and feeds them to the front end, forever.
fn feed_microphones(mut microphones: I2sDriver<'_, I2sRx>, afe: &Afe) {
    let mut bytes = vec![0u8; afe.feed_len() * size_of::<i16>()];
    let mut samples = vec![0i16; afe.feed_len()];

    loop {
        if let Err(error) = read_exact(&mut microphones, &mut bytes) {
            log::error!("microphone read failed: {error}");
            continue;
        }

        for (sample, pair) in samples.iter_mut().zip(bytes.chunks_exact(2)) {
            *sample = i16::from_le_bytes([pair[0], pair[1]]);
        }

        afe.feed(&samples);
    }
}

/// Fills `buffer` completely from the microphones.
fn read_exact(
    microphones: &mut I2sDriver<'_, I2sRx>,
    buffer: &mut [u8],
) -> Result<(), sys::EspError> {
    let mut filled = 0;

    while filled < buffer.len() {
        filled += microphones.read(&mut buffer[filled..], BLOCK)?;
    }

    Ok(())
}

/// Logs every change of the voice activity state, forever.
fn report_voice_activity(afe: &Afe) {
    let mut last = None;

    loop {
        let Some(activity) = afe.fetch() else {
            log::warn!("audio front end returned no data");
            continue;
        };

        if last != Some(activity) {
            last = Some(activity);
            log::info!("voice activity: {}", describe(activity));
        }
    }
}

/// The log text for a voice activity state.
fn describe(activity: VoiceActivity) -> &'static str {
    match activity {
        VoiceActivity::Speech => "speech",
        VoiceActivity::Silence => "silence",
    }
}
