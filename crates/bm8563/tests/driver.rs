//! Driver tests against a register-level model of the chip.

use bm8563::registers::{ClkoutControl, VlSeconds};
use bm8563::{Bm8563, DateTime, Error};
use core::cell::RefCell;
use fake_bus::{FakeI2c, I2cTarget};

/// A register-level model of the BM8563: sixteen registers behind an auto-incrementing
/// address pointer. The clock does not tick.
struct Model {
    /// The register contents, indexed by address.
    regs: [u8; 16],
    /// The address the next data byte goes to or comes from.
    pointer: usize,
    /// `true` until the first byte of a write transfer set the address.
    expect_address: bool,
}

impl Model {
    /// Creates a chip with all registers set, as far from the cleared state as possible.
    fn new() -> Self {
        Self {
            regs: [0xFF; 16],
            pointer: 0,
            expect_address: false,
        }
    }

    /// Moves the pointer to the next register, wrapping after the last one.
    fn advance(&mut self) {
        self.pointer = (self.pointer + 1) % self.regs.len();
    }
}

impl I2cTarget for Model {
    fn address(&self) -> u8 {
        0x51
    }

    fn start(&mut self, is_read: bool) -> bool {
        self.expect_address = !is_read;
        true
    }

    fn write(&mut self, byte: u8) -> bool {
        if self.expect_address {
            self.expect_address = false;
            self.pointer = usize::from(byte) % self.regs.len();
            return true;
        }

        self.regs[self.pointer] = byte;
        self.advance();
        true
    }

    fn read(&mut self) -> u8 {
        let value = self.regs[self.pointer];
        self.advance();
        value
    }
}

/// Saturday, 28 November 2026, 12:34:56.
const SAMPLE: DateTime = DateTime {
    year: 2026,
    month: 11,
    day: 28,
    weekday: 6,
    hours: 12,
    minutes: 34,
    seconds: 56,
};

/// `init` clears both control registers and nothing else.
#[test]
fn init_clears_control_registers() {
    let model = RefCell::new(Model::new());
    let mut rtc = Bm8563::new(FakeI2c::new(&model));

    rtc.init().unwrap();

    assert_eq!(model.borrow().regs[..3], [0x00, 0x00, 0xFF]);
}

/// The time registers receive BCD digits, the century flag and a cleared voltage-low flag.
#[test]
fn write_encodes_bcd() {
    let model = RefCell::new(Model::new());
    let mut rtc = Bm8563::new(FakeI2c::new(&model));

    rtc.write_datetime(&SAMPLE).unwrap();

    assert_eq!(
        model.borrow().regs[2..10],
        [0x56, 0x34, 0x12, 0x28, 0x06, 0x91, 0x26, 0xFF]
    );
}

/// What was written reads back unchanged.
#[test]
fn roundtrip() {
    let model = RefCell::new(Model::new());
    let mut rtc = Bm8563::new(FakeI2c::new(&model));

    rtc.write_datetime(&SAMPLE).unwrap();

    assert_eq!(rtc.read_datetime().unwrap(), SAMPLE);
}

/// Undefined register bits read as ones do not change the decoded time.
#[test]
fn read_ignores_undefined_bits() {
    let model = RefCell::new(Model::new());
    model.borrow_mut().regs[2..9].copy_from_slice(&[0xD6, 0xB4, 0xD2, 0xE8, 0xFE, 0xF1, 0x26]);
    let mut rtc = Bm8563::new(FakeI2c::new(&model));

    assert_eq!(rtc.read_datetime().unwrap(), SAMPLE);
}

/// A cleared century flag stands for the years 19xx.
#[test]
fn century_flag_selects_1900s() {
    let model = RefCell::new(Model::new());
    let mut rtc = Bm8563::new(FakeI2c::new(&model));
    let datetime = DateTime {
        year: 1999,
        month: 12,
        ..SAMPLE
    };

    rtc.write_datetime(&datetime).unwrap();

    assert_eq!(model.borrow().regs[7..9], [0x12, 0x99]);
    assert_eq!(rtc.read_datetime().unwrap(), datetime);
}

/// Out-of-range fields are rejected before anything reaches the bus.
#[test]
fn invalid_datetime_is_rejected() {
    let model = RefCell::new(Model::new());
    let mut rtc = Bm8563::new(FakeI2c::new(&model));

    for invalid in [
        DateTime {
            year: 2100,
            ..SAMPLE
        },
        DateTime { month: 0, ..SAMPLE },
        DateTime { day: 32, ..SAMPLE },
        DateTime {
            weekday: 7,
            ..SAMPLE
        },
        DateTime {
            hours: 24,
            ..SAMPLE
        },
        DateTime {
            seconds: 60,
            ..SAMPLE
        },
    ] {
        assert_eq!(rtc.write_datetime(&invalid), Err(Error::InvalidDateTime));
    }

    assert_eq!(model.borrow().regs, [0xFF; 16]);
}

/// Typed single-register access reaches registers outside the time block.
#[test]
fn typed_register_access() {
    let model = RefCell::new(Model::new());
    let mut rtc = Bm8563::new(FakeI2c::new(&model));

    rtc.write_register(ClkoutControl::new().with_fe(false))
        .unwrap();

    assert_eq!(model.borrow().regs[0x0D], 0x00);
    assert!(rtc.read_register::<VlSeconds>().unwrap().vl());
}
