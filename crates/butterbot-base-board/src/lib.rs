//! Driver for the base board of the `CircuitMess` `ButterBot`.
//!
//! The base board carries the two drive motors, the proximity sensors and the charger. Its
//! own microcontroller answers as an I²C device at [`ADDRESS`]. This crate speaks that
//! protocol, as the C++ firmware of the robot does in `BaseBoard.cpp`.
//!
//! The motors follow a dead-man switch: while a motor runs, the command has to be repeated
//! every [`MOTOR_KEEP_ALIVE_MS`], or the base board stops both motors after
//! [`MOTOR_TIMEOUT_MS`]. Repeating the command is up to the caller.
//!
//! Things that happen on the base board arrive as [`Event`]s. The board raises its interrupt
//! line while events wait; [`BaseBoard::read_events`] collects them.
//!
//! Ported from the firmware of `CircuitMess` (MIT, Copyright (c) 2026 `CircuitMess` d.o.o.); the
//! notice is in `LICENSE-CircuitMess.md` at the root of the repository.

#![no_std]
#![forbid(unsafe_code)]

mod event;

pub use event::{ChargingState, Event, ProximitySensor, ProximityState};

use embedded_hal::delay::DelayNs;
use embedded_hal::i2c::I2c;

/// I²C address of the base board.
pub const ADDRESS: u8 = 0x69;

/// Value of the identification register.
pub const ID: u8 = 0x69;

/// Time the base board needs after a reset before it takes the next command, in ms.
pub const RESET_DELAY_MS: u32 = 200;

/// Interval at which a running motor command has to be repeated, in ms.
pub const MOTOR_KEEP_ALIVE_MS: u32 = 250;

/// Time without a motor command after which the base board stops the motors, in ms.
pub const MOTOR_TIMEOUT_MS: u32 = 500;

/// The most events [`BaseBoard::read_events`] fetches in one transfer.
pub const MAX_EVENTS: usize = 8;

/// The registers of the base board.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
#[repr(u8)]
pub enum Register {
    /// Reads [`ID`].
    Identify = 0x00,
    /// Writing the address alone resets the base board.
    Reset = 0x01,
    /// Speed of the left motor, signed.
    MotorLeft = 0x02,
    /// Speed of the right motor, signed. Follows [`Register::MotorLeft`] in one write.
    MotorRight = 0x03,
    /// `1` while the base board watches the proximity sensors by itself.
    ProximityScanning = 0x04,
    /// Writing the address alone requests one proximity reading, delivered as an event.
    ProximityStateRequest = 0x09,
    /// The state of the charger, see [`ChargingState`].
    ChargeState = 0x0A,
    /// The number of events that wait.
    EventCount = 0x0B,
    /// Written with a count, then read: that many events of three bytes each.
    EventsGet = 0x0C,
}

/// Errors of the base board driver.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Error<E> {
    /// The I²C transfer failed.
    I2c(E),
    /// The base board sent a value the protocol does not define.
    UnexpectedValue(u8),
}

impl<E> From<E> for Error<E> {
    fn from(error: E) -> Self {
        Self::I2c(error)
    }
}

/// The base board on an I²C bus.
#[derive(Debug)]
pub struct BaseBoard<I2C> {
    /// The bus the base board is on.
    i2c: I2C,
}

impl<I2C: I2c> BaseBoard<I2C> {
    /// Creates the driver. Nothing is sent yet.
    pub const fn new(i2c: I2C) -> Self {
        Self { i2c }
    }

    /// Returns the bus.
    pub fn release(self) -> I2C {
        self.i2c
    }

    /// Reads the identification register. A base board answers with [`ID`].
    ///
    /// # Errors
    ///
    /// Fails if the I²C transfer fails.
    pub fn identify(&mut self) -> Result<u8, Error<I2C::Error>> {
        self.read_register(Register::Identify)
    }

    /// Resets the base board and waits until it takes commands again.
    ///
    /// The reset stops the motors and the proximity scanning.
    ///
    /// # Errors
    ///
    /// Fails if the I²C transfer fails.
    pub fn reset(&mut self, delay: &mut impl DelayNs) -> Result<(), Error<I2C::Error>> {
        self.i2c.write(ADDRESS, &[Register::Reset as u8])?;
        delay.delay_ms(RESET_DELAY_MS);

        Ok(())
    }

