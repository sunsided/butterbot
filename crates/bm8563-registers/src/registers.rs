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
    /// See [`ControlStatus1`].
    CONTROL_STATUS_1 = 0x00,
    /// See [`ControlStatus2`].
    CONTROL_STATUS_2 = 0x01,
    /// See [`VlSeconds`].
    VL_SECONDS = 0x02,
    /// See [`Minutes`].
    MINUTES = 0x03,
    /// See [`Hours`].
    HOURS = 0x04,
    /// See [`Days`].
    DAYS = 0x05,
    /// See [`Weekdays`].
    WEEKDAYS = 0x06,
    /// See [`CenturyMonths`].
    CENTURY_MONTHS = 0x07,
    /// See [`Years`].
    YEARS = 0x08,
    /// See [`MinuteAlarm`].
    MINUTE_ALARM = 0x09,
    /// See [`HourAlarm`].
    HOUR_ALARM = 0x0A,
    /// See [`DayAlarm`].
    DAY_ALARM = 0x0B,
    /// See [`WeekdayAlarm`].
    WEEKDAY_ALARM = 0x0C,
    /// See [`ClkoutControl`].
    CLKOUT_CONTROL = 0x0D,
    /// See [`TimerControl`].
    TIMER_CONTROL = 0x0E,
    /// See [`Timer`].
    TIMER = 0x0F,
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

/// [`CONTROL_STATUS_1`](RegisterAddress::CONTROL_STATUS_1) (00h)
///
/// Clock run control and test modes. Write `0x00` for normal operation.
#[bitfield(u8, order = Lsb)]
#[derive(PartialEq, Eq)]
pub struct ControlStatus1 {
    #[bits(3)]
    __: u8,
    /// `TESTC`: power-on reset override enabled. Set after power-up.
    #[bits(1, default = true)]
    pub testc: bool,
    #[bits(1)]
    __: bool,
    /// `STOP`: the clock is stopped and the divider chain is held in reset.
    #[bits(1)]
    pub stop: bool,
    #[bits(1)]
    __: bool,
    /// `TEST1`: external clock test mode.
    #[bits(1)]
    pub test1: bool,
}

writable_register!(ControlStatus1, RegisterAddress::CONTROL_STATUS_1);

/// [`CONTROL_STATUS_2`](RegisterAddress::CONTROL_STATUS_2) (01h)
///
/// Alarm and timer flags and their interrupt enables.
#[bitfield(u8, order = Lsb)]
#[derive(PartialEq, Eq)]
pub struct ControlStatus2 {
    /// `TIE`: the timer flag asserts the `INT` pin.
    #[bits(1)]
    pub tie: bool,
    /// `AIE`: the alarm flag asserts the `INT` pin.
    #[bits(1)]
    pub aie: bool,
    /// `TF`: the countdown timer expired. Write `false` to clear.
    #[bits(1)]
    pub tf: bool,
    /// `AF`: an alarm matched. Write `false` to clear.
    #[bits(1)]
    pub af: bool,
    /// `TI_TP`: `INT` pulses on timer expiry instead of following `TF`.
    #[bits(1)]
    pub ti_tp: bool,
    #[bits(3)]
    __: u8,
}

writable_register!(ControlStatus2, RegisterAddress::CONTROL_STATUS_2);

/// [`VL_SECONDS`](RegisterAddress::VL_SECONDS) (02h)
///
/// Seconds, `0` to `59`, and the voltage-low flag.
#[bitfield(u8, order = Lsb)]
#[derive(PartialEq, Eq)]
pub struct VlSeconds {
    /// The units digit, `0` to `9`.
    #[bits(4)]
    pub units: u8,
    /// The tens digit, `0` to `5`.
    #[bits(3)]
    pub tens: u8,
    /// `VL`: the supply dropped too low and the time is no longer guaranteed. Set after
    /// power-up; write `false` to clear.
    #[bits(1, default = true)]
    pub vl: bool,
}

writable_register!(VlSeconds, RegisterAddress::VL_SECONDS);

/// [`MINUTES`](RegisterAddress::MINUTES) (03h)
///
/// Minutes, `0` to `59`.
#[bitfield(u8, order = Lsb)]
#[derive(PartialEq, Eq)]
pub struct Minutes {
    /// The units digit, `0` to `9`.
    #[bits(4)]
    pub units: u8,
    /// The tens digit, `0` to `5`.
    #[bits(3)]
    pub tens: u8,
    #[bits(1)]
    __: bool,
}

writable_register!(Minutes, RegisterAddress::MINUTES);

