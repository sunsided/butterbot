//! Phase 2, second step: the sound clips of the robot.
//!
//! Mounts the file system of the stock firmware read-only in practice (nothing is written or
//! formatted), lists it, and plays a few of its AAC clips quietly. Decoding is the pure-Rust
//! decoder of `butterbot-audio`, not the Helix decoder of the C++ firmware.

use butterbot_audio::decode_aac;
use butterbot_firmware::speaker::{EXPANDER_AMP_ENABLE, SAMPLE_RATE_HZ, Speaker};
use esp_idf_svc::fs::spiffs::Spiffs;
use esp_idf_svc::hal::i2c::{I2cConfig, I2cDriver};
use esp_idf_svc::hal::peripherals::Peripherals;
use esp_idf_svc::hal::units::FromValueType;
use esp_idf_svc::io::vfs::MountedSpiffs;
use esp_idf_svc::sys;
use std::error::Error;
use std::time::{Duration, Instant};
use tca9555_ng::Tca9555;

/// Where the file system is mounted, as in the C++ firmware.
const MOUNT_POINT: &str = "/spiffs";

/// Label of the partition that holds the file system.
const PARTITION: &str = "storage";

/// Open files at a time, as in the C++ firmware.
const MAX_OPEN_FILES: usize = 16;

/// The clips to play.
const CLIPS: [&str; 3] = [
    "/spiffs/listen/robot/robot_1.aac",
    "/spiffs/listen/lasers2/laser1.aac",
    "/spiffs/dice/roll_1.aac",
];

/// Playback level as a fraction of the recorded level. Quiet on purpose.
const GAIN: f32 = 0.05;

/// Silence between two clips, in samples: 0.5 s.
const GAP_SAMPLES: usize = 8_000;

/// Stack of the thread that decodes. The decoder was measured to use about 75 KB; with 32 KB
/// the chip hangs without a message until the watchdog resets it.
const DECODER_STACK_BYTES: usize = 128 * 1024;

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
    let spiffs = unsafe { Spiffs::new(PARTITION) }?;
    let _mounted = MountedSpiffs::mount(spiffs, MOUNT_POINT, MAX_OPEN_FILES)?;
    list_files()?;

    let mut speaker = Speaker::new(peripherals.i2s1, pins.gpio45, pins.gpio5, pins.gpio3)?;
    expander.set_high(EXPANDER_AMP_ENABLE)?;

    for path in CLIPS {
        match load(path) {
            Ok(samples) => {
                speaker.play(&samples, GAIN)?;
                speaker.play(&[0; GAP_SAMPLES], 0.0)?;
            }
            Err(error) => log::error!("{path}: {error}"),
        }
    }

    expander.set_low(EXPANDER_AMP_ENABLE)?;
    log::info!("amplifier off, done");

    loop {
        std::thread::sleep(Duration::from_secs(1));
    }
}

/// Logs every file of the file system with its size.
fn list_files() -> std::io::Result<()> {
    for entry in std::fs::read_dir(MOUNT_POINT)? {
        let entry = entry?;
        log::info!(
            "{}: {} bytes",
            entry.path().display(),
            entry.metadata()?.len()
        );
    }

    Ok(())
}

/// Reads and decodes one clip, and logs how long that took.
fn load(path: &'static str) -> Result<Vec<i16>, Box<dyn Error + Send + Sync>> {
    let decoder = std::thread::Builder::new()
        .name("decode".into())
        .stack_size(DECODER_STACK_BYTES)
        .spawn(move || -> Result<Vec<i16>, Box<dyn Error + Send + Sync>> {
            let clip = std::fs::read(path)?;
            let bytes = clip.len();
            let start = Instant::now();
            let samples = decode_aac(clip)?;

            log::info!(
                "{path}: {bytes} bytes, {} ms of audio, decoded in {:?}, {} bytes of stack unused",
                samples.len() * 1000 / usize::from(SAMPLE_RATE_HZ),
                start.elapsed(),
                unused_stack(),
            );

            Ok(samples)
        })?;

    decoder.join().map_err(|_| "decoder thread panicked")?
}

/// The smallest amount of free stack the calling thread has had so far, in bytes.
fn unused_stack() -> u32 {
    // SAFETY: a null handle asks about the calling task, which exists.
    unsafe { sys::uxTaskGetStackHighWaterMark(core::ptr::null_mut()) }
}
