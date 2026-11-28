//! # Silan SC7A20 accelerometer driver
//!
//! A platform-agnostic driver for the SC7A20 3-axis accelerometer, a functional replacement
//! for the ST LIS3DH, built on [`embedded-hal`] 1.0 and `sc7a20-registers`.
//!
//! The driver runs the chip in one fixed configuration: normal mode (10-bit data), ±2 g,
//! 100 Hz, block data update. [`Sc7a20::init`] applies it. Samples are read one at a time
//! with [`Sc7a20::read_sample`] or in batches from the 32-entry FIFO:
//!
//! 1. [`Sc7a20::start_fifo`] starts collecting.
//! 2. [`Sc7a20::read_fifo`] drains what was collected and restarts the FIFO.
//! 3. [`Sc7a20::stop_fifo`] stops collecting.
//!
//! [`embedded-hal`]: https://crates.io/crates/embedded-hal

#![no_std]

pub use sc7a20_registers as registers;
pub use sc7a20_registers::{ALTERNATE_DEVICE_ADDRESS, DEFAULT_DEVICE_ADDRESS, DEVICE_ID};

use embedded_hal::delay::DelayNs;
use embedded_hal::i2c::I2c;
use sc7a20_registers::prelude::*;
use sc7a20_registers::{
    AUTO_INCREMENT, CtrlReg1, CtrlReg4, CtrlReg5, FifoCtrlReg, FifoMode, FifoSrcReg, FullScale,
    Int1Src, OutputDataRate, RegisterAddress as Reg, WhoAmI,
};

/// The number of samples the FIFO holds. This is the LIS3DH value; the 5-bit fill level
/// field cannot report more than 31.
pub const FIFO_DEPTH: usize = 32;

/// How long [`Sc7a20::init`] waits after configuring the chip, in milliseconds.
const SETTLE_MS: u32 = 5;

/// Output register counts per g in normal mode at ±2 g.
///
/// The 10-bit value is left-justified in 16 bits (64 counts per LSB) and one LSB is 4 mg.
const COUNTS_PER_G: f32 = 16_000.0;

/// An acceleration sample in g, in the axes of the chip.
#[derive(Debug, Copy, Clone, PartialEq, Default)]
pub struct Sample {
    /// Acceleration along the X axis, in g.
    pub x: f32,
    /// Acceleration along the Y axis, in g.
    pub y: f32,
    /// Acceleration along the Z axis, in g.
    pub z: f32,
}

impl Sample {
    /// Converts raw output register values, as read in normal mode at ±2 g.
    #[must_use]
    pub fn from_raw(raw: [i16; 3]) -> Self {
        let [x, y, z] = raw.map(|counts| f32::from(counts) / COUNTS_PER_G);
        Self { x, y, z }
    }
}

/// Driver errors.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Error<E> {
    /// The bus transfer failed.
    I2c(E),
    /// The chip identified itself with this value instead of [`DEVICE_ID`]. Nothing was
    /// configured.
    UnexpectedDeviceId(u8),
}

impl<E> From<E> for Error<E> {
    fn from(error: E) -> Self {
        Self::I2c(error)
    }
}

/// SC7A20 driver.
#[derive(Debug)]
pub struct Sc7a20<I2C> {
    /// The bus the chip is attached to.
    i2c: I2C,
    /// The 7-bit bus address of the chip.
    address: u8,
}