/// [`HOURS`](RegisterAddress::HOURS) (04h)
///
/// Hours in 24-hour format, `0` to `23`.
#[bitfield(u8, order = Lsb)]
#[derive(PartialEq, Eq)]
pub struct Hours {
    /// The units digit, `0` to `9`.
    #[bits(4)]
    pub units: u8,
    /// The tens digit, `0` to `2`.
    #[bits(2)]
    pub tens: u8,
    #[bits(2)]
    __: u8,
}

writable_register!(Hours, RegisterAddress::HOURS);

/// [`DAYS`](RegisterAddress::DAYS) (05h)
///
/// Day of the month, `1` to `31`.
#[bitfield(u8, order = Lsb)]
#[derive(PartialEq, Eq)]
pub struct Days {
    /// The units digit, `0` to `9`.
    #[bits(4)]
    pub units: u8,
    /// The tens digit, `0` to `3`.
    #[bits(2)]
    pub tens: u8,
    #[bits(2)]
    __: u8,
}

writable_register!(Days, RegisterAddress::DAYS);

/// [`WEEKDAYS`](RegisterAddress::WEEKDAYS) (06h)
///
/// Day of the week, `0` to `6`. The chip only counts; which day `0` stands for is up to
/// the application.
#[bitfield(u8, order = Lsb)]
#[derive(PartialEq, Eq)]
pub struct Weekdays {
    /// The day of the week, `0` to `6`.
    #[bits(3)]
    pub weekday: u8,
    #[bits(5)]
    __: u8,
}

writable_register!(Weekdays, RegisterAddress::WEEKDAYS);

/// [`CENTURY_MONTHS`](RegisterAddress::CENTURY_MONTHS) (07h)
///
/// Month, `1` to `12`, and the century flag.
#[bitfield(u8, order = Lsb)]
#[derive(PartialEq, Eq)]
pub struct CenturyMonths {
    /// The units digit, `0` to `9`.
    #[bits(4)]
    pub units: u8,
    /// The tens digit, `0` or `1`.
    #[bits(1)]
    pub tens: u8,
    #[bits(2)]
    __: u8,
    /// `C`: the century flag. Its meaning is up to the application.
    #[bits(1)]
    pub century: bool,
}

writable_register!(CenturyMonths, RegisterAddress::CENTURY_MONTHS);

/// [`YEARS`](RegisterAddress::YEARS) (08h)
///
/// Year within the century, `0` to `99`.
#[bitfield(u8, order = Lsb)]
#[derive(PartialEq, Eq)]
pub struct Years {
    /// The units digit, `0` to `9`.
    #[bits(4)]
    pub units: u8,
    /// The tens digit, `0` to `9`.
    #[bits(4)]
    pub tens: u8,
}

writable_register!(Years, RegisterAddress::YEARS);

/// [`MINUTE_ALARM`](RegisterAddress::MINUTE_ALARM) (09h)
///
/// Minute to match for the alarm, `0` to `59`.
#[bitfield(u8, order = Lsb)]
#[derive(PartialEq, Eq)]
pub struct MinuteAlarm {
    /// The units digit, `0` to `9`.
    #[bits(4)]
    pub units: u8,
    /// The tens digit, `0` to `5`.
    #[bits(3)]
    pub tens: u8,
    /// `AE`: this alarm condition is disabled. Set after power-up.
    #[bits(1, default = true)]
    pub disabled: bool,
}

writable_register!(MinuteAlarm, RegisterAddress::MINUTE_ALARM);

/// [`HOUR_ALARM`](RegisterAddress::HOUR_ALARM) (0Ah)
///
/// Hour to match for the alarm, `0` to `23`.
#[bitfield(u8, order = Lsb)]
#[derive(PartialEq, Eq)]
pub struct HourAlarm {
    /// The units digit, `0` to `9`.
    #[bits(4)]
    pub units: u8,
    /// The tens digit, `0` to `2`.
    #[bits(2)]
    pub tens: u8,
    #[bits(1)]
    __: bool,
    /// `AE`: this alarm condition is disabled. Set after power-up.
    #[bits(1, default = true)]
    pub disabled: bool,
}

writable_register!(HourAlarm, RegisterAddress::HOUR_ALARM);

/// [`DAY_ALARM`](RegisterAddress::DAY_ALARM) (0Bh)
///
/// Day of the month to match for the alarm, `1` to `31`.
#[bitfield(u8, order = Lsb)]
#[derive(PartialEq, Eq)]
pub struct DayAlarm {
    /// The units digit, `0` to `9`.
    #[bits(4)]
    pub units: u8,
    /// The tens digit, `0` to `3`.
    #[bits(2)]
    pub tens: u8,
    #[bits(1)]
    __: bool,
    /// `AE`: this alarm condition is disabled. Set after power-up.
    #[bits(1, default = true)]
    pub disabled: bool,
}

