//! # BM8563 real-time clock driver
//!
//! A platform-agnostic driver for the BM8563 real-time clock and calendar, a clone of the
//! NXP PCF8563, built on [`embedded-hal`] 1.0 and `bm8563-registers`.
//!
//! The driver reads and writes the date and time. The century flag of the chip selects
//! between the years 19xx (cleared) and 20xx (set). The BM8563 does not toggle the flag by
//! itself when the year rolls over from 99 to 00.
//!
//! Alarm, timer and clock output are reachable through [`Bm8563::read_register`] and
//! [`Bm8563::write_register`].
//!
//! [`embedded-hal`]: https://crates.io/crates/embedded-hal

#![no_std]

pub use bm8563_registers as registers;
pub use bm8563_registers::DEFAULT_DEVICE_ADDRESS;

use bm8563_registers::prelude::*;
use bm8563_registers::{
    CenturyMonths, ControlStatus1, ControlStatus2, Days, Hours, Minutes, VlSeconds, Weekdays, Years,
};
use embedded_hal::i2c::I2c;

/// A calendar date and time of day.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct DateTime {
    /// The year, `1900` to `2099`.
    pub year: u16,
    /// The month, `1` to `12`.
    pub month: u8,
    /// The day of the month, `1` to `31`. The chip handles month lengths and leap years.
    pub day: u8,
    /// The day of the week, `0` to `6`. The chip only counts; `0` is Sunday if the
    /// application follows the C `tm_wday` convention.
    pub weekday: u8,
    /// The hour, `0` to `23`.
    pub hours: u8,
    /// The minute, `0` to `59`.
    pub minutes: u8,
    /// The second, `0` to `59`.
    pub seconds: u8,
}

impl DateTime {
    /// Returns whether every field is within the range the chip can store.
    #[must_use]
    pub const fn is_valid(&self) -> bool {
        matches!(self.year, 1900..=2099)
            && matches!(self.month, 1..=12)
            && matches!(self.day, 1..=31)
            && self.weekday <= 6
            && self.hours <= 23
            && self.minutes <= 59
            && self.seconds <= 59
    }

    /// Encodes the fields as the seven time registers, seconds first.
    ///
    /// The voltage-low flag is written as cleared: setting the time makes it valid again.
    fn to_registers(self) -> [u8; 7] {
        let year = year_in_century(self.year);
        let (seconds, minutes) = (digits(self.seconds), digits(self.minutes));
        let (hours, day) = (digits(self.hours), digits(self.day));
        let (month, year_digits) = (digits(self.month), digits(year));

        [
            VlSeconds::new()
                .with_vl(false)
                .with_tens(seconds.0)
                .with_units(seconds.1)
                .into(),
            Minutes::new()
                .with_tens(minutes.0)
                .with_units(minutes.1)
                .into(),
            Hours::new().with_tens(hours.0).with_units(hours.1).into(),
            Days::new().with_tens(day.0).with_units(day.1).into(),
            Weekdays::new().with_weekday(self.weekday).into(),
            CenturyMonths::new()
                .with_century(self.year >= 2000)
                .with_tens(month.0)
                .with_units(month.1)
                .into(),
            Years::new()
                .with_tens(year_digits.0)
                .with_units(year_digits.1)
                .into(),
        ]
    }

    /// Decodes the seven time registers, seconds first. Undefined bits are ignored.
    fn from_registers(raw: [u8; 7]) -> Self {
        let seconds = VlSeconds::from(raw[0]);
        let minutes = Minutes::from(raw[1]);
        let hours = Hours::from(raw[2]);
        let days = Days::from(raw[3]);
        let months = CenturyMonths::from(raw[5]);
        let years = Years::from(raw[6]);
        let century = if months.century() { 2000 } else { 1900 };

        Self {
            year: century + u16::from(number(years.tens(), years.units())),
            month: number(months.tens(), months.units()),
            day: number(days.tens(), days.units()),
            weekday: Weekdays::from(raw[4]).weekday(),
            hours: number(hours.tens(), hours.units()),
            minutes: number(minutes.tens(), minutes.units()),
            seconds: number(seconds.tens(), seconds.units()),
        }
    }
}

/// Splits a value below 100 into its tens and units digits.
const fn digits(value: u8) -> (u8, u8) {
    (value / 10, value % 10)
}

/// Combines a tens and a units digit into a value.
const fn number(tens: u8, units: u8) -> u8 {
    tens * 10 + units
}

/// Returns the last two digits of a year.
fn year_in_century(year: u16) -> u8 {
    u8::try_from(year % 100).expect("a value below 100 fits into a byte")
}

/// Driver errors.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Error<E> {
    /// The bus transfer failed.
    I2c(E),
    /// A [`DateTime`] field is outside the range the chip can store. Nothing was written.
    InvalidDateTime,
}

impl<E> From<E> for Error<E> {
    fn from(error: E) -> Self {
        Self::I2c(error)
    }
}

/// BM8563 driver.
#[derive(Debug)]
pub struct Bm8563<I2C> {
    /// The bus the chip is attached to.
    i2c: I2C,
    /// The 7-bit bus address of the chip.
    address: u8,
}

impl<I2C> Bm8563<I2C>
where
    I2C: I2c,
{
    /// Creates a driver for a chip at [`DEFAULT_DEVICE_ADDRESS`]. Performs no bus access.
    #[must_use]
    pub fn new(i2c: I2C) -> Self {
        Self {
            i2c,
            address: DEFAULT_DEVICE_ADDRESS,
        }
    }

    /// Consumes the driver and returns the I²C bus.
    #[must_use]
    pub fn release(self) -> I2C {
        self.i2c
    }

    /// Puts the chip into normal operation: clears both control and status registers.
    ///
    /// This starts the clock, leaves the test modes, clears the alarm and timer flags and
    /// disables their interrupts. The time is not touched.
    ///
    /// # Errors
    ///
    /// Returns the bus error if the transfer fails.
    pub fn init(&mut self) -> Result<(), I2C::Error> {
        let control1: u8 = ControlStatus1::new().with_testc(false).into();
        let control2: u8 = ControlStatus2::new().into();

        self.i2c.write(
            self.address,
            &[*ControlStatus1::REGISTER_ADDRESS, control1, control2],
        )
    }

    /// Reads the date and time in one transfer.
    ///
    /// The result is only meaningful while the voltage-low flag ([`VlSeconds::vl`]) is
    /// cleared.
    ///
    /// # Errors
    ///
    /// Returns the bus error if the transfer fails.
    pub fn read_datetime(&mut self) -> Result<DateTime, I2C::Error> {
        let mut raw = [0; 7];
        self.i2c
            .write_read(self.address, &[*VlSeconds::REGISTER_ADDRESS], &mut raw)?;

        Ok(DateTime::from_registers(raw))
    }

    /// Writes the date and time in one transfer and clears the voltage-low flag.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidDateTime`] if [`DateTime::is_valid`] is `false`, and
    /// [`Error::I2c`] if the transfer fails.
    pub fn write_datetime(&mut self, datetime: &DateTime) -> Result<(), Error<I2C::Error>> {
        if !datetime.is_valid() {
            return Err(Error::InvalidDateTime);
        }

        let mut frame = [*VlSeconds::REGISTER_ADDRESS; 8];
        frame[1..].copy_from_slice(&datetime.to_registers());

        Ok(self.i2c.write(self.address, &frame)?)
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
}
