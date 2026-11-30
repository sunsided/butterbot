//! Phase 2, last step: the playback service.
//!
//! Queues speech and sound clips, then interrupts a long text with a short one. Logs what
//! the service costs in memory.

use butterbot_firmware::audio::{Audio, Sound};
use butterbot_firmware::diagnostics::{free_external_ram, free_internal_ram};
use butterbot_firmware::speaker::{EXPANDER_AMP_ENABLE, Speaker};
use butterbot_voice::phones;
use esp_idf_svc::fs::spiffs::Spiffs;
use esp_idf_svc::hal::i2c::{I2cConfig, I2cDriver};
use esp_idf_svc::hal::peripherals::Peripherals;
use esp_idf_svc::hal::units::FromValueType;
use esp_idf_svc::io::vfs::MountedSpiffs;
use esp_idf_svc::sys;
use std::error::Error;
use std::time::{Duration, Instant};
use tca9555_ng::Tca9555;

/// Playback level. Quiet on purpose; the compressor makes speech louder than a clip.
const GAIN: f32 = 0.03;

/// Longest time a part of the check may play.
const TIMEOUT: Duration = Duration::from_secs(30);

/// A text long enough to be interrupted.
const LONG_TEXT: &str = "This is a long text. It has several sentences. \
    The robot should never get to the end of it. If you hear this, the stop did not work.";

fn main() -> Result<(), Box<dyn Error>> {
    sys::link_patches();
    esp_idf_svc::log::EspLogger::initialize_default();

    let peripherals = Peripherals::take()?;
    let pins = peripherals.pins;

    let i2c_config = I2cConfig::new().baudrate(400.kHz().into());
    let i2c = I2cDriver::new(peripherals.i2c0, pins.gpio47, pins.gpio48, &i2c_config)?;
    let mut expander = Tca9555::new(i2c);
    expander.make_outputs(EXPANDER_AMP_ENABLE, 0)?;

    // SAFETY: nothing else in this firmware touches the storage partition.
    let spiffs = unsafe { Spiffs::new("storage") }?;
    let _mounted = MountedSpiffs::mount(spiffs, "/spiffs", 16)?;

    let internal_before = free_internal_ram();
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

        log::info!("amplifier {}", if on { "on" } else { "off" });
    })?;
    audio.set_gain(GAIN);

    log::info!("0: \"list infrared\" from the phonemes of the recognizer");
    audio.play([Sound::Phones(phones::spoken("LgST gNFRkfD"))]);
    log::info!("ended: {}", audio.wait_end(Duration::from_secs(10)));

    log::info!("1: speech, then two clips without a gap");
    let start = Instant::now();
    audio.play([Sound::Speech("Hello. I am butter bot.".into())]);
    audio.enqueue([
        Sound::Clip("/spiffs/listen/robot/robot_1.aac".into()),
        Sound::Clip("/spiffs/listen/robot/robot_2.aac".into()),
    ]);
    log::info!(
        "ended: {}, after {:?}",
        audio.wait_end(TIMEOUT),
        start.elapsed()
    );

    let external_idle = free_external_ram();
    log::info!(
        "service uses {} bytes of internal RAM, {} bytes are free; \
         {external_idle} bytes of external RAM free",
        internal_before.saturating_sub(free_internal_ram()),
        free_internal_ram(),
    );

    log::info!("2: a long text, replaced after 1.5 s");
    let start = Instant::now();
    audio.play([Sound::Speech(LONG_TEXT.into())]);
    std::thread::sleep(Duration::from_millis(1500));
    audio.play([Sound::Speech("Interrupted.".into())]);
    log::info!(
        "ended: {}, after {:?}",
        audio.wait_end(TIMEOUT),
        start.elapsed()
    );

    log::info!("3: a clip, stopped after 0.6 s");
    let start = Instant::now();
    audio.play([Sound::Clip("/spiffs/dice/roll_1.aac".into())]);
    std::thread::sleep(Duration::from_millis(600));
    audio.stop();
    log::info!(
        "ended: {}, after {:?}",
        audio.wait_end(TIMEOUT),
        start.elapsed()
    );

    std::thread::sleep(Duration::from_millis(500));
    log::info!(
        "external RAM free: {} bytes now, {external_idle} bytes after part 1; playing: {}",
        free_external_ram(),
        audio.is_playing(),
    );

    loop {
        std::thread::sleep(Duration::from_secs(1));
    }
}
