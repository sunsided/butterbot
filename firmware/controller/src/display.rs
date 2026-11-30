//! The display: an ST7735S panel of 128 by 128 pixels on SPI, set up as `LovyanGFX` does it
//! for the C++ firmware.

use esp_idf_svc::hal::delay::FreeRtos;
use esp_idf_svc::hal::gpio::{AnyIOPin, Gpio14, Gpio15, Output, PinDriver};
use esp_idf_svc::hal::spi::config::{Config, DriverConfig};
use esp_idf_svc::hal::spi::{Dma, SPI2, SpiDeviceDriver, SpiDriver};
use esp_idf_svc::hal::units::Hertz;
use esp_idf_svc::sys::EspError;

/// Width and height of the display in pixels.
pub const SIZE: u16 = 128;

/// Clock of the SPI bus, as in the C++ firmware.
const CLOCK: Hertz = Hertz(40_000_000);

/// Most bytes the bus sends in one piece.
const TRANSFER_BYTES: usize = 4_096;

/// Command: leave sleep mode.
const SLEEP_OUT: u8 = 0x11;

/// Command: colours are not inverted.
const INVERSION_OFF: u8 = 0x20;

/// Command: set the columns that pixels are written to.
const COLUMNS: u8 = 0x2A;

/// Command: set the rows that pixels are written to.
const ROWS: u8 = 0x2B;

/// Command: pixels follow.
const WRITE_PIXELS: u8 = 0x2C;

/// One step of the set-up: a command, its arguments, and the pause after it in ms.
type Step = (u8, &'static [u8], u32);

/// The set-up of an ST7735S, from `Panel_ST7735S` of `LovyanGFX`, followed by what that
/// library adds for this board: 16 bits per pixel in the order blue, green, red.
const SETUP: [Step; 18] = [
    (0x01, &[], 150),
    (SLEEP_OUT, &[], 500),
    (0xB1, &[0x01, 0x2C, 0x2D], 0),
    (0xB2, &[0x01, 0x2C, 0x2D], 0),
    (0xB3, &[0x01, 0x2C, 0x2D, 0x01, 0x2C, 0x2D], 0),
    (0xB4, &[0x07], 0),
    (0xC0, &[0xA2, 0x02, 0x84], 0),
    (0xC1, &[0xC5], 0),
    (0xC2, &[0x0A, 0x00], 0),
    (0xC3, &[0x8A, 0x2A], 0),
    (0xC4, &[0x8A, 0xEE], 0),
    (0xC5, &[0x0E], 0),
    (
        0xE0,
        &[
            0x02, 0x1C, 0x07, 0x12, 0x37, 0x32, 0x29, 0x2D, 0x29, 0x25, 0x2B, 0x39, 0x00, 0x01,
            0x03, 0x10,
        ],
        0,
    ),
    (
        0xE1,
        &[
            0x03, 0x1D, 0x07, 0x06, 0x2E, 0x2C, 0x29, 0x2D, 0x2E, 0x2E, 0x37, 0x3F, 0x00, 0x00,
            0x02, 0x10,
        ],
        0,
    ),
    (0x3A, &[0x05], 0),
    (0x36, &[0x08], 0),
    (INVERSION_OFF, &[], 0),
    (0x13, &[], 10),
];

/// Command: switch the picture on.
const DISPLAY_ON: u8 = 0x29;

/// The display.
pub struct Panel {
    /// The SPI bus; the display is the only device on it and has no chip select.
    spi: SpiDeviceDriver<'static, SpiDriver<'static>>,
    /// Low while a command is sent, high for its arguments and for pixels.
    data: PinDriver<'static, Output>,
}

impl Panel {
    /// Takes the bus and the pins of the display (`TFT_SCK`, `TFT_SDA`, `TFT_DC`,
    /// `TFT_RST`) and sets the display up, see [`Panel::new`].
    ///
    /// # Errors
    ///
    /// Fails if a pin or the bus cannot be driven.
    pub fn open(
        bus: SPI2<'static>,
        clock: Gpio14<'static>,
        pixels: Gpio15<'static>,
        data: PinDriver<'static, Output>,
        reset: PinDriver<'static, Output>,
    ) -> Result<Self, EspError> {
        let spi = SpiDeviceDriver::new_single(
            bus,
            clock,
            pixels,
            None::<AnyIOPin>,
            None::<AnyIOPin>,
            &DriverConfig::new().dma(Dma::Auto(TRANSFER_BYTES)),
            &Config::new().baudrate(CLOCK),
        )?;

        Self::new(spi, data, reset)
    }

    /// Resets the display with its reset pin and sets it up. The picture is black after.
    ///
    /// # Errors
    ///
    /// Fails if a pin or the bus cannot be driven.
    pub fn new(
        spi: SpiDeviceDriver<'static, SpiDriver<'static>>,
        data: PinDriver<'static, Output>,
        mut reset: PinDriver<'static, Output>,
    ) -> Result<Self, EspError> {
        let mut panel = Self { spi, data };

        reset.set_low()?;
        FreeRtos::delay_ms(10);
        reset.set_high()?;
        FreeRtos::delay_ms(120);
        // The pin has to stay high for as long as the display is used.
        core::mem::forget(reset);

        for (command, arguments, pause_ms) in SETUP {
            panel.command(command, arguments)?;
            FreeRtos::delay_ms(pause_ms);
        }

        let black = vec![0; usize::from(SIZE) * usize::from(SIZE) * 2];
        panel.draw((0, 0), (SIZE - 1, SIZE - 1), &black)?;
        panel.command(DISPLAY_ON, &[])?;
        FreeRtos::delay_ms(100);

        Ok(panel)
    }

    /// Writes pixels into the rectangle from `first` to `last`, both corners included, as
    /// (column, row). A pixel is two bytes, the high one first; they fill the rectangle
    /// row by row.
    ///
    /// # Errors
    ///
    /// Fails if a pin or the bus cannot be driven.
    pub fn draw(
        &mut self,
        first: (u16, u16),
        last: (u16, u16),
        pixels: &[u8],
    ) -> Result<(), EspError> {
        let range = |from: u16, to: u16| {
            let (from, to) = (from.to_be_bytes(), to.to_be_bytes());
            [from[0], from[1], to[0], to[1]]
        };

        self.command(COLUMNS, &range(first.0, last.0))?;
        self.command(ROWS, &range(first.1, last.1))?;
        self.command(WRITE_PIXELS, pixels)
    }

    /// Sends a command with its arguments.
    fn command(&mut self, command: u8, arguments: &[u8]) -> Result<(), EspError> {
        self.data.set_low()?;
        self.spi.write(&[command])?;
        self.data.set_high()?;

        if arguments.is_empty() {
            return Ok(());
        }

        self.spi.write(arguments)
    }
}
