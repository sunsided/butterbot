//! Phase 5, first step: the camera.
//!
//! Starts the camera, takes a few pictures, compresses them as the camera feed will, and
//! writes one to the log as hex digits between two marker lines. No Bluetooth, no motors.

use butterbot_firmware::camera::Camera;
use butterbot_firmware::diagnostics::{free_external_ram, free_internal_ram, unused_stack};
use esp_idf_svc::hal::gpio::PinDriver;
use esp_idf_svc::hal::i2c::{I2cConfig, I2cDriver};
use esp_idf_svc::hal::peripherals::Peripherals;
use esp_idf_svc::hal::units::FromValueType;
use esp_idf_svc::sys;
use std::error::Error;
use std::fmt::Write as _;
use std::time::{Duration, Instant};

/// Speed of the main I²C bus.
const I2C_KILOHERTZ: u32 = 400;

/// Quality of the compression, as the camera feed of the C++ firmware uses it.
const JPEG_QUALITY: u8 = 15;

/// Number of pictures to take.
const PICTURES: usize = 20;

/// Bytes per line of the picture in the log.
const BYTES_PER_LINE: usize = 48;

/// Writes bytes as hex digits, two per byte.
fn hex(bytes: &[u8]) -> String {
    let mut digits = String::with_capacity(bytes.len() * 2);

    for byte in bytes {
        // Writing to a `String` cannot fail.
        let _ = write!(digits, "{byte:02x}");
    }

    digits
}

/// Mean red, green and blue of RGB565 pixels (high byte first), each scaled to 0 to 255.
/// Tells a dark picture from a wrong colour order without looking at it.
fn mean_colour(pixels: &[u8]) -> (u32, u32, u32) {
    let mut sums = [0_u32; 3];
    let mut count = 0_u32;

    for pair in pixels.chunks_exact(2) {
        let pixel = u32::from(u16::from_be_bytes([pair[0], pair[1]]));

        sums[0] += (pixel >> 11) * 255 / 31;
        sums[1] += ((pixel >> 5) & 0x3f) * 255 / 63;
        sums[2] += (pixel & 0x1f) * 255 / 31;
        count += 1;
    }

    let count = count.max(1);

    (sums[0] / count, sums[1] / count, sums[2] / count)
}

fn main() -> Result<(), Box<dyn Error>> {
    sys::link_patches();
    esp_idf_svc::log::EspLogger::initialize_default();

    let peripherals = Peripherals::take()?;
    let pins = peripherals.pins;

    // The camera driver configures the sensor over this bus.
    let config = I2cConfig::new().baudrate(I2C_KILOHERTZ.kHz().into());
    let _bus = I2cDriver::new(peripherals.i2c0, pins.gpio47, pins.gpio48, &config)?;

    let before = (free_internal_ram(), free_external_ram());
    let mut camera = Camera::start(PinDriver::output(pins.gpio18)?)?;
    log::info!(
        "camera started; it took {} bytes of internal and {} bytes of external RAM",
        before.0.saturating_sub(free_internal_ram()),
        before.1.saturating_sub(free_external_ram())
    );

    let mut last = None;

    for number in 1..=PICTURES {
        let started = Instant::now();

        let Some(mut frame) = camera.capture() else {
            log::error!("picture {number}: none delivered");
            continue;
        };

        let captured = started.elapsed();
        let (width, height, len) = (frame.width(), frame.height(), frame.pixels().len());
        let (red, green, blue) = mean_colour(frame.pixels());

        match frame.to_jpeg(JPEG_QUALITY) {
            Some(jpeg) => {
                log::info!(
                    "picture {number}: {width} x {height}, {len} bytes, mean colour {red}/{green}/{blue} of 255, as JPEG {} bytes; capture {captured:?}, compression {:?}",
                    jpeg.len(),
                    started.elapsed().saturating_sub(captured)
                );
                last = Some(jpeg.to_vec());
            }
            None => log::error!("picture {number}: compression failed"),
        }

        std::thread::sleep(Duration::from_millis(200));
    }

    log::info!(
        "{} bytes of stack unused, {} bytes of internal RAM free",
        unused_stack(),
        free_internal_ram()
    );

    if let Some(jpeg) = last {
        println!("JPEG-BEGIN");

        for line in jpeg.chunks(BYTES_PER_LINE) {
            println!("{}", hex(line));
        }

        println!("JPEG-END");
    }

    drop(camera);
    log::info!("camera stopped");

    loop {
        std::thread::sleep(Duration::from_mins(1));
    }
}
