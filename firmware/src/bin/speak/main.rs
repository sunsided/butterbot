//! Phase 2, third step: speech.
//!
//! Synthesizes one sentence with flite and plays it quietly while it is generated.

use butterbot_firmware::diagnostics::{free_external_ram, unused_stack};
use butterbot_firmware::speaker::{EXPANDER_AMP_ENABLE, SAMPLE_RATE_HZ, Speaker};
use butterbot_firmware::speech::Speech;
use esp_idf_svc::hal::i2c::{I2cConfig, I2cDriver};
use esp_idf_svc::hal::peripherals::Peripherals;
use esp_idf_svc::hal::units::FromValueType;
use esp_idf_svc::sys;
use std::error::Error;
use std::time::{Duration, Instant};
use tca9555_ng::Tca9555;

/// What the robot says.
const TEXT: &str = "Hello. I am butter bot, now running on rust.";

/// Playback level as a fraction of the synthesized level. Quiet on purpose.
const GAIN: f32 = 0.05;

/// Stack of the thread that synthesizes. Generous: one sentence was measured to use under
/// 3 KB, which is what the C++ firmware gives it; longer texts are not measured.
const SPEECH_STACK_BYTES: usize = 64 * 1024;

/// Silence after the sentence, in samples, so that its end is not cut off: 0.25 s.
const TAIL_SAMPLES: usize = 4_000;

fn main() -> Result<(), Box<dyn Error>> {
    sys::link_patches();
    esp_idf_svc::log::EspLogger::initialize_default();

    let peripherals = Peripherals::take()?;
    let pins = peripherals.pins;

    let i2c_config = I2cConfig::new().baudrate(400.kHz().into());
    let i2c = I2cDriver::new(peripherals.i2c0, pins.gpio47, pins.gpio48, &i2c_config)?;
    let mut expander = Tca9555::new(i2c);
    expander.make_outputs(EXPANDER_AMP_ENABLE, 0)?;

    let speaker = Speaker::new(peripherals.i2s1, pins.gpio45, pins.gpio5, pins.gpio3)?;
    expander.set_high(EXPANDER_AMP_ENABLE)?;

    let speech = std::thread::Builder::new()
        .name("speech".into())
        .stack_size(SPEECH_STACK_BYTES)
        .spawn(move || speak(speaker))?;
    speech
        .join()
        .map_err(|_| "speech thread panicked")?
        .map_err(|error| -> Box<dyn Error> { error })?;

    expander.set_low(EXPANDER_AMP_ENABLE)?;
    log::info!("amplifier off, done");

    loop {
        std::thread::sleep(Duration::from_secs(1));
    }
}

/// Synthesizes [`TEXT`], plays it, and logs what it cost.
fn speak(mut speaker: Speaker<'_>) -> Result<(), Box<dyn Error + Send + Sync>> {
    let ram_before = free_external_ram();
    let start = Instant::now();
    let mut speech = Speech::new();
    log::info!("flite ready after {:?}", start.elapsed());

    let mut total = 0;
    let mut failure = None;
    let start = Instant::now();

    speech.say(TEXT, |samples, sample_rate| {
        if total == 0 {
            log::info!("first audio after {:?}, {sample_rate} Hz", start.elapsed());
        }

        total += samples.len();

        if sample_rate != u32::from(SAMPLE_RATE_HZ) {
            failure = Some(format!("voice has {sample_rate} Hz").into());
        } else if let Err(error) = speaker.play(samples, GAIN) {
            failure = Some(error.into());
        }

        failure.is_none()
    })?;
    speaker.play(&[0; TAIL_SAMPLES], 0.0)?;

    log::info!(
        "{total} samples ({} ms) in {:?}; external RAM used: {} bytes; stack unused: {} bytes",
        total * 1000 / usize::from(SAMPLE_RATE_HZ),
        start.elapsed(),
        ram_before.saturating_sub(free_external_ram()),
        unused_stack(),
    );

    failure.map_or(Ok(()), Err)
}