writable_register!(DayAlarm, RegisterAddress::DAY_ALARM);

/// [`WEEKDAY_ALARM`](RegisterAddress::WEEKDAY_ALARM) (0Ch)
///
/// Day of the week to match for the alarm, `0` to `6`.
#[bitfield(u8, order = Lsb)]
#[derive(PartialEq, Eq)]
pub struct WeekdayAlarm {
    /// The day of the week, `0` to `6`.
    #[bits(3)]
    pub weekday: u8,
    #[bits(4)]
    __: u8,
    /// `AE`: this alarm condition is disabled. Set after power-up.
    #[bits(1, default = true)]
    pub disabled: bool,
}

writable_register!(WeekdayAlarm, RegisterAddress::WEEKDAY_ALARM);

/// [`CLKOUT_CONTROL`](RegisterAddress::CLKOUT_CONTROL) (0Dh)
///
/// The square wave on the `CLKOUT` pin.
#[bitfield(u8, order = Lsb)]
#[derive(PartialEq, Eq)]
pub struct ClkoutControl {
    /// `FD`: the output frequency. `0`: 32.768 kHz, `1`: 1.024 kHz, `2`: 32 Hz, `3`: 1 Hz.
    #[bits(2)]
    pub fd: u8,
    #[bits(5)]
    __: u8,
    /// `FE`: the `CLKOUT` output is enabled. Set after power-up.
    #[bits(1, default = true)]
    pub fe: bool,
}

writable_register!(ClkoutControl, RegisterAddress::CLKOUT_CONTROL);

/// [`TIMER_CONTROL`](RegisterAddress::TIMER_CONTROL) (0Eh)
///
/// The countdown timer.
#[bitfield(u8, order = Lsb)]
#[derive(PartialEq, Eq)]
pub struct TimerControl {
    /// `TD`: the timer source clock. `0`: 4.096 kHz, `1`: 64 Hz, `2`: 1 Hz, `3`: 1/60 Hz.
    #[bits(2, default = 3)]
    pub td: u8,
    #[bits(5)]
    __: u8,
    /// `TE`: the timer is enabled.
    #[bits(1)]
    pub te: bool,
}

writable_register!(TimerControl, RegisterAddress::TIMER_CONTROL);

/// [`TIMER`](RegisterAddress::TIMER) (0Fh)
///
/// The countdown value, in periods of the clock selected in [`TimerControl`].
#[bitfield(u8, order = Lsb)]
#[derive(PartialEq, Eq)]
pub struct Timer {
    /// The countdown value.
    #[bits(8)]
    pub value: u8,
}

writable_register!(Timer, RegisterAddress::TIMER);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prelude::*;

    /// BCD digits land in the nibbles the chip expects.
    #[test]
    fn bcd_digits() {
        assert_eq!(u8::from(Minutes::new().with_tens(3).with_units(4)), 0x34);
        assert_eq!(u8::from(Years::new().with_tens(2).with_units(6)), 0x26);

        let months = CenturyMonths::new()
            .with_tens(1)
            .with_units(1)
            .with_century(true);
        assert_eq!(u8::from(months), 0x91);
    }

    /// Undefined bits do not leak into the decoded digits.
    #[test]
    fn undefined_bits_are_ignored() {
        let hours = Hours::from(0xD2);
        assert_eq!((hours.tens(), hours.units()), (1, 2));
        assert_eq!(Weekdays::from(0xFE).weekday(), 6);
    }

    /// The flag bits sit where the time registers are masked.
    #[test]
    fn flag_bits() {
        assert!(VlSeconds::from(0x80).vl());
        assert!(CenturyMonths::from(0x80).century());
        assert_eq!(u8::from(ControlStatus1::new().with_testc(false)), 0x00);
    }

    /// Every register type carries its address.
    #[test]
    fn register_addresses() {
        assert_eq!(*ControlStatus1::REGISTER_ADDRESS, 0x00);
        assert_eq!(*VlSeconds::REGISTER_ADDRESS, 0x02);
        assert_eq!(*Years::REGISTER_ADDRESS, 0x08);
        assert_eq!(*Timer::REGISTER_ADDRESS, 0x0F);
        assert_eq!(*Timer::DEFAULT_DEVICE_ADDRESS, 0x51);
    }
}
