//! Device registers.

use bitfield_struct::bitfield;

/// Register addresses.
#[expect(
    non_camel_case_types,
    reason = "register names follow the datasheet spelling"
)]
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
#[repr(u8)]
pub enum RegisterAddress {
    /// See [`WhoAmI`]. Read-only.
    WHO_AM_I = 0x0F,
    /// See [`CtrlReg1`].
    CTRL_REG1 = 0x20,
    /// See [`CtrlReg4`].
    CTRL_REG4 = 0x23,
    /// See [`CtrlReg5`].
    CTRL_REG5 = 0x24,
    /// See [`StatusReg`]. Read-only.
    STATUS_REG = 0x27,
    /// X-axis acceleration, low byte. The six output registers form three little-endian,
    /// left-justified two's complement values.
    OUT_X_L = 0x28,
    /// X-axis acceleration, high byte.
    OUT_X_H = 0x29,
    /// Y-axis acceleration, low byte.
    OUT_Y_L = 0x2A,
    /// Y-axis acceleration, high byte.
    OUT_Y_H = 0x2B,
    /// Z-axis acceleration, low byte.
    OUT_Z_L = 0x2C,
    /// Z-axis acceleration, high byte.
    OUT_Z_H = 0x2D,
    /// See [`FifoCtrlReg`].
    FIFO_CTRL_REG = 0x2E,
    /// See [`FifoSrcReg`]. Read-only.
    FIFO_SRC_REG = 0x2F,
    /// See [`Int1Src`]. Read-only.
    INT1_SRC = 0x31,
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

/// Output data rate, the `ODR` field of [`CtrlReg1`].
///
/// The encodings are those of the LIS3DH.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
#[repr(u8)]
pub enum OutputDataRate {
    /// The chip is powered down. Also returned for the reserved encodings `10` to `15`.
    PowerDown = 0,
    /// 1 Hz.
    Hz1 = 1,
    /// 10 Hz.
    Hz10 = 2,
    /// 25 Hz.
    Hz25 = 3,
    /// 50 Hz.
    Hz50 = 4,
    /// 100 Hz.
    Hz100 = 5,
    /// 200 Hz.
    Hz200 = 6,
    /// 400 Hz.
    Hz400 = 7,
    /// 1.62 kHz, low-power mode only.
    Hz1620LowPower = 8,
    /// 5.376 kHz in low-power mode, 1.344 kHz otherwise.
    Hz5376LowPowerOrHz1344 = 9,
}

impl OutputDataRate {
    /// Encodes the rate for the register field.
    #[must_use]
    pub const fn into_bits(self) -> u8 {
        self as u8
    }

    /// Decodes the register field. Reserved encodings decode as [`Self::PowerDown`].
    #[must_use]
    pub const fn from_bits(bits: u8) -> Self {
        match bits {
            1 => Self::Hz1,
            2 => Self::Hz10,
            3 => Self::Hz25,
            4 => Self::Hz50,
            5 => Self::Hz100,
            6 => Self::Hz200,
            7 => Self::Hz400,
            8 => Self::Hz1620LowPower,
            9 => Self::Hz5376LowPowerOrHz1344,
            _ => Self::PowerDown,
        }
    }
}

/// Measurement range, the `FS` field of [`CtrlReg4`].
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
#[repr(u8)]
pub enum FullScale {
    /// ±2 g.
    G2 = 0,
    /// ±4 g.
    G4 = 1,
    /// ±8 g.
    G8 = 2,
    /// ±16 g.
    G16 = 3,
}

impl FullScale {
    /// Encodes the range for the register field.
    #[must_use]
    pub const fn into_bits(self) -> u8 {
        self as u8
    }

    /// Decodes the two-bit register field. Higher bits are ignored.
    #[must_use]
    pub const fn from_bits(bits: u8) -> Self {
        match bits & 0b11 {
            0 => Self::G2,
            1 => Self::G4,
            2 => Self::G8,
            _ => Self::G16,
        }
    }
}

/// FIFO operating mode, the `FM` field of [`FifoCtrlReg`].
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
#[repr(u8)]
pub enum FifoMode {
    /// The FIFO is bypassed and empty. Entering this mode resets the FIFO.
    Bypass = 0,
    /// The FIFO collects samples until it is full, then stops.
    Fifo = 1,
    /// The FIFO keeps the newest samples and overwrites the oldest.
    Stream = 2,
    /// Stream mode until the trigger interrupt fires, FIFO mode afterwards.
    StreamToFifo = 3,
}

impl FifoMode {
    /// Encodes the mode for the register field.
    #[must_use]
    pub const fn into_bits(self) -> u8 {
        self as u8
    }

