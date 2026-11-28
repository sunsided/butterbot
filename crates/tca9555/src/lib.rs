//! # TI TCA9555 I/O expander driver
//!
//! A platform-agnostic driver for the TI TCA9555 16-bit I²C I/O expander and its clone, the
//! XINLUDA XL9555, built on [`embedded-hal`] 1.0 and `tca9555-registers`.
//!
//! ## Pins
//!
//! All methods take and return both ports as one `u16`: bits 0 to 7 belong to pins `P00` to
//! `P07`, bits 8 to 15 to pins `P10` to `P17`. Methods that change some pins take a mask of
//! the pins to change and leave the others as they are.
//!
//! After power-on, all pins are inputs and the output latch is `0xFFFF`. To make a pin an
//! output without a glitch, use [`Tca9555::make_outputs`]: it sets the output latch before
//! switching the direction.
//!
//! [`embedded-hal`]: https://crates.io/crates/embedded-hal

#![no_std]

pub use tca9555_registers as registers;
pub use tca9555_registers::DEFAULT_DEVICE_ADDRESS;

use embedded_hal::i2c::I2c;
use tca9555_registers::RegisterAddress as Reg;
use tca9555_registers::prelude::*;

/// TCA9555 driver.
#[derive(Debug)]
pub struct Tca9555<I2C> {
    /// The bus the chip is attached to.
    i2c: I2C,
    /// The 7-bit bus address of the chip.
    address: u8,
}

impl<I2C> Tca9555<I2C>
where
    I2C: I2c,
{
    /// Creates a driver for a chip at [`DEFAULT_DEVICE_ADDRESS`]. Performs no bus access.
    #[must_use]
    pub fn new(i2c: I2C) -> Self {
        Self::with_address(i2c, DEFAULT_DEVICE_ADDRESS)
    }

    /// Creates a driver for a chip at the specified 7-bit address, `0x20` to `0x27`.
    /// Performs no bus access.
    #[must_use]
    pub fn with_address(i2c: I2C, address: u8) -> Self {
        Self { i2c, address }
    }

    /// Consumes the driver and returns the I²C bus.
    #[must_use]
    pub fn release(self) -> I2C {
        self.i2c
    }

    /// Reads the pin levels, inverted where polarity inversion is enabled. Clears the
    /// interrupt. Pins configured as outputs report their actual level.
    ///
    /// # Errors
    ///
    /// Returns the bus error if the transfer fails.
    pub fn read_inputs(&mut self) -> Result<u16, I2C::Error> {
        self.read_pair(Reg::INPUT_PORT_0)
    }

    /// Reads the output latch. Returns the latched levels, not the pin levels.
    ///
    /// # Errors
    ///
    /// Returns the bus error if the transfer fails.
    pub fn read_outputs(&mut self) -> Result<u16, I2C::Error> {
        self.read_pair(Reg::OUTPUT_PORT_0)
    }

    /// Writes the output latch. Only pins configured as outputs drive its levels.
    ///
    /// # Errors
    ///
    /// Returns the bus error if the transfer fails.
    pub fn write_outputs(&mut self, levels: u16) -> Result<(), I2C::Error> {
        self.write_pair(Reg::OUTPUT_PORT_0, levels)
    }

    /// Sets the output latch of the masked pins high.
    ///
    /// # Errors
    ///
    /// Returns the bus error if a transfer fails.
    pub fn set_high(&mut self, pins: u16) -> Result<(), I2C::Error> {
        let latch = self.read_outputs()?;
        self.write_outputs(latch | pins)
    }

    /// Sets the output latch of the masked pins low.
    ///
    /// # Errors
    ///
    /// Returns the bus error if a transfer fails.
    pub fn set_low(&mut self, pins: u16) -> Result<(), I2C::Error> {
        let latch = self.read_outputs()?;
        self.write_outputs(latch & !pins)
    }

    /// Reads which pins have their input polarity inverted.
    ///
    /// # Errors
    ///
    /// Returns the bus error if the transfer fails.
    pub fn read_polarity_inversion(&mut self) -> Result<u16, I2C::Error> {
        self.read_pair(Reg::POLARITY_INVERSION_0)
    }

    /// Selects the pins whose input polarity is inverted.
    ///
    /// # Errors
    ///
    /// Returns the bus error if the transfer fails.
    pub fn write_polarity_inversion(&mut self, pins: u16) -> Result<(), I2C::Error> {
        self.write_pair(Reg::POLARITY_INVERSION_0, pins)
    }

    /// Reads the pin directions: a set bit is an input, a cleared bit an output.
    ///
    /// # Errors
    ///
    /// Returns the bus error if the transfer fails.
    pub fn read_configuration(&mut self) -> Result<u16, I2C::Error> {
        self.read_pair(Reg::CONFIGURATION_0)
    }

    /// Writes the pin directions: a set bit makes the pin an input, a cleared bit an output.
    ///
    /// Prefer [`make_outputs`](Self::make_outputs) to turn pins into outputs.
    ///
    /// # Errors
    ///
    /// Returns the bus error if the transfer fails.
    pub fn write_configuration(&mut self, inputs: u16) -> Result<(), I2C::Error> {
        self.write_pair(Reg::CONFIGURATION_0, inputs)
    }

    /// Makes the masked pins high-impedance inputs.
    ///
    /// # Errors
    ///
    /// Returns the bus error if a transfer fails.
    pub fn make_inputs(&mut self, pins: u16) -> Result<(), I2C::Error> {
        let inputs = self.read_configuration()?;
        self.write_configuration(inputs | pins)
    }

    /// Makes the masked pins outputs driving the matching bits of `levels`.
    ///
    /// Writes the output latch before the direction, so the pins never drive a stale latch
    /// value.
    ///
    /// # Errors
    ///
    /// Returns the bus error if a transfer fails. The latch may then already be written
    /// while the direction is unchanged.
    pub fn make_outputs(&mut self, pins: u16, levels: u16) -> Result<(), I2C::Error> {
        let latch = self.read_outputs()?;
        let inputs = self.read_configuration()?;

        self.write_outputs(latch & !pins | levels & pins)?;
        self.write_configuration(inputs & !pins)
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

    /// Reads both registers of the pair that starts at `first`, port 0 in the low byte.
    fn read_pair(&mut self, first: Reg) -> Result<u16, I2C::Error> {
        let mut buffer = [0; 2];
        self.i2c
            .write_read(self.address, &[first.addr()], &mut buffer)?;

        Ok(u16::from_le_bytes(buffer))
    }

    /// Writes both registers of the pair that starts at `first`, port 0 from the low byte.
    fn write_pair(&mut self, first: Reg, value: u16) -> Result<(), I2C::Error> {
        let [port0, port1] = value.to_le_bytes();
        self.i2c.write(self.address, &[first.addr(), port0, port1])
    }
}
