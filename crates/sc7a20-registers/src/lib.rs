//! # Silan SC7A20 Accelerometer Registers
//!
//! A typed map of the I²C registers of the SC7A20 3-axis accelerometer.
//!
//! The SC7A20 is a functional replacement for the ST LIS3DH. This map covers the registers
//! needed for polling and FIFO operation: identification, control registers 1, 4 and 5,
//! status, the output registers, the FIFO registers and the interrupt 1 source.
//!
//! ## Source of the map
//!
//! Addresses, bit positions and field encodings are taken from ST's LIS3DH register
//! definitions, not from an SC7A20 datasheet. The `ButterBot` firmware by `CircuitMess` runs an
//! SC7A20 through those definitions, which confirms the following on real hardware: the
//! identification value, block data update, normal mode, ±2 g, 100 Hz, the bypass, FIFO and
//! stream-to-FIFO modes, the FIFO fill level, reading the interrupt 1 source and the
//! auto-increment bit. Everything else in this map is assumed to match the LIS3DH: the
//! alternate bus address, the power-up defaults, the other data rates and ranges,
//! high-resolution and low-power mode, stream mode and the status register.
//!
//! The SC7A20H is a different chip despite the similar name.

#![no_std]
// Enables the `doc_cfg` feature when the `docsrs` configuration attribute is defined.
#![cfg_attr(docsrs, feature(doc_cfg))]

/// Exports commonly used traits.
pub mod prelude {
    pub use crate::{ReadableRegister, Register, WritableRegister};
    // Brings `REGISTER_ADDRESS` into scope without shadowing this crate's `Register`.
    pub use hardware_registers::Register as _;
    pub use hardware_registers::i2c::*;
    pub use hardware_registers::register_address::RegisterAddress8;
    pub use hardware_registers::sizes::R1;
    pub use hardware_registers::{FromBits, HardwareRegister, ToBits, WritableHardwareRegister};
}

/// Implements the address and size information shared by all registers.
macro_rules! register {
    ($type:ident, $addr:expr) => {
        impl $crate::Register for $type {}
        impl $crate::prelude::HardwareRegister<$crate::prelude::R1> for $type {}

        impl ::hardware_registers::Register<$crate::prelude::RegisterAddress8, $crate::prelude::R1>
            for $type
        {
            type Backing = u8;

            const REGISTER_ADDRESS: $crate::prelude::RegisterAddress8 =
                $crate::prelude::RegisterAddress8::new(($addr).addr());
        }

        impl
            $crate::prelude::I2CRegister<
                $crate::prelude::DeviceAddress7,
                $crate::prelude::RegisterAddress8,
                $crate::prelude::R1,
            > for $type
        {
            const DEFAULT_DEVICE_ADDRESS: $crate::prelude::DeviceAddress7 =
                $crate::prelude::DeviceAddress7::new($crate::DEFAULT_DEVICE_ADDRESS);
        }
    };
}

/// Implements decoding, which makes a register readable.
macro_rules! read_access {
    ($type:ident) => {
        impl $crate::prelude::FromBits<u8> for $type {
            #[inline]
            fn from_bits(value: u8) -> Self {
                value.into()
            }

            #[inline]
            fn from_bits_ref(value: &u8) -> Self {
                (*value).into()
            }
        }

        impl $crate::ReadableRegister for $type {}
    };
}

/// Implements encoding, which makes a register writable.
macro_rules! write_access {
    ($type:ident) => {
        impl $crate::prelude::ToBits for $type {
            type Target = u8;

            #[inline]
            fn to_bits(&self) -> Self::Target {
                (*self).into()
            }
        }

        impl $crate::prelude::WritableHardwareRegister<$crate::prelude::R1> for $type {}
        impl $crate::WritableRegister for $type {}
    };
}

/// Declares the register at `$addr` as read-only.
macro_rules! readable_register {
    ($type:ident, $addr:expr) => {
        register!($type, $addr);
        read_access!($type);
    };
}

/// Declares the register at `$addr` as readable and writable.
macro_rules! writable_register {
    ($type:ident, $addr:expr) => {
        register!($type, $addr);
        read_access!($type);
        write_access!($type);
    };
}

mod registers;

pub use registers::*;

/// A device register.
pub trait Register: prelude::I2CRegister8<prelude::DeviceAddress7> {}

/// A readable device register.
pub trait ReadableRegister:
    Register + prelude::ReadableI2CRegister8<prelude::DeviceAddress7> + prelude::FromBits<u8>
{
}

/// A writable device register.
pub trait WritableRegister:
    Register + prelude::WritableI2CRegister8<prelude::DeviceAddress7>
{
}

/// The I²C bus address with `SDO` tied low.
pub const DEFAULT_DEVICE_ADDRESS: u8 = 0x18;

/// The I²C bus address with `SDO` tied high.
pub const ALTERNATE_DEVICE_ADDRESS: u8 = 0x19;

/// The value of [`WhoAmI`] on an SC7A20.
pub const DEVICE_ID: u8 = 0x11;

/// Bit 7 of the sub-address byte: set it to auto-increment the register address in
/// transfers of more than one byte.
pub const AUTO_INCREMENT: u8 = 0x80;