    /// Decodes the two-bit register field. Higher bits are ignored.
    #[must_use]
    pub const fn from_bits(bits: u8) -> Self {
        match bits & 0b11 {
            0 => Self::Bypass,
            1 => Self::Fifo,
            2 => Self::Stream,
            _ => Self::StreamToFifo,
        }
    }
}

/// [`WHO_AM_I`](RegisterAddress::WHO_AM_I) (0Fh)
///
/// The device identification, [`DEVICE_ID`](crate::DEVICE_ID) on an SC7A20.
#[bitfield(u8, order = Lsb)]
#[derive(PartialEq, Eq)]
pub struct WhoAmI {
    /// The device identification.
    #[bits(8, access = RO)]
    pub id: u8,
}

readable_register!(WhoAmI, RegisterAddress::WHO_AM_I);

/// [`CTRL_REG1`](RegisterAddress::CTRL_REG1) (20h)
///
/// Data rate, low-power mode and axis enables. Power-up default: `0x07`.
#[bitfield(u8, order = Lsb)]
#[derive(PartialEq, Eq)]
pub struct CtrlReg1 {
    /// `Xen`: the X axis is enabled.
    #[bits(1, default = true)]
    pub xen: bool,
    /// `Yen`: the Y axis is enabled.
    #[bits(1, default = true)]
    pub yen: bool,
    /// `Zen`: the Z axis is enabled.
    #[bits(1, default = true)]
    pub zen: bool,
    /// `LPen`: low-power mode (8-bit data). Must be cleared for normal and high-resolution
    /// mode.
    #[bits(1)]
    pub lpen: bool,
    /// `ODR`: the output data rate.
    #[bits(4, default = OutputDataRate::PowerDown)]
    pub odr: OutputDataRate,
}

writable_register!(CtrlReg1, RegisterAddress::CTRL_REG1);

/// [`CTRL_REG4`](RegisterAddress::CTRL_REG4) (23h)
///
/// Data format: block update, endianness, range and resolution.
#[bitfield(u8, order = Lsb)]
#[derive(PartialEq, Eq)]
pub struct CtrlReg4 {
    /// `SIM`: 3-wire SPI mode.
    #[bits(1)]
    pub sim: bool,
    /// `ST`: self-test selection, `0` for normal operation.
    #[bits(2)]
    pub st: u8,
    /// `HR`: high-resolution mode (12-bit data). With [`CtrlReg1::lpen`] also cleared, the
    /// chip runs in normal mode (10-bit data).
    #[bits(1)]
    pub hr: bool,
    /// `FS`: the measurement range.
    #[bits(2, default = FullScale::G2)]
    pub fs: FullScale,
    /// `BLE`: big-endian output data.
    #[bits(1)]
    pub ble: bool,
    /// `BDU`: output registers are not updated until both bytes of a value were read.
    #[bits(1)]
    pub bdu: bool,
}

writable_register!(CtrlReg4, RegisterAddress::CTRL_REG4);

/// [`CTRL_REG5`](RegisterAddress::CTRL_REG5) (24h)
///
/// Reboot, FIFO enable and interrupt latching.
#[bitfield(u8, order = Lsb)]
#[derive(PartialEq, Eq)]
pub struct CtrlReg5 {
    /// `D4D_INT2`: 4D detection on interrupt 2.
    #[bits(1)]
    pub d4d_int2: bool,
    /// `LIR_INT2`: interrupt 2 is latched until its source register is read.
    #[bits(1)]
    pub lir_int2: bool,
    /// `D4D_INT1`: 4D detection on interrupt 1.
    #[bits(1)]
    pub d4d_int1: bool,
    /// `LIR_INT1`: interrupt 1 is latched until [`Int1Src`] is read.
    #[bits(1)]
    pub lir_int1: bool,
    #[bits(2)]
    __: u8,
    /// `FIFO_EN`: the FIFO is enabled.
    #[bits(1)]
    pub fifo_en: bool,
    /// `BOOT`: reboots the memory content.
    #[bits(1)]
    pub boot: bool,
}

writable_register!(CtrlReg5, RegisterAddress::CTRL_REG5);

/// [`STATUS_REG`](RegisterAddress::STATUS_REG) (27h)
///
/// Data-available and overrun flags.
#[bitfield(u8, order = Lsb)]
#[derive(PartialEq, Eq)]
pub struct StatusReg {
    /// `XDA`: new X-axis data is available.
    #[bits(1, access = RO)]
    pub xda: bool,
    /// `YDA`: new Y-axis data is available.
    #[bits(1, access = RO)]
    pub yda: bool,
    /// `ZDA`: new Z-axis data is available.
    #[bits(1, access = RO)]
    pub zda: bool,
    /// `ZYXDA`: new data is available on all axes.
    #[bits(1, access = RO)]
    pub zyxda: bool,
    /// `XOR`: X-axis data was overwritten before it was read.
    #[bits(1, access = RO)]
    pub xor: bool,
    /// `YOR`: Y-axis data was overwritten before it was read.
    #[bits(1, access = RO)]
    pub yor: bool,
    /// `ZOR`: Z-axis data was overwritten before it was read.
    #[bits(1, access = RO)]
    pub zor: bool,
    /// `ZYXOR`: data of all axes was overwritten before it was read.
    #[bits(1, access = RO)]
    pub zyxor: bool,
}

readable_register!(StatusReg, RegisterAddress::STATUS_REG);

/// [`FIFO_CTRL_REG`](RegisterAddress::FIFO_CTRL_REG) (2Eh)
///
/// FIFO mode, trigger and watermark.
#[bitfield(u8, order = Lsb)]
#[derive(PartialEq, Eq)]
pub struct FifoCtrlReg {
    /// `FTH`: the watermark level, `0` to `31`.
    #[bits(5)]
    pub fth: u8,
    /// `TR`: the trigger for stream-to-FIFO mode is interrupt 2 instead of interrupt 1.
    #[bits(1)]
    pub tr: bool,
    /// `FM`: the FIFO mode.
    #[bits(2, default = FifoMode::Bypass)]
    pub fm: FifoMode,
}

writable_register!(FifoCtrlReg, RegisterAddress::FIFO_CTRL_REG);

/// [`FIFO_SRC_REG`](RegisterAddress::FIFO_SRC_REG) (2Fh)
///
/// FIFO fill state.
#[bitfield(u8, order = Lsb)]
#[derive(PartialEq, Eq)]
pub struct FifoSrcReg {
    /// `FSS`: the number of unread samples in the FIFO.
    #[bits(5, access = RO)]
    pub fss: u8,
    /// `EMPTY`: the FIFO holds no samples.
    #[bits(1, access = RO)]
    pub empty: bool,
    /// `OVRN_FIFO`: the FIFO is full and a sample was overwritten or dropped.
    #[bits(1, access = RO)]
    pub ovrn_fifo: bool,
    /// `WTM`: the fill level exceeds the watermark.
    #[bits(1, access = RO)]
    pub wtm: bool,
}

readable_register!(FifoSrcReg, RegisterAddress::FIFO_SRC_REG);

/// [`INT1_SRC`](RegisterAddress::INT1_SRC) (31h)
///
/// The events that caused interrupt 1. Reading clears a latched interrupt.
#[bitfield(u8, order = Lsb)]
#[derive(PartialEq, Eq)]
pub struct Int1Src {
    /// `XL`: X-axis low event.
    #[bits(1, access = RO)]
    pub xl: bool,
    /// `XH`: X-axis high event.
    #[bits(1, access = RO)]
    pub xh: bool,
    /// `YL`: Y-axis low event.
    #[bits(1, access = RO)]
    pub yl: bool,
    /// `YH`: Y-axis high event.
    #[bits(1, access = RO)]
    pub yh: bool,
    /// `ZL`: Z-axis low event.
    #[bits(1, access = RO)]
    pub zl: bool,
    /// `ZH`: Z-axis high event.
    #[bits(1, access = RO)]
    pub zh: bool,
    /// `IA`: at least one interrupt event occurred.
    #[bits(1, access = RO)]
    pub ia: bool,
    #[bits(1)]
    __: bool,
}

readable_register!(Int1Src, RegisterAddress::INT1_SRC);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prelude::*;

