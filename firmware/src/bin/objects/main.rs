//! Phase 5, fourth step: object detection.
//!
//! Takes a picture every second for a while and logs what the model makes of it. No
//! Bluetooth, no motors, and nothing stored on the robot is changed.

use butterbot_firmware::camera::Camera;
use butterbot_firmware::diagnostics::{free_external_ram, free_internal_ram, unused_stack};
use butterbot_firmware::objects::Detector;
use butterbot_vision::object::{Class, named};
use esp_idf_svc::hal::gpio::PinDriver;
use esp_idf_svc::hal::i2c::{I2cConfig, I2cDriver};
use esp_idf_svc::hal::peripherals::Peripherals;
use esp_idf_svc::hal::units::FromValueType;
use esp_idf_svc::sys;
use std::error::Error;
use std::thread;
use std::time::{Duration, Instant};

/// Speed of the main I²C bus.
const I2C_KILOHERTZ: u32 = 400;

/// How long the check runs.
const RUN_FOR: Duration = Duration::from_mins(2);

/// Time between two pictures.
const EVERY: Duration = Duration::from_secs(1);

/// Stack of the thread that runs the model, in bytes. Generous, to measure the need.
const STACK_SIZE: usize = 32 * 1024;

/// The two best classes with their scores in percent, for the log.
fn best_two(scores: &[u8]) -> String {
    let mut ranked: Vec<(Class, u8)> = Class::ALL.into_iter().zip(scores.iter().copied()).collect();
    ranked.sort_by_key(|&(_, score)| core::cmp::Reverse(score));

    ranked
        .iter()
        .take(2)
        .map(|&(class, score)| format!("{} {}%", class.name(), u32::from(score) * 100 / 255))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Runs the model on a picture a second until the time is up, and logs what it sees.
fn watch(camera: &mut Camera, detector: &mut Detector) {
    let started = Instant::now();

    while started.elapsed() < RUN_FOR {
        thread::sleep(EVERY);

        let Some(picture) = camera.capture() else {
            log::error!("no picture");
            continue;
        };

        let run = Instant::now();
        let scores = detector.scores(&picture);
        let took = run.elapsed();

        drop(picture);

        let Some(scores) = scores else {
            log::error!("the model did not run");
            continue;
        };

        let names: Vec<&str> = named(&scores).into_iter().map(Class::name).collect();

        log::info!(
            "named: {names:?}; best: {}; {took:?}; {} bytes of stack unused",
            best_two(&scores),
            unused_stack()
        );
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    sys::link_patches();
    esp_idf_svc::log::EspLogger::initialize_default();

    let peripherals = Peripherals::take()?;
    let pins = peripherals.pins;

    // The camera driver configures the sensor over this bus.
    let config = I2cConfig::new().baudrate(I2C_KILOHERTZ.kHz().into());
    let _bus = I2cDriver::new(peripherals.i2c0, pins.gpio47, pins.gpio48, &config)?;
    let mut camera = Camera::start(PinDriver::output(pins.gpio18)?)?;

    let before = (free_internal_ram(), free_external_ram());
    let loading = Instant::now();
    let mut detector = Detector::load()?;
    log::info!(
        "object model loaded in {:?}; it took {} bytes of internal and {} bytes of external RAM and uses {} bytes of its pool",
        loading.elapsed(),
        before.0.saturating_sub(free_internal_ram()),
        before.1.saturating_sub(free_external_ram()),
        detector.pool_used()
    );

    let watcher = thread::Builder::new()
        .name("objects".into())
        .stack_size(STACK_SIZE)
        .spawn(move || watch(&mut camera, &mut detector))?;

    watcher.join().map_err(|_| "the object thread panicked")?;
    log::info!("done");

    loop {
        thread::sleep(Duration::from_mins(1));
    }
}
