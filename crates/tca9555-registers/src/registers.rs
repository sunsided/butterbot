//! Device registers.
//!
//! Register addresses are the command bytes `0x00` to `0x07`.

use bitfield_struct::bitfield;

/// Register addresses, as sent in the command byte.
#[expect(
    non_camel_case_types,
    reason = "register names follow the datasheet spelling"
)]
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
#[repr(u8)]
pub enum RegisterAddress {
    /// See [`InputPort0`]. Read-only.
    INPUT_PORT_0 = 0x00,
    /// See [`InputPort1`]. Read-only.
    INPUT_PORT_1 = 0x01,
    /// See [`OutputPort0`]. Read-write.
    OUTPUT_PORT_0 = 0x02,
    /// See [`OutputPort1`]. Read-write.
    OUTPUT_PORT_1 = 0x03,
    /// See [`PolarityInversion0`]. Read-write.
    POLARITY_INVERSION_0 = 0x04,
    /// See [`PolarityInversion1`]. Read-write.
    POLARITY_INVERSION_1 = 0x05,
    /// See [`Configuration0`]. Read-write.
    CONFIGURATION_0 = 0x06,
    /// See [`Configuration1`]. Read-write.
    CONFIGURATION_1 = 0x07,
}

impl RegisterAddress {
    /// Returns the address of a register.
    #[must_use]
    pub const fn addr(&self) -> u8 {
        *self as u8
    }
}

impl From<RegisterAddress> for u8 {
    fn from(value: RegisterAddress) -> Self {
        value.addr()
    }
}

/// [`INPUT_PORT_0`](RegisterAddress::INPUT_PORT_0) (00h)
///
/// The incoming logic levels of pins `P00` to `P07`, whether a pin is an input or an
/// output, inverted for input pins selected in [`PolarityInversion0`]. Writes have no
/// effect. Reading this register clears the interrupt caused by port 0.
#[bitfield(u8, order = Lsb)]
#[derive(PartialEq, Eq)]
pub struct InputPort0 {
    /// The level of `P00`.
    #[bits(1, access = RO, default = false)]
    pub p0: bool,
    /// The level of `P01`.
    #[bits(1, access = RO, default = false)]
    pub p1: bool,
    /// The level of `P02`.
    #[bits(1, access = RO, default = false)]
    pub p2: bool,
    /// The level of `P03`.
    #[bits(1, access = RO, default = false)]
    pub p3: bool,
    /// The level of `P04`.
    #[bits(1, access = RO, default = false)]
    pub p4: bool,
    /// The level of `P05`.
    #[bits(1, access = RO, default = false)]
    pub p5: bool,
    /// The level of `P06`.
    #[bits(1, access = RO, default = false)]
    pub p6: bool,
    /// The level of `P07`.
    #[bits(1, access = RO, default = false)]
    pub p7: bool,
}

readable_register!(InputPort0, RegisterAddress::INPUT_PORT_0);

/// [`INPUT_PORT_1`](RegisterAddress::INPUT_PORT_1) (01h)
///
/// The incoming logic levels of pins `P10` to `P17`. See [`InputPort0`].
#[bitfield(u8, order = Lsb)]
#[derive(PartialEq, Eq)]
pub struct InputPort1 {
    /// The level of `P10`.
    #[bits(1, access = RO, default = false)]
    pub p0: bool,
    /// The level of `P11`.
    #[bits(1, access = RO, default = false)]
    pub p1: bool,
    /// The level of `P12`.
    #[bits(1, access = RO, default = false)]
    pub p2: bool,
    /// The level of `P13`.
    #[bits(1, access = RO, default = false)]
    pub p3: bool,
    /// The level of `P14`.
    #[bits(1, access = RO, default = false)]
    pub p4: bool,
    /// The level of `P15`.
    #[bits(1, access = RO, default = false)]
    pub p5: bool,
    /// The level of `P16`.
    #[bits(1, access = RO, default = false)]
    pub p6: bool,
    /// The level of `P17`.
    #[bits(1, access = RO, default = false)]
    pub p7: bool,
}

readable_register!(InputPort1, RegisterAddress::INPUT_PORT_1);

