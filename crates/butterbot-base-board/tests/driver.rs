//! Driver tests against a model of the base board that records what it is sent.

use butterbot_base_board::{
    BaseBoard, ChargingState, Error, Event, MAX_EVENTS, ProximitySensor, ProximityState,
};
use core::cell::RefCell;
use fake_bus::{FakeI2c, I2cTarget};

/// A model of the base board: it records every write transfer and answers reads from the
/// register the last write selected.
#[derive(Default)]
struct Model {
    /// All write transfers so far, in order, without the address byte.
    writes: Vec<Vec<u8>>,
    /// The bytes the next read transfer returns.
    response: Vec<u8>,
    /// The value of the charge state register.
    charge_state: u8,
    /// Events that wait, in wire format.
    events: Vec<[u8; 3]>,
    /// `true` while the transfer in progress is a write.
    writing: bool,
}

impl Model {
    /// Prepares the answer to the write transfer that just ended.
    fn answer_last_write(&mut self) {
        let Some(write) = self.writes.last() else {
            return;
        };

        self.response = match write.as_slice() {
            [0x00] => vec![0x69],
            [0x0A] => vec![self.charge_state],
            [0x0B] => vec![u8::try_from(self.events.len()).unwrap()],
            [0x0C, count] => self.events.drain(..usize::from(*count)).flatten().collect(),
            _ => Vec::new(),
        };
    }
}

impl I2cTarget for Model {
    fn address(&self) -> u8 {
        0x69
    }

    fn start(&mut self, is_read: bool) -> bool {
        if self.writing {
            self.answer_last_write();
        }

        self.writing = !is_read;

        if self.writing {
            self.writes.push(Vec::new());
        }

        true
    }

    fn write(&mut self, byte: u8) -> bool {
        self.writes.last_mut().unwrap().push(byte);
        true
    }

    fn read(&mut self) -> u8 {
        self.response.remove(0)
    }

    fn stop(&mut self) {
        self.writing = false;
    }
}

/// A delay that only records how long it was asked to wait.
#[derive(Default)]
struct RecordedDelay {
    /// Sum of all requested delays, in nanoseconds.
    total_ns: u64,
}

impl embedded_hal::delay::DelayNs for RecordedDelay {
    fn delay_ns(&mut self, ns: u32) {
        self.total_ns += u64::from(ns);
    }
}

#[test]
fn identify_reads_the_id() {
    let model = RefCell::new(Model::default());
    let mut board = BaseBoard::new(FakeI2c::new(&model));

    assert_eq!(board.identify(), Ok(0x69));
}

#[test]
fn reset_writes_the_register_alone_and_waits() {
    let model = RefCell::new(Model::default());
    let mut board = BaseBoard::new(FakeI2c::new(&model));
    let mut delay = RecordedDelay::default();

    board.reset(&mut delay).unwrap();

    assert_eq!(model.borrow().writes, [[0x01]]);
    assert_eq!(delay.total_ns, 200_000_000);
}

#[test]
fn motors_go_out_negated_in_one_write() {
    let model = RefCell::new(Model::default());
    let mut board = BaseBoard::new(FakeI2c::new(&model));

    board.set_motors(30, -100).unwrap();

    assert_eq!(model.borrow().writes, [[0x02, 0xE2, 100]]);
}

#[test]
fn motor_speed_without_counterpart_saturates() {
    let model = RefCell::new(Model::default());
    let mut board = BaseBoard::new(FakeI2c::new(&model));

    board.set_motors(-128, 0).unwrap();

    assert_eq!(model.borrow().writes, [[0x02, 127, 0]]);
}

#[test]
fn proximity_commands_match_the_protocol() {
    let model = RefCell::new(Model::default());
    let mut board = BaseBoard::new(FakeI2c::new(&model));

    board.set_proximity_scanning(true).unwrap();
    board.set_proximity_scanning(false).unwrap();
    board.request_proximity_state().unwrap();

    assert_eq!(
        model.borrow().writes,
        [vec![0x04, 1], vec![0x04, 0], vec![0x09]]
    );
}

#[test]
fn charging_state_is_decoded() {
    let model = RefCell::new(Model {
        charge_state: 2,
        ..Model::default()
    });
    let mut board = BaseBoard::new(FakeI2c::new(&model));

    assert_eq!(board.charging_state(), Ok(ChargingState::Full));
}

#[test]
fn undefined_charging_state_is_an_error() {
    let model = RefCell::new(Model {
        charge_state: 3,
        ..Model::default()
    });
    let mut board = BaseBoard::new(FakeI2c::new(&model));

    assert_eq!(board.charging_state(), Err(Error::UnexpectedValue(3)));
}

#[test]
fn events_are_fetched_and_decoded() {
    let events = vec![[0, 1, 2], [1, 1, 1], [2, 1, 0], [7, 8, 9], [1, 0, 2]];
    let model = RefCell::new(Model {
        events,
        ..Model::default()
    });
    let mut board = BaseBoard::new(FakeI2c::new(&model));
    let mut received = [Event::Unknown([0; 3]); 8];

    let count = board.read_events(&mut received).unwrap();

    assert_eq!(
        received[..count],
        [
            Event::ProximityReading {
                front: ProximityState::Covered,
                bottom: ProximityState::Uncovered,
            },
            Event::ProximityChange {
                sensor: ProximitySensor::Bottom,
                covered: true
            },
            Event::ChargeStateChanged(ChargingState::Charging),
            Event::Unknown([7, 8, 9]),
            Event::Unknown([1, 0, 2]),
        ]
    );
    assert_eq!(model.borrow().writes, [vec![0x0B], vec![0x0C, 5]]);
}

#[test]
fn events_are_fetched_in_bounded_batches() {
    let model = RefCell::new(Model {
        events: vec![[2, 0, 0]; 11],
        ..Model::default()
    });
    let mut board = BaseBoard::new(FakeI2c::new(&model));
    let mut received = [Event::Unknown([0; 3]); 16];

    assert_eq!(board.read_events(&mut received), Ok(MAX_EVENTS));
    assert_eq!(board.read_events(&mut received[..2]), Ok(2));
    assert_eq!(board.read_events(&mut received), Ok(1));
    assert_eq!(board.read_events(&mut received), Ok(0));
}
