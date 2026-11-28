//! Driver tests against a register-level model of the chip.

use core::cell::RefCell;
use embedded_hal::delay::DelayNs;
use fake_bus::{FakeI2c, I2cTarget};
use sc7a20::{Error, Sample, Sc7a20};

/// Address of `CTRL_REG1`.
const CTRL_REG1: usize = 0x20;
/// Address of `CTRL_REG4`.
const CTRL_REG4: usize = 0x23;
/// Address of `CTRL_REG5`.
const CTRL_REG5: usize = 0x24;
/// Address of `OUT_X_L`, the first of the six output registers.
const OUT_X_L: usize = 0x28;
/// Address of `FIFO_CTRL_REG`.
const FIFO_CTRL_REG: usize = 0x2E;
/// Address of `FIFO_SRC_REG`.
const FIFO_SRC_REG: usize = 0x2F;

/// A register-level model of the SC7A20 bus interface.
///
/// The address pointer only advances when bit 7 of the sub-address was set, as on the real
/// chip. The sensor and the FIFO are not modelled: tests place values in the registers.
struct Model {
    /// The register contents, indexed by address.
    regs: [u8; 0x40],
    /// The address the next data byte goes to or comes from.
    pointer: usize,
    /// Whether the pointer advances after each data byte.
    auto_increment: bool,
    /// `true` until the first byte of a write transfer set the sub-address.
    expect_address: bool,
    /// Every data byte written, as `(register, value)`, in bus order.
    writes: Vec<(usize, u8)>,
}

impl Model {
    /// Creates a freshly powered-on chip.
    fn new() -> Self {
        let mut regs = [0; 0x40];
        regs[0x0F] = 0x11;
        regs[CTRL_REG1] = 0x07;

        Self {
            regs,
            pointer: 0,
            auto_increment: false,
            expect_address: false,
            writes: Vec::new(),
        }
    }

    /// Places a raw sample in the output registers.
    fn set_output(&mut self, raw: [i16; 3]) {
        for (axis, value) in raw.into_iter().enumerate() {
            let at = OUT_X_L + 2 * axis;
            self.regs[at..at + 2].copy_from_slice(&value.to_le_bytes());
        }
    }

    /// Moves the pointer on if auto-increment was requested.
    fn advance(&mut self) {
        if self.auto_increment {
            self.pointer = (self.pointer + 1) % self.regs.len();
        }
    }

    /// The values written to one register, in order.
    fn writes_to(&self, register: usize) -> Vec<u8> {
        let to_register = self.writes.iter().filter(|(at, _)| *at == register);
        to_register.map(|(_, value)| *value).collect()
    }
}

impl I2cTarget for Model {
    fn address(&self) -> u8 {
        0x18
    }

    fn start(&mut self, is_read: bool) -> bool {
        self.expect_address = !is_read;
        true
    }

    fn write(&mut self, byte: u8) -> bool {
        if self.expect_address {
            self.expect_address = false;
            self.auto_increment = byte & 0x80 != 0;
            self.pointer = usize::from(byte & 0x7F) % self.regs.len();
            return true;
        }

        self.regs[self.pointer] = byte;
        self.writes.push((self.pointer, byte));
        self.advance();
        true
    }

    fn read(&mut self) -> u8 {
        let value = self.regs[self.pointer];
        self.advance();
        value
    }
}

/// A delay that records the total time waited.
#[derive(Default)]
struct Waited {
    /// The time waited so far, in nanoseconds.
    ns: u64,
}

impl DelayNs for Waited {
    fn delay_ns(&mut self, ns: u32) {
        self.ns += u64::from(ns);
    }
}

/// `init` leaves the chip in normal mode, ±2 g, 100 Hz, with block data update.
#[test]
fn init_configures_the_chip() {
    let model = RefCell::new(Model::new());
    // High-resolution, low-power and ±16 g set: init must clear them.
    model.borrow_mut().regs[CTRL_REG4] = 0x38;
    model.borrow_mut().regs[CTRL_REG1] = 0x0F;
    let mut accel = Sc7a20::new(FakeI2c::new(&model));
    let mut delay = Waited::default();

    accel.init(&mut delay).unwrap();

    let model = model.borrow();
    assert_eq!(model.regs[CTRL_REG1], 0x57);
    assert_eq!(model.regs[CTRL_REG4], 0x80);
    assert_eq!(model.regs[FIFO_CTRL_REG], 0x00);
    assert_eq!(delay.ns, 5_000_000);
}

/// Another chip at the same address is reported and left alone.
#[test]
fn init_rejects_other_chips() {
    let model = RefCell::new(Model::new());
    // The identification of an LIS3DH.
    model.borrow_mut().regs[0x0F] = 0x33;
    let mut accel = Sc7a20::new(FakeI2c::new(&model));

    let result = accel.init(&mut Waited::default());

    assert_eq!(result, Err(Error::UnexpectedDeviceId(0x33)));
    assert_eq!(model.borrow().writes, []);
}

/// All six output bytes are read with auto-increment and scaled to g.
#[test]
fn read_sample_scales_to_g() {
    let model = RefCell::new(Model::new());
    model.borrow_mut().set_output([16_000, -8_000, 64]);
    let mut accel = Sc7a20::new(FakeI2c::new(&model));

    assert_eq!(accel.read_raw().unwrap(), [16_000, -8_000, 64]);
    assert_eq!(
        accel.read_sample().unwrap(),
        Sample {
            x: 1.0,
            y: -0.5,
            z: 0.004
        }
    );
}

/// Starting and stopping switches both the FIFO mode and the FIFO enable bit.
#[test]
fn fifo_start_and_stop() {
    let model = RefCell::new(Model::new());
    let mut accel = Sc7a20::new(FakeI2c::new(&model));

    accel.start_fifo().unwrap();
    assert_eq!(model.borrow().regs[FIFO_CTRL_REG], 0xC0);
    assert_eq!(model.borrow().regs[CTRL_REG5], 0x40);

    accel.stop_fifo().unwrap();
    assert_eq!(model.borrow().regs[FIFO_CTRL_REG], 0x00);
    assert_eq!(model.borrow().regs[CTRL_REG5], 0x00);
}

/// Draining reads as many samples as the chip reports and restarts the FIFO through
/// bypass mode.
#[test]
fn read_fifo_drains_and_restarts() {
    let model = RefCell::new(Model::new());
    model.borrow_mut().regs[FIFO_SRC_REG] = 0x03;
    model.borrow_mut().set_output([16_000, 0, 0]);
    let mut accel = Sc7a20::new(FakeI2c::new(&model));
    let mut samples = [Sample::default(); sc7a20::FIFO_DEPTH];

    let count = accel.read_fifo(&mut samples).unwrap();

    assert_eq!(count, 3);
    assert_eq!(
        samples[2],
        Sample {
            x: 1.0,
            y: 0.0,
            z: 0.0
        }
    );
    assert_eq!(samples[3], Sample::default());
    assert_eq!(model.borrow().writes_to(FIFO_CTRL_REG), [0x40, 0x00, 0xC0]);
}

/// A short buffer limits how many samples are read.
#[test]
fn read_fifo_respects_the_buffer() {
    let model = RefCell::new(Model::new());
    model.borrow_mut().regs[FIFO_SRC_REG] = 0x1F;
    let mut accel = Sc7a20::new(FakeI2c::new(&model));

    assert_eq!(accel.read_fifo(&mut [Sample::default(); 2]).unwrap(), 2);
}