/// [`OUTPUT_PORT_0`](RegisterAddress::OUTPUT_PORT_0) (02h)
///
/// The outgoing levels of pins `P00` to `P07` that are configured as outputs. Reads
/// return the output latch, not the pin level. Power-up default: `0xFF`.
#[bitfield(u8, order = Lsb)]
#[derive(PartialEq, Eq)]
pub struct OutputPort0 {
    /// The output level of `P00`.
    #[bits(1, access = RW, default = true)]
    pub p0: bool,
    /// The output level of `P01`.
    #[bits(1, access = RW, default = true)]
    pub p1: bool,
    /// The output level of `P02`.
    #[bits(1, access = RW, default = true)]
    pub p2: bool,
    /// The output level of `P03`.
    #[bits(1, access = RW, default = true)]
    pub p3: bool,
    /// The output level of `P04`.
    #[bits(1, access = RW, default = true)]
    pub p4: bool,
    /// The output level of `P05`.
    #[bits(1, access = RW, default = true)]
    pub p5: bool,
    /// The output level of `P06`.
    #[bits(1, access = RW, default = true)]
    pub p6: bool,
    /// The output level of `P07`.
    #[bits(1, access = RW, default = true)]
    pub p7: bool,
}

writable_register!(OutputPort0, RegisterAddress::OUTPUT_PORT_0);

/// [`OUTPUT_PORT_1`](RegisterAddress::OUTPUT_PORT_1) (03h)
///
/// The outgoing levels of pins `P10` to `P17`. See [`OutputPort0`].
#[bitfield(u8, order = Lsb)]
#[derive(PartialEq, Eq)]
pub struct OutputPort1 {
    /// The output level of `P10`.
    #[bits(1, access = RW, default = true)]
    pub p0: bool,
    /// The output level of `P11`.
    #[bits(1, access = RW, default = true)]
    pub p1: bool,
    /// The output level of `P12`.
    #[bits(1, access = RW, default = true)]
    pub p2: bool,
    /// The output level of `P13`.
    #[bits(1, access = RW, default = true)]
    pub p3: bool,
    /// The output level of `P14`.
    #[bits(1, access = RW, default = true)]
    pub p4: bool,
    /// The output level of `P15`.
    #[bits(1, access = RW, default = true)]
    pub p5: bool,
    /// The output level of `P16`.
    #[bits(1, access = RW, default = true)]
    pub p6: bool,
    /// The output level of `P17`.
    #[bits(1, access = RW, default = true)]
    pub p7: bool,
}

writable_register!(OutputPort1, RegisterAddress::OUTPUT_PORT_1);

/// [`POLARITY_INVERSION_0`](RegisterAddress::POLARITY_INVERSION_0) (04h)
///
/// A set bit inverts the pin's bit in [`InputPort0`], for pins configured as inputs.
/// Power-up default: `0x00`.
#[bitfield(u8, order = Lsb)]
#[derive(PartialEq, Eq)]
pub struct PolarityInversion0 {
    /// Inverts `P00`.
    #[bits(1, access = RW, default = false)]
    pub p0: bool,
    /// Inverts `P01`.
    #[bits(1, access = RW, default = false)]
    pub p1: bool,
    /// Inverts `P02`.
    #[bits(1, access = RW, default = false)]
    pub p2: bool,
    /// Inverts `P03`.
    #[bits(1, access = RW, default = false)]
    pub p3: bool,
    /// Inverts `P04`.
    #[bits(1, access = RW, default = false)]
    pub p4: bool,
    /// Inverts `P05`.
    #[bits(1, access = RW, default = false)]
    pub p5: bool,
    /// Inverts `P06`.
    #[bits(1, access = RW, default = false)]
    pub p6: bool,
    /// Inverts `P07`.
    #[bits(1, access = RW, default = false)]
    pub p7: bool,
}

writable_register!(PolarityInversion0, RegisterAddress::POLARITY_INVERSION_0);

/// [`POLARITY_INVERSION_1`](RegisterAddress::POLARITY_INVERSION_1) (05h)
///
/// Polarity inversion of pins `P10` to `P17`. See [`PolarityInversion0`].
#[bitfield(u8, order = Lsb)]
#[derive(PartialEq, Eq)]
pub struct PolarityInversion1 {
    /// Inverts `P10`.
    #[bits(1, access = RW, default = false)]
    pub p0: bool,
    /// Inverts `P11`.
    #[bits(1, access = RW, default = false)]
    pub p1: bool,
    /// Inverts `P12`.
    #[bits(1, access = RW, default = false)]
    pub p2: bool,
    /// Inverts `P13`.
    #[bits(1, access = RW, default = false)]
    pub p3: bool,
    /// Inverts `P14`.
    #[bits(1, access = RW, default = false)]
    pub p4: bool,
    /// Inverts `P15`.
    #[bits(1, access = RW, default = false)]
    pub p5: bool,
    /// Inverts `P16`.
    #[bits(1, access = RW, default = false)]
    pub p6: bool,
    /// Inverts `P17`.
    #[bits(1, access = RW, default = false)]
    pub p7: bool,
}