impl<I2C> Sc7a20<I2C>
where
    I2C: I2c,
{
    /// Creates a driver for a chip at [`DEFAULT_DEVICE_ADDRESS`]. Performs no bus access.
    #[must_use]
    pub fn new(i2c: I2C) -> Self {
        Self::with_address(i2c, DEFAULT_DEVICE_ADDRESS)
    }

    /// Creates a driver for a chip at the specified 7-bit address, such as
    /// [`ALTERNATE_DEVICE_ADDRESS`]. Performs no bus access.
    #[must_use]
    pub fn with_address(i2c: I2C, address: u8) -> Self {
        Self { i2c, address }
    }

    /// Consumes the driver and returns the I²C bus.
    #[must_use]
    pub fn release(self) -> I2C {
        self.i2c
    }

    /// Checks the device identification and configures the chip: block data update, normal
    /// mode, ±2 g, 100 Hz, FIFO bypassed. Clears a pending interrupt 1.
    ///
    /// # Errors
    ///
    /// Returns [`Error::UnexpectedDeviceId`] if another chip answers, and [`Error::I2c`] if
    /// a transfer fails.
    pub fn init<D: DelayNs>(&mut self, delay: &mut D) -> Result<(), Error<I2C::Error>> {
        let id = self.read_register::<WhoAmI>()?.id();

        if id != DEVICE_ID {
            return Err(Error::UnexpectedDeviceId(id));
        }

        self.modify_register(|r: CtrlReg4| r.with_bdu(true))?;
        self.read_register::<Int1Src>()?;
        self.modify_register(|r: CtrlReg1| r.with_lpen(false))?;
        self.modify_register(|r: CtrlReg4| r.with_hr(false).with_fs(FullScale::G2))?;
        self.modify_register(|r: CtrlReg1| r.with_odr(OutputDataRate::Hz100))?;
        self.set_fifo_mode(FifoMode::Bypass)?;
        delay.delay_ms(SETTLE_MS);

        Ok(())
    }

    /// Reads the output registers of all three axes in one transfer.
    ///
    /// The values are left-justified two's complement numbers in X, Y, Z order.
    ///
    /// # Errors
    ///
    /// Returns the bus error if the transfer fails.
    pub fn read_raw(&mut self) -> Result<[i16; 3], I2C::Error> {
        let mut raw = [0; 6];
        self.i2c.write_read(
            self.address,
            &[Reg::OUT_X_L.addr() | AUTO_INCREMENT],
            &mut raw,
        )?;

        Ok([
            i16::from_le_bytes([raw[0], raw[1]]),
            i16::from_le_bytes([raw[2], raw[3]]),
            i16::from_le_bytes([raw[4], raw[5]]),
        ])
    }

    /// Reads one sample. With the FIFO running, this takes the oldest sample out of it.
    ///
    /// # Errors
    ///
    /// Returns the bus error if the transfer fails.
    pub fn read_sample(&mut self) -> Result<Sample, I2C::Error> {
        Ok(Sample::from_raw(self.read_raw()?))
    }

    /// Enables the FIFO and starts collecting samples.
    ///
    /// # Errors
    ///
    /// Returns the bus error if a transfer fails.
    pub fn start_fifo(&mut self) -> Result<(), I2C::Error> {
        self.set_fifo_mode(FifoMode::StreamToFifo)?;
        self.modify_register(|r: CtrlReg5| r.with_fifo_en(true))
    }

    /// Stops collecting samples and disables the FIFO. Unread samples are discarded.
    ///
    /// # Errors
    ///
    /// Returns the bus error if a transfer fails.
    pub fn stop_fifo(&mut self) -> Result<(), I2C::Error> {
        self.set_fifo_mode(FifoMode::Bypass)?;
        self.modify_register(|r: CtrlReg5| r.with_fifo_en(false))
    }

    /// Drains the FIFO into `samples`, oldest first, and restarts it. Returns the number of
    /// samples written.
    ///
    /// Collecting pauses while the FIFO is read. Samples beyond the length of `samples` are
    /// discarded; a buffer of [`FIFO_DEPTH`] entries never loses any.
    ///
    /// # Errors
    ///
    /// Returns the bus error if a transfer fails. The FIFO may then be left paused; call
    /// [`start_fifo`](Self::start_fifo) to resume.
    pub fn read_fifo(&mut self, samples: &mut [Sample]) -> Result<usize, I2C::Error> {
        self.set_fifo_mode(FifoMode::Fifo)?;

        let level = usize::from(self.read_register::<FifoSrcReg>()?.fss());
        let count = level.min(samples.len());

        for sample in &mut samples[..count] {
            *sample = self.read_sample()?;
        }

        // Only a pass through bypass mode resets the FIFO content.
        self.set_fifo_mode(FifoMode::Bypass)?;
        self.set_fifo_mode(FifoMode::StreamToFifo)?;

        Ok(count)
    }

    /// Switches the FIFO mode and leaves trigger and watermark as they are.
    fn set_fifo_mode(&mut self, mode: FifoMode) -> Result<(), I2C::Error> {
        self.modify_register(|r: FifoCtrlReg| r.with_fm(mode))
    }

    /// Reads a single register.
    ///
    /// # Errors
    ///
    /// Returns the bus error if the transfer fails.
    pub fn read_register<R>(&mut self) -> Result<R, I2C::Error>
    where
        R: ReadableRegister,
    {
        let mut buffer = [0];
        self.i2c
            .write_read(self.address, &[*R::REGISTER_ADDRESS], &mut buffer)?;

        Ok(R::from_bits(buffer[0]))
    }

    /// Writes a single register.
    ///
    /// # Errors
    ///
    /// Returns the bus error if the transfer fails.
    pub fn write_register<R>(&mut self, register: R) -> Result<(), I2C::Error>
    where
        R: WritableRegister,
    {
        self.i2c
            .write(self.address, &[*R::REGISTER_ADDRESS, register.to_bits()])
    }

    /// Reads, modifies and writes back a single register.
    ///
    /// # Errors
    ///
    /// Returns the bus error if a transfer fails.
    pub fn modify_register<R, F>(&mut self, f: F) -> Result<(), I2C::Error>
    where
        R: ReadableRegister + WritableRegister,
        F: FnOnce(R) -> R,
    {
        let register = self.read_register::<R>()?;
        self.write_register(f(register))
    }
}