    /// Sets the speed of both motors; positive values drive forwards.
    ///
    /// A command other than `(0, 0)` has to be repeated every [`MOTOR_KEEP_ALIVE_MS`].
    ///
    /// # Errors
    ///
    /// Fails if the I²C transfer fails.
    pub fn set_motors(&mut self, left: i8, right: i8) -> Result<(), Error<I2C::Error>> {
        let frame = [
            Register::MotorLeft as u8,
            wire_speed(left),
            wire_speed(right),
        ];
        self.i2c.write(ADDRESS, &frame)?;

        Ok(())
    }

    /// Switches the proximity scanning of the base board on or off.
    ///
    /// While it is on, the base board reports [`Event::ProximityChange`] by itself.
    ///
    /// # Errors
    ///
    /// Fails if the I²C transfer fails.
    pub fn set_proximity_scanning(&mut self, enabled: bool) -> Result<(), Error<I2C::Error>> {
        let frame = [Register::ProximityScanning as u8, u8::from(enabled)];
        self.i2c.write(ADDRESS, &frame)?;

        Ok(())
    }

    /// Requests one proximity reading. It arrives as [`Event::ProximityReading`].
    ///
    /// # Errors
    ///
    /// Fails if the I²C transfer fails.
    pub fn request_proximity_state(&mut self) -> Result<(), Error<I2C::Error>> {
        self.i2c
            .write(ADDRESS, &[Register::ProximityStateRequest as u8])?;

        Ok(())
    }

    /// Reads the state of the charger.
    ///
    /// # Errors
    ///
    /// Fails if the I²C transfer fails, or with [`Error::UnexpectedValue`] if the base board
    /// reports a state the protocol does not define.
    pub fn charging_state(&mut self) -> Result<ChargingState, Error<I2C::Error>> {
        let raw = self.read_register(Register::ChargeState)?;

        ChargingState::from_wire(raw).ok_or(Error::UnexpectedValue(raw))
    }

    /// Reads the number of events that wait on the base board.
    ///
    /// # Errors
    ///
    /// Fails if the I²C transfer fails.
    pub fn event_count(&mut self) -> Result<u8, Error<I2C::Error>> {
        self.read_register(Register::EventCount)
    }

    /// Fetches waiting events into `events` and returns how many were written.
    ///
    /// One call fetches at most [`MAX_EVENTS`] events, and no more than `events` holds. Call
    /// again until it returns `0` to drain the base board.
    ///
    /// # Errors
    ///
    /// Fails if an I²C transfer fails.
    pub fn read_events(&mut self, events: &mut [Event]) -> Result<usize, Error<I2C::Error>> {
        let room = u8::try_from(events.len().min(MAX_EVENTS)).unwrap_or(u8::MAX);
        let count = self.event_count()?.min(room);

        if count == 0 {
            return Ok(0);
        }

        let mut raw = [0; MAX_EVENTS * Event::WIRE_LEN];
        let raw = &mut raw[..usize::from(count) * Event::WIRE_LEN];
        let request = [Register::EventsGet as u8, count];
        self.i2c.write_read(ADDRESS, &request, raw)?;

        for (event, bytes) in events.iter_mut().zip(raw.chunks_exact(Event::WIRE_LEN)) {
            *event = Event::from_wire([bytes[0], bytes[1], bytes[2]]);
        }

        Ok(usize::from(count))
    }

    /// Reads one register of one byte.
    fn read_register(&mut self, register: Register) -> Result<u8, Error<I2C::Error>> {
        let mut value = [0];
        self.i2c
            .write_read(ADDRESS, &[register as u8], &mut value)?;

        Ok(value[0])
    }
}

/// Converts a motor speed to its byte on the wire.
///
/// The motors are mounted so that the base board drives backwards on positive values, hence
/// the negation. `-128` has no positive counterpart and becomes full speed.
const fn wire_speed(speed: i8) -> u8 {
    speed.saturating_neg().to_le_bytes()[0]
}
