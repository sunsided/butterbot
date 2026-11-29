//! The camera of the robot: an OV3660 behind the camera driver of ESP-IDF.
//!
//! The sensor delivers small pictures (128 × 128 pixels, 16 bits each) into external RAM.
//! They feed the picture on the controller, and later face and object detection.
//!
//! The driver configures the sensor over the main I²C bus. That bus has to be set up before
//! the camera starts, and stays in use by it.

use esp_idf_svc::hal::gpio::{Output, PinDriver};
use esp_idf_svc::sys::camera as driver;
use esp_idf_svc::sys::{self, EspError};

/// Pin of the pixel clock the robot gives the sensor.
const PIN_XCLK: i32 = 15;

/// Pins of the eight data lines, from D0 to D7.
const PINS_DATA: [i32; 8] = [10, 8, 7, 9, 11, 13, 14, 16];

/// Pin of the frame signal.
const PIN_VSYNC: i32 = 21;

/// Pin of the line signal.
const PIN_HREF: i32 = 17;

/// Pin of the clock the sensor gives with its data.
const PIN_PCLK: i32 = 12;

/// Frequency of the clock for the sensor, as in the C++ firmware.
const XCLK_HZ: i32 = 27_000_000;

/// I²C port the sensor is configured over: the main bus.
const I2C_PORT: i32 = 0;

/// Marks a pin the driver shall not touch.
const UNUSED: i32 = -1;

/// Width and height of a picture, in pixels.
pub const SIDE: usize = 128;

/// Why the camera did not start.
#[derive(Debug)]
pub enum Error {
    /// The driver failed, for example because no sensor answers.
    Esp(EspError),
    /// The driver started, but gives no access to the sensor.
    NoSensor,
}

impl core::fmt::Display for Error {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Esp(error) => write!(f, "camera driver: {error}"),
            Self::NoSensor => f.write_str("camera driver gives no access to the sensor"),
        }
    }
}

impl std::error::Error for Error {}

impl From<EspError> for Error {
    fn from(error: EspError) -> Self {
        Self::Esp(error)
    }
}

/// The running camera. Dropping it stops the driver and powers the sensor down.
pub struct Camera {
    /// The power-down line of the sensor; high switches it off.
    power_down: PinDriver<'static, Output>,
}

impl Camera {
    /// Powers the sensor up and starts the driver, set up as in the C++ firmware: pictures
    /// of [`SIDE`] × [`SIDE`] pixels in RGB565, flipped upright.
    ///
    /// The main I²C bus (port 0) has to be set up already.
    ///
    /// # Errors
    ///
    /// See [`Error`]. The sensor is powered down again after a failure.
    pub fn start(mut power_down: PinDriver<'static, Output>) -> Result<Self, Error> {
        power_down.set_low()?;

        let camera = Self { power_down };

        // SAFETY: the configuration is valid for the call; the driver copies what it keeps.
        sys::esp!(unsafe { driver::esp_camera_init(&configuration()) })?;

        // From here on, dropping `camera` stops the driver again.
        // SAFETY: the driver is running; it returns null or a sensor that lives as long as it.
        let sensor = unsafe { driver::esp_camera_sensor_get().as_mut() }.ok_or(Error::NoSensor)?;

        // SAFETY: the two setters belong to this sensor and take it with an on/off value.
        unsafe {
            if let Some(set_hmirror) = sensor.set_hmirror {
                set_hmirror(sensor, 0);
            }

            if let Some(set_vflip) = sensor.set_vflip {
                set_vflip(sensor, 1);
            }
        }

        Ok(camera)
    }

    /// Takes the most recent picture. `None` if the sensor delivered none in time.
    ///
    /// The camera holds one picture at a time, hence the exclusive borrow.
    pub fn capture(&mut self) -> Option<Frame<'_>> {
        // SAFETY: the driver is running. It returns null or a picture that stays valid until
        // it is handed back, which `Frame` does when dropped.
        let buffer = unsafe { driver::esp_camera_fb_get().as_mut() }?;

        Some(Frame { buffer })
    }
}

impl Drop for Camera {
    fn drop(&mut self) {
        // SAFETY: no picture is out, because every `Frame` borrows the camera. Stopping a
        // driver that did not start is an error the driver reports, nothing more.
        let stopped = sys::esp!(unsafe { driver::esp_camera_deinit() });

        if let Err(error) = stopped {
            log::debug!("camera driver was not running: {error}");
        }

        if let Err(error) = self.power_down.set_high() {
            log::warn!("cannot power the camera down: {error}");
        }
    }
}

