//! Phase 5, second step: face detection.
//!
//! Takes pictures for a while and logs the faces the detector finds in them. No Bluetooth,
//! no motors, and nothing stored on the robot is read or changed.

use butterbot_firmware::camera::Camera;
use butterbot_firmware::diagnostics::{free_external_ram, free_internal_ram, unused_stack};
use butterbot_firmware::faces::Detector;
use butterbot_vision::face::largest;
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

/// Stack of the thread that runs the detector, in bytes. Generous, to measure the need.
const STACK_SIZE: usize = 32 * 1024;

/// Runs the detector on pictures until the time is up, and logs what it finds.
fn watch(camera: &mut Camera, detector: &mut Detector) {
    let started = Instant::now();
    let mut pictures = 0_u32;

    while started.elapsed() < RUN_FOR {
        let Some(picture) = camera.capture() else {
            log::error!("no picture");
            thread::sleep(Duration::from_millis(100));
            continue;
        };

        let (width, height) = (picture.width(), picture.height());
        let run = Instant::now();
        let faces = detector.detect(&picture);
        let took = run.elapsed();

        drop(picture);
        pictures += 1;

        if let Some(face) = largest(&faces) {
            let place = face.place(
                u16::try_from(width).unwrap_or(u16::MAX),
                u16::try_from(height).unwrap_or(u16::MAX),
            );

            log::info!(
                "{} face(s) in {took:?}; largest at {:.2}/{:.2}, size {:.2} x {:.2}, score {:.2}",
                faces.len(),
                place.x,
                place.y,
                place.width,
                place.height,
                face.score
            );
        } else if pictures.is_multiple_of(20) {
            log::info!(
                "no face in {took:?}; {} bytes of stack unused, {} bytes of internal RAM free",
                unused_stack(),
                free_internal_ram()
            );
        }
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
    let mut detector = Detector::load().ok_or("no memory for the face detector")?;
    log::info!(
        "face detector loaded in {:?}; it took {} bytes of internal and {} bytes of external RAM",
        loading.elapsed(),
        before.0.saturating_sub(free_internal_ram()),
        before.1.saturating_sub(free_external_ram())
    );

    let watcher = thread::Builder::new()
        .name("faces".into())
        .stack_size(STACK_SIZE)
        .spawn(move || watch(&mut camera, &mut detector))?;

    watcher.join().map_err(|_| "the face thread panicked")?;
    log::info!("done");

    loop {
        thread::sleep(Duration::from_mins(1));
    }
}
