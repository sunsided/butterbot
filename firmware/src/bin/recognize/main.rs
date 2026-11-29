//! Phase 5, third step: face recognition.
//!
//! Runs through the life of a known face and logs each step: look at the stored faces,
//! watch without knowing anybody, learn the face in view, watch again, forget it.
//!
//! **This changes the faces stored on the robot:** it adds one and, at the end, forgets all.
//! No Bluetooth, no motors.

use butterbot_firmware::camera::Camera;
use butterbot_firmware::diagnostics::{free_external_ram, free_internal_ram, unused_stack};
use butterbot_firmware::faces::{Detector, Recognizer};
use butterbot_vision::face::largest;
use esp_idf_svc::fs::spiffs::Spiffs;
use esp_idf_svc::hal::gpio::PinDriver;
use esp_idf_svc::hal::i2c::{I2cConfig, I2cDriver};
use esp_idf_svc::hal::peripherals::Peripherals;
use esp_idf_svc::hal::units::FromValueType;
use esp_idf_svc::io::vfs::MountedSpiffs;
use esp_idf_svc::sys;
use std::error::Error;
use std::thread;
use std::time::{Duration, Instant};

/// Speed of the main I²C bus.
const I2C_KILOHERTZ: u32 = 400;

/// The file with the known faces, as in the C++ firmware.
const FACES_FILE: &core::ffi::CStr = c"/spiffs/face.db";

/// How long the robot watches before it learns a face.
const WATCH_BEFORE: Duration = Duration::from_secs(10);

/// How long the robot watches after it learned a face.
const WATCH_AFTER: Duration = Duration::from_mins(1);

/// How long the robot waits for a face to learn.
const LEARN_WITHIN: Duration = Duration::from_mins(2);

/// A face is learned only when the detector is this sure of it.
const LEARN_SCORE: f32 = 0.8;

/// Stack of the thread that runs the models, in bytes. Generous, to measure the need.
const STACK_SIZE: usize = 32 * 1024;

/// Logs the size of the file with the known faces, or that there is none.
fn log_faces_file() {
    match std::fs::metadata("/spiffs/face.db") {
        Ok(file) => log::info!("faces file: {} bytes", file.len()),
        Err(error) => log::info!("faces file: none ({error})"),
    }
}

/// Watches for `time` and logs every picture with a face: whether it is a known one.
fn watch(
    camera: &mut Camera,
    detector: &mut Detector,
    recognizer: &mut Recognizer,
    time: Duration,
) {
    let started = Instant::now();
    let (mut with_face, mut known) = (0_u32, 0_u32);

    while started.elapsed() < time {
        let Some(picture) = camera.capture() else {
            thread::sleep(Duration::from_millis(100));
            continue;
        };

        let run = Instant::now();
        let (faces, similarity) = recognizer.look(detector, &picture);
        let took = run.elapsed();

        drop(picture);

        if faces.is_empty() {
            continue;
        }

        with_face += 1;
        known += u32::from(similarity.is_some());

        if with_face % 5 == 1 {
            match similarity {
                Some(similarity) => {
                    log::info!("known face, similarity {similarity:.2}, in {took:?}");
                }
                None => log::info!("unknown face in {took:?}"),
            }
        }
    }

    log::info!(
        "watched {time:?}: {with_face} pictures with a face, {known} of them known; {} bytes of stack unused",
        unused_stack()
    );
}

/// Waits for a clear face and learns it. Returns whether one was learned.
fn learn(camera: &mut Camera, detector: &mut Detector, recognizer: &mut Recognizer) -> bool {
    let started = Instant::now();

    while started.elapsed() < LEARN_WITHIN {
        let Some(picture) = camera.capture() else {
            thread::sleep(Duration::from_millis(100));
            continue;
        };

        // A look first: a face is stored only from a picture the detector is sure about.
        let clear =
            largest(&detector.detect(&picture)).is_some_and(|face| face.score >= LEARN_SCORE);

        if clear {
            let (_, learned) = recognizer.learn(detector, &picture);

            return learned;
        }
    }

    false
}

/// The steps of the check, in order.
fn run(camera: &mut Camera, detector: &mut Detector, recognizer: &mut Recognizer) {
    log::info!("step 1: watching without a known face");
    watch(camera, detector, recognizer, WATCH_BEFORE);

    log::info!("step 2: learning the face in view");
    let learned = learn(camera, detector, recognizer);
    log::info!("learned: {learned}; known faces: {}", recognizer.known());
    log_faces_file();

    log::info!("step 3: watching with a known face");
    watch(camera, detector, recognizer, WATCH_AFTER);

    log::info!("step 4: forgetting");
    let forgot = recognizer.forget();
    log::info!("forgot: {forgot}; known faces: {}", recognizer.known());
    log_faces_file();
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

    // SAFETY: nothing else in this firmware touches the storage partition.
    let spiffs = unsafe { Spiffs::new("storage") }?;
    let _mounted = MountedSpiffs::mount(spiffs, "/spiffs", 16)?;
    log_faces_file();

    let mut detector = Detector::load().ok_or("no memory for the face detector")?;
    let before = (free_internal_ram(), free_external_ram());
    let loading = Instant::now();
    let mut recognizer = Recognizer::open(FACES_FILE).ok_or("no memory for the face recognizer")?;
    log::info!(
        "recognizer loaded in {:?}; it took {} bytes of internal and {} bytes of external RAM; known faces: {}",
        loading.elapsed(),
        before.0.saturating_sub(free_internal_ram()),
        before.1.saturating_sub(free_external_ram()),
        recognizer.known()
    );
    log_faces_file();

    let runner = thread::Builder::new()
        .name("faces".into())
        .stack_size(STACK_SIZE)
        .spawn(move || run(&mut camera, &mut detector, &mut recognizer))?;

    runner.join().map_err(|_| "the face thread panicked")?;
    log::info!("done");

    loop {
        thread::sleep(Duration::from_mins(1));
    }
}