/// The settings of the driver, as in the C++ firmware.
fn configuration() -> driver::camera_config_t {
    let [d0, d1, d2, d3, d4, d5, d6, d7] = PINS_DATA;

    driver::camera_config_t {
        // The power-down line is driven by `Camera`, as the C++ firmware does it.
        pin_pwdn: UNUSED,
        pin_reset: UNUSED,
        pin_xclk: PIN_XCLK,
        // No pins: the driver uses the I²C port that is set up already.
        __bindgen_anon_1: driver::camera_config_t__bindgen_ty_1 {
            pin_sccb_sda: UNUSED,
        },
        __bindgen_anon_2: driver::camera_config_t__bindgen_ty_2 {
            pin_sccb_scl: UNUSED,
        },
        pin_d7: d7,
        pin_d6: d6,
        pin_d5: d5,
        pin_d4: d4,
        pin_d3: d3,
        pin_d2: d2,
        pin_d1: d1,
        pin_d0: d0,
        pin_vsync: PIN_VSYNC,
        pin_href: PIN_HREF,
        pin_pclk: PIN_PCLK,
        xclk_freq_hz: XCLK_HZ,
        ledc_timer: driver::ledc_timer_t_LEDC_TIMER_0,
        ledc_channel: driver::ledc_channel_t_LEDC_CHANNEL_0,
        pixel_format: driver::pixformat_t_PIXFORMAT_RGB565,
        frame_size: driver::framesize_t_FRAMESIZE_128X128,
        jpeg_quality: 0,
        fb_count: 1,
        fb_location: driver::camera_fb_location_t_CAMERA_FB_IN_PSRAM,
        grab_mode: driver::camera_grab_mode_t_CAMERA_GRAB_LATEST,
        sccb_i2c_port: I2C_PORT,
    }
}

/// A picture of the camera. Dropping it hands its memory back to the driver.
pub struct Frame<'a> {
    /// The picture in the memory of the driver.
    buffer: &'a mut driver::camera_fb_t,
}

impl Frame<'_> {
    /// Width of the picture, in pixels.
    #[must_use]
    pub fn width(&self) -> usize {
        self.buffer.width
    }

    /// Height of the picture, in pixels.
    #[must_use]
    pub fn height(&self) -> usize {
        self.buffer.height
    }

    /// The pixels, row by row, two bytes each (RGB565, high byte first).
    #[must_use]
    pub fn pixels(&self) -> &[u8] {
        // SAFETY: the driver filled `len` bytes at `buf`, and they stay valid and unchanged
        // until the picture is handed back.
        unsafe { core::slice::from_raw_parts(self.buffer.buf, self.buffer.len) }
    }

    /// Compresses the picture to a JPEG; `quality` runs from 1 (worst) to 100. `None` if
    /// the encoder fails, for example for lack of memory.
    #[must_use]
    pub fn to_jpeg(&mut self, quality: u8) -> Option<Jpeg> {
        let mut data = core::ptr::null_mut();
        let mut len = 0;

        // SAFETY: the picture is valid; the encoder reads it and stores a buffer it allocated
        // and its length in the two out parameters.
        let encoded = unsafe {
            driver::frame2jpg(&raw mut *self.buffer, quality, &raw mut data, &raw mut len)
        };

        // Owns the buffer from here on, so that it is freed on every path.
        let jpeg = (!data.is_null()).then_some(Jpeg { data, len });

        jpeg.filter(|_| encoded)
    }
}

impl Drop for Frame<'_> {
    fn drop(&mut self) {
        // SAFETY: the picture came from `esp_camera_fb_get` and is handed back once.
        unsafe { driver::esp_camera_fb_return(&raw mut *self.buffer) };
    }
}

/// A compressed picture, in memory the encoder allocated.
pub struct Jpeg {
    /// Start of the data; never null.
    data: *mut u8,
    /// Length of the data in bytes.
    len: usize,
}

impl core::ops::Deref for Jpeg {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        // SAFETY: the encoder wrote `len` bytes at `data`, and nothing else has access.
        unsafe { core::slice::from_raw_parts(self.data, self.len) }
    }
}

impl Drop for Jpeg {
    fn drop(&mut self) {
        // SAFETY: the encoder allocated the buffer with `malloc`, and it is freed once.
        unsafe { sys::free(self.data.cast()) };
    }
}

// SAFETY: the buffer is plain memory owned by this value alone.
unsafe impl Send for Jpeg {}
