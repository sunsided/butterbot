//! Phase 0a spike: microphones into the esp-sr audio front end, voice activity on the log.
//!
//! Proves on hardware that the Rust firmware boots on ESP-IDF, sees the PSRAM, reads the
//! PDM microphones and runs the closed-source esp-sr front end.

use butterbot_firmware::voice::afe::{Afe, VoiceActivity};
use butterbot_firmware::voice::microphones::Microphones;
use esp_idf_svc::hal::peripherals::Peripherals;
use esp_idf_svc::sys;
use std::error::Error;
use std::sync::Arc;
use std::thread;

/// Stack size of the two audio threads, in bytes.
const AUDIO_STACK_BYTES: usize = 8 * 1024;

fn main() -> Result<(), Box<dyn Error>> {
    sys::link_patches();
    esp_idf_svc::log::EspLogger::initialize_default();
    log_psram();

    let peripherals = Peripherals::take()?;
    let pins = peripherals.pins;
    // Pins.hpp of the C++ firmware: I2S_CLK_MIC = 46, I2S_DATA_IN_PIN = 1.
    let microphones = Microphones::new(peripherals.i2s0, pins.gpio46, pins.gpio1)?;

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

/// Reads microphone blocks and feeds them to the front end, forever.
fn feed_microphones(mut microphones: Microphones<'_>, afe: &Afe) {
    let mut samples = vec![0i16; afe.feed_len()];

    loop {
        match microphones.read(&mut samples) {
            Ok(()) => afe.feed(&samples),
            Err(error) => log::error!("microphone read failed: {error}"),
        }
    }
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
