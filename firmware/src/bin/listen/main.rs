//! Phase 3: voice commands.
//!
//! Listens for the commands of the stock firmware and repeats what it understood. Nothing
//! is carried out; the routines behind the commands come later.

use butterbot_firmware::audio::{Audio, Sound};
use butterbot_firmware::diagnostics::{free_external_ram, free_internal_ram, unused_stack};
use butterbot_firmware::speaker::{EXPANDER_AMP_ENABLE, Speaker};
use butterbot_firmware::voice::microphones::Microphones;
use butterbot_firmware::voice::{Heard, Listener};
use butterbot_voice::activations::ACTIVATIONS;
use esp_idf_svc::hal::i2c::{I2cConfig, I2cDriver};
use esp_idf_svc::hal::peripherals::Peripherals;
use esp_idf_svc::hal::units::FromValueType;
use esp_idf_svc::sys;
use std::error::Error;
use std::time::{Duration, Instant};
use tca9555_ng::Tca9555;

/// Playback level. Quiet on purpose.
const GAIN: f32 = 0.05;

/// Longest time the robot may take to say something.
const SPEECH_TIMEOUT: Duration = Duration::from_secs(20);

/// Stack of the thread that listens. Generous: recognition was measured to use under 3 KB.
const LISTEN_STACK_BYTES: usize = 32 * 1024;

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
    let audio = Audio::start(speaker, move |on| {
        let result = if on {
            expander.set_high(EXPANDER_AMP_ENABLE)
        } else {
            expander.set_low(EXPANDER_AMP_ENABLE)
        };

        if let Err(error) = result {
            log::error!("cannot switch the amplifier: {error:?}");
        }
    })?;
    audio.set_gain(GAIN);

    let microphones = Microphones::new(peripherals.i2s0, pins.gpio46, pins.gpio1)?;

    let listener = std::thread::Builder::new()
        .name("listen".into())
        .stack_size(LISTEN_STACK_BYTES)
        .spawn(move || listen(microphones, &audio))?;

    listener
        .join()
        .map_err(|_| "listen thread panicked")?
        .map_err(|error| -> Box<dyn Error> { error })
}

/// Listens for commands forever and reports each one on the log and the speaker.
fn listen(microphones: Microphones<'_>, audio: &Audio) -> Result<(), Box<dyn Error + Send + Sync>> {
    let start = Instant::now();
    let mut listener = Listener::new(microphones)?;
    log::info!("speech models loaded after {:?}", start.elapsed());

    let start = Instant::now();
    let rejected = listener.set_commands(
        ACTIVATIONS
            .iter()
            .map(|activation| (activation.text, activation.phrase())),
    )?;
    log::info!(
        "{} commands registered after {:?}, {rejected} rejected",
        ACTIVATIONS.len(),
        start.elapsed(),
    );
    log::info!(
        "free RAM: {} bytes internal, {} bytes external",
        free_internal_ram(),
        free_external_ram(),
    );

    say(audio, "Ready.");

    loop {
        log::info!("listening");

        match listener.listen() {
            Heard::Command {
                index,
                transcript,
                confidence,
            } => {
                let command = &ACTIVATIONS[index];
                log::info!(
                    "command {:?} ({}): heard {transcript:?}, confidence {confidence:?}",
                    command.scenario,
                    command.text,
                );
                say(audio, &format!("You said: {}.", command.text));
            }
            Heard::Abort => {
                log::info!("abort");
                say(audio, "Never mind then.");
            }
            Heard::Nothing(transcript) => log::info!("nothing; heard {transcript:?}"),
        }

        log::info!("stack unused: {} bytes", unused_stack());
    }
}

/// Speaks a text and waits until it is over, so that the robot does not hear itself.
fn say(audio: &Audio, text: &str) {
    audio.play([Sound::Speech(text.into())]);

    if !audio.wait_end(SPEECH_TIMEOUT) {
        log::warn!("speech did not end in time");
    }
}
