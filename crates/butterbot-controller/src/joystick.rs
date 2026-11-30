//! The joystick: from ADC readings to the position that is sent to the robot, as
//! `Joystick` and `RCScreen` of the C++ firmware do it.

use butterbot_protocol::Drive;

/// Time between two readings of an axis, in ms.
pub const SAMPLE_MS: u32 = 20;

/// How much a new reading counts against the ones before.
const SMOOTHING: f32 = 0.3;

/// Deflection under which the axis counts as at rest, in the steps of [`FULL`].
const DEAD_ZONE: i32 = 15;

/// The steps between rest and full deflection. The C++ firmware counts in percent of the
/// range of the ADC and takes 65 % as full deflection.
const FULL: i32 = 65;

/// The readings between which an axis moves. Readings have 12 bits.
///
/// No two sticks are alike: on one controller the axes rested near the middle but reached
/// only two thirds and half of what the C++ firmware assumes, so the robot never got full
/// speed. The owner can therefore set the travel of a controller at build time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Travel {
    /// The reading at one end.
    pub low: u16,
    /// The reading at rest.
    pub rest: u16,
    /// The reading at the other end.
    pub high: u16,
}

impl Travel {
    /// What the C++ firmware assumes for every axis: rest in the middle of the range of
    /// the ADC, full deflection at 65 % of the way to either end.
    pub const STOCK: Self = Self {
        low: 717,
        rest: 2_048,
        high: 3_379,
    };

    /// Whether the three readings are in order, which the mapping needs.
    #[must_use]
    pub const fn is_valid(self) -> bool {
        self.low < self.rest && self.rest < self.high
    }
}

impl Default for Travel {
    fn default() -> Self {
        Self::STOCK
    }
}

/// Shortest time between two positions sent to the robot, in ms.
const SEND_EVERY_MS: u32 = 100;

/// One axis of the joystick.
#[derive(Debug, Clone, Default)]
pub struct Axis {
    /// The readings between which the axis moves.
    travel: Travel,
    /// The smoothed reading; `None` before the first reading.
    smoothed: Option<f32>,
}

impl Axis {
    /// An axis that moves between the given readings.
    #[must_use]
    pub fn new(travel: Travel) -> Self {
        Self {
            travel,
            smoothed: None,
        }
    }

    /// The smoothed reading, for finding the travel of a stick; `None` before the first
    /// reading.
    #[must_use]
    pub fn smoothed(&self) -> Option<f32> {
        self.smoothed
    }

    /// Takes a reading and returns the deflection, -100 to 100, 0 inside the dead zone.
    pub fn read(&mut self, reading: u16) -> i8 {
        let reading = f32::from(reading);
        let smoothed = match self.smoothed {
            Some(before) => SMOOTHING * reading + (1.0 - SMOOTHING) * before,
            None => reading,
        };
        self.smoothed = Some(smoothed);

        let Travel { low, rest, high } = self.travel;
        let from_rest = smoothed - f32::from(rest);
        let way = if from_rest < 0.0 {
            f32::from(rest) - f32::from(low)
        } else {
            f32::from(high) - f32::from(rest)
        };

        // Cut to whole steps as in the C++ firmware.
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_precision_loss,
            reason = "see the comment above; FULL is small"
        )]
        let percent = ((from_rest / way * FULL as f32) as i32).clamp(-FULL, FULL);

        if percent.abs() < DEAD_ZONE {
            return 0;
        }

        #[expect(
            clippy::cast_possible_truncation,
            reason = "-100 to 100 after the clamp"
        )]
        let deflection = (100 * percent / FULL) as i8;

        deflection
    }
}

/// Both axes of the joystick.
#[derive(Debug, Clone, Default)]
pub struct Joystick {
    /// Left to right; the readings fall towards the right.
    horizontal: Axis,
    /// Backward to forward.
    vertical: Axis,
}

impl Joystick {
    /// A joystick whose axes move between the given readings.
    #[must_use]
    pub fn new(horizontal: Travel, vertical: Travel) -> Self {
        Self {
            horizontal: Axis::new(horizontal),
            vertical: Axis::new(vertical),
        }
    }

    /// The smoothed readings of the horizontal and the vertical axis, for finding the
    /// travel of a stick; `None` before the first reading.
    #[must_use]
    pub fn smoothed(&self) -> Option<(f32, f32)> {
        self.horizontal.smoothed().zip(self.vertical.smoothed())
    }

    /// Takes one reading of each axis and returns the position.
    pub fn read(&mut self, horizontal: u16, vertical: u16) -> Drive {
        Drive {
            x: -self.horizontal.read(horizontal),
            y: self.vertical.read(vertical),
        }
    }
}

/// Decides when a position goes to the robot: when it changed, and not more often than
/// every 100 ms.
#[derive(Debug, Clone)]
pub struct Sender {
    /// The position the robot knows.
    sent: Drive,
    /// When that position was sent, in ms; `None` before the first one.
    sent_at_ms: Option<u32>,
}

impl Default for Sender {
    fn default() -> Self {
        Self::new()
    }
}

impl Sender {
    /// A sender for a robot that knows the joystick at rest: remote control begins with
    /// that position.
    #[must_use]
    pub fn new() -> Self {
        Self {
            sent: Drive { x: 0, y: 0 },
            sent_at_ms: None,
        }
    }

    /// Returns the position if it has to be sent at the time `now_ms`.
    pub fn due(&mut self, position: Drive, now_ms: u32) -> Option<Drive> {
        let too_early = self
            .sent_at_ms
            .is_some_and(|at| now_ms.wrapping_sub(at) < SEND_EVERY_MS);

        if position == self.sent || too_early {
            return None;
        }

        self.sent = position;
        self.sent_at_ms = Some(now_ms);

        Some(position)
    }
}
