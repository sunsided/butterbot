//! # BM8563 Real-Time Clock Registers
//!
//! A typed map of the I²C registers of the BM8563 real-time clock and calendar, following
//! the register table and reset values of the BM8563 datasheet. The chip is a clone of the
//! NXP PCF8563 and shares its register map.
//!
//! Time and alarm values are BCD coded: each register holds a `units` and a `tens` digit.
//! The register address auto-increments after every data byte and wraps from `0x0F` to
//! `0x00`. Bits that the map leaves out read back with undefined values.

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

/// The fixed I²C bus address of the chip.
pub const DEFAULT_DEVICE_ADDRESS: u8 = 0x51;
