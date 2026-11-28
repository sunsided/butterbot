//! Driver tests against a register-level model of the chip.

use core::cell::RefCell;
use fake_bus::{FakeI2c, I2cTarget};
use tca9555_ng::Tca9555;
use tca9555_ng::registers::{Configuration1, OutputPort0};

/// A register-level model of the TCA9555.
struct Model {
    /// Output, polarity and configuration registers, indexed by command byte. The input
    /// registers at index 0 and 1 are derived, see [`Model::register`].
    regs: [u8; 8],
    /// The register selected by the last command byte.
    pointer: u8,
    /// `true` until the first byte of a write transfer set the command byte.
    expect_command: bool,
    /// The levels applied externally to the pins; only relevant for inputs.
    external: u16,
    /// Every data byte written, as `(register, value)`, in bus order.
    writes: Vec<(u8, u8)>,
}

impl Model {
    /// Creates a freshly powered-on chip with all pins pulled high externally.
    fn new() -> Self {
        Self {
            regs: [0, 0, 0xFF, 0xFF, 0x00, 0x00, 0xFF, 0xFF],
            pointer: 0,
            expect_command: false,
            external: 0xFFFF,
            writes: Vec::new(),
        }
    }

    /// The value a read of the register at command byte `index` returns.
    fn register(&self, index: u8) -> u8 {
        let port = usize::from(index & 1);

        if index > 1 {
            return self.regs[usize::from(index)];
        }

        let (output, polarity, inputs) = (
            self.regs[2 + port],
            self.regs[4 + port],
            self.regs[6 + port],
        );
        let external = self.external.to_le_bytes()[port];

        (output & !inputs | external & inputs) ^ (polarity & inputs)
    }
}

impl I2cTarget for Model {
    fn address(&self) -> u8 {
        0x20
    }

    fn start(&mut self, is_read: bool) -> bool {
        self.expect_command = !is_read;
        true
    }

    fn write(&mut self, byte: u8) -> bool {
        if self.expect_command {
            self.expect_command = false;
            self.pointer = byte;
            return byte < 8;
        }

        if self.pointer > 1 {
            self.regs[usize::from(self.pointer)] = byte;
        }

        self.writes.push((self.pointer, byte));
        self.pointer ^= 1;
        true
    }

    fn read(&mut self) -> u8 {
        let value = self.register(self.pointer);
        self.pointer ^= 1;
        value
    }
}

/// The driver reads the power-up state of both ports.
#[test]
fn power_up_defaults() {
    let model = RefCell::new(Model::new());
    let mut io = Tca9555::new(FakeI2c::new(&model));

    assert_eq!(io.read_outputs().unwrap(), 0xFFFF);
    assert_eq!(io.read_polarity_inversion().unwrap(), 0x0000);
    assert_eq!(io.read_configuration().unwrap(), 0xFFFF);
    assert_eq!(io.read_inputs().unwrap(), 0xFFFF);
}

/// Port 0 travels in the low byte and port 1 in the high byte.
#[test]
fn ports_map_to_bytes() {
    let model = RefCell::new(Model::new());
    let mut io = Tca9555::new(FakeI2c::new(&model));

    io.write_outputs(0x8001).unwrap();
    assert_eq!(model.borrow().writes, [(0x02, 0x01), (0x03, 0x80)]);

    model.borrow_mut().external = 0x1234;
    assert_eq!(io.read_inputs().unwrap(), 0x1234);
}

/// A pin turned into an output drives the requested level from the first moment.
#[test]
fn make_outputs_writes_latch_before_direction() {
    let model = RefCell::new(Model::new());
    let mut io = Tca9555::new(FakeI2c::new(&model));

    io.make_outputs(0x0101, 0x0001).unwrap();

    assert_eq!(
        model.borrow().writes,
        [(0x02, 0xFF), (0x03, 0xFE), (0x06, 0xFE), (0x07, 0xFE)]
    );
    model.borrow_mut().external = 0x0000;
    assert_eq!(io.read_inputs().unwrap(), 0x0001);
}

/// Masked updates leave the other pins alone.
#[test]
fn masked_updates() {
    let model = RefCell::new(Model::new());
    let mut io = Tca9555::new(FakeI2c::new(&model));

    io.set_low(0x0010).unwrap();
    assert_eq!(io.read_outputs().unwrap(), 0xFFEF);
    io.set_high(0x0010).unwrap();
    assert_eq!(io.read_outputs().unwrap(), 0xFFFF);

    io.write_configuration(0x00FF).unwrap();
    io.make_inputs(0x8000).unwrap();
    assert_eq!(io.read_configuration().unwrap(), 0x80FF);
}

/// Polarity inversion flips input pins only.
#[test]
fn polarity_inversion() {
    let model = RefCell::new(Model::new());
    let mut io = Tca9555::new(FakeI2c::new(&model));

    io.make_outputs(0x0001, 0x0001).unwrap();
    io.write_polarity_inversion(0x0003).unwrap();

    assert_eq!(io.read_inputs().unwrap(), 0xFFFD);
}

/// Typed single-register access addresses one port.
#[test]
fn typed_register_access() {
    let model = RefCell::new(Model::new());
    let mut io = Tca9555::new(FakeI2c::new(&model));

    io.write_register(OutputPort0::new().with_p3(false))
        .unwrap();
    assert_eq!(io.read_outputs().unwrap(), 0xFFF7);
    assert!(io.read_register::<Configuration1>().unwrap().p7());
}