    /// The control register values match what the reference firmware writes at start-up.
    #[test]
    fn reference_configuration() {
        let ctrl1 = CtrlReg1::new().with_odr(OutputDataRate::Hz100);
        assert_eq!(u8::from(ctrl1), 0x57);

        let ctrl4 = CtrlReg4::new().with_bdu(true).with_fs(FullScale::G2);
        assert_eq!(u8::from(ctrl4), 0x80);

        assert_eq!(u8::from(CtrlReg5::new().with_fifo_en(true)), 0x40);
    }

    /// The FIFO fields sit in the top and bottom bits of their registers.
    #[test]
    fn fifo_fields() {
        let ctrl = FifoCtrlReg::new().with_fm(FifoMode::StreamToFifo);
        assert_eq!(u8::from(ctrl), 0xC0);
        assert_eq!(FifoCtrlReg::from(0x40).fm(), FifoMode::Fifo);

        let src = FifoSrcReg::from(0b1010_0011);
        assert_eq!(src.fss(), 3);
        assert!(src.empty() && src.wtm() && !src.ovrn_fifo());
    }

    /// Reserved data-rate encodings decode as power-down.
    #[test]
    fn reserved_data_rate() {
        assert_eq!(CtrlReg1::from(0xF7).odr(), OutputDataRate::PowerDown);
    }

    /// Every register type carries its address.
    #[test]
    fn register_addresses() {
        assert_eq!(*WhoAmI::REGISTER_ADDRESS, 0x0F);
        assert_eq!(*CtrlReg1::REGISTER_ADDRESS, 0x20);
        assert_eq!(*CtrlReg4::REGISTER_ADDRESS, 0x23);
        assert_eq!(*CtrlReg5::REGISTER_ADDRESS, 0x24);
        assert_eq!(*FifoCtrlReg::REGISTER_ADDRESS, 0x2E);
        assert_eq!(*FifoSrcReg::REGISTER_ADDRESS, 0x2F);
        assert_eq!(*Int1Src::REGISTER_ADDRESS, 0x31);
        assert_eq!(*WhoAmI::DEFAULT_DEVICE_ADDRESS, 0x18);
    }
}