writable_register!(PolarityInversion1, RegisterAddress::POLARITY_INVERSION_1);

/// [`CONFIGURATION_0`](RegisterAddress::CONFIGURATION_0) (06h)
///
/// The direction of pins `P00` to `P07`: a set bit makes the pin a high-impedance
/// input, a cleared bit makes it an output. Power-up default: `0xFF` (all inputs).
#[bitfield(u8, order = Lsb)]
#[derive(PartialEq, Eq)]
pub struct Configuration0 {
    /// Makes an input of `P00`.
    #[bits(1, access = RW, default = true)]
    pub p0: bool,
    /// Makes an input of `P01`.
    #[bits(1, access = RW, default = true)]
    pub p1: bool,
    /// Makes an input of `P02`.
    #[bits(1, access = RW, default = true)]
    pub p2: bool,
    /// Makes an input of `P03`.
    #[bits(1, access = RW, default = true)]
    pub p3: bool,
    /// Makes an input of `P04`.
    #[bits(1, access = RW, default = true)]
    pub p4: bool,
    /// Makes an input of `P05`.
    #[bits(1, access = RW, default = true)]
    pub p5: bool,
    /// Makes an input of `P06`.
    #[bits(1, access = RW, default = true)]
    pub p6: bool,
    /// Makes an input of `P07`.
    #[bits(1, access = RW, default = true)]
    pub p7: bool,
}

writable_register!(Configuration0, RegisterAddress::CONFIGURATION_0);

/// [`CONFIGURATION_1`](RegisterAddress::CONFIGURATION_1) (07h)
///
/// The direction of pins `P10` to `P17`. See [`Configuration0`].
#[bitfield(u8, order = Lsb)]
#[derive(PartialEq, Eq)]
pub struct Configuration1 {
    /// Makes an input of `P10`.
    #[bits(1, access = RW, default = true)]
    pub p0: bool,
    /// Makes an input of `P11`.
    #[bits(1, access = RW, default = true)]
    pub p1: bool,
    /// Makes an input of `P12`.
    #[bits(1, access = RW, default = true)]
    pub p2: bool,
    /// Makes an input of `P13`.
    #[bits(1, access = RW, default = true)]
    pub p3: bool,
    /// Makes an input of `P14`.
    #[bits(1, access = RW, default = true)]
    pub p4: bool,
    /// Makes an input of `P15`.
    #[bits(1, access = RW, default = true)]
    pub p5: bool,
    /// Makes an input of `P16`.
    #[bits(1, access = RW, default = true)]
    pub p6: bool,
    /// Makes an input of `P17`.
    #[bits(1, access = RW, default = true)]
    pub p7: bool,
}

writable_register!(Configuration1, RegisterAddress::CONFIGURATION_1);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prelude::*;

    /// The typed defaults match the power-up values of the chip.
    #[test]
    fn power_up_defaults() {
        assert_eq!(u8::from(OutputPort0::new()), 0xFF);
        assert_eq!(u8::from(OutputPort1::new()), 0xFF);
        assert_eq!(u8::from(PolarityInversion1::new()), 0x00);
        assert_eq!(u8::from(Configuration0::new()), 0xFF);
    }

    /// Pin `Px0` sits in bit 0 and `Px7` in bit 7.
    #[test]
    fn pin_0_is_bit_0() {
        assert_eq!(u8::from(PolarityInversion0::new().with_p0(true)), 0x01);
        assert_eq!(u8::from(Configuration1::new().with_p7(false)), 0x7F);
        assert!(InputPort1::from(0x80).p7());
        assert!(!InputPort1::from(0x80).p6());
    }

    /// Every register type carries its command byte.
    #[test]
    fn register_addresses() {
        assert_eq!(*InputPort0::REGISTER_ADDRESS, 0x00);
        assert_eq!(*InputPort1::REGISTER_ADDRESS, 0x01);
        assert_eq!(*OutputPort0::REGISTER_ADDRESS, 0x02);
        assert_eq!(*OutputPort1::REGISTER_ADDRESS, 0x03);
        assert_eq!(*PolarityInversion0::REGISTER_ADDRESS, 0x04);
        assert_eq!(*PolarityInversion1::REGISTER_ADDRESS, 0x05);
        assert_eq!(*Configuration0::REGISTER_ADDRESS, 0x06);
        assert_eq!(*Configuration1::REGISTER_ADDRESS, 0x07);
        assert_eq!(*InputPort0::DEFAULT_DEVICE_ADDRESS, 0x20);
    }
}
