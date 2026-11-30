//! The joystick: from ADC readings to the position that is sent to the robot, as
//! `Joystick` and `RCScreen` of the C++ firmware do it.

use butterbot_protocol::Drive;

/// Time between two readings of an axis, in ms.
pub const SAMPLE_MS: u32 = 20;

/// How much a new reading counts against the ones before.
const SMOOTHING: f32 = 0.3;

/// The reading of an axis at rest; readings have 12 bits.
const CENTER: f32 = 2_048.0;

/// Deflection in percent of the range under which the axis counts as at rest.
const DEAD_ZONE: i32 = 15;

/// Deflection in percent of the range that counts as full deflection.
const FULL: i32 = 65;

/// Shortest time between two positions sent to the robot, in ms.
const SEND_EVERY_MS: u32 = 100;

/// One axis of the joystick.
#[derive(Debug, Clone, Default)]
pub struct Axis {
    /// The smoothed reading; `None` before the first reading.
    smoothed: Option<f32>,
}

impl Axis {
    /// Takes a reading and returns the deflection, -100 to 100, 0 inside the dead zone.
    pub fn read(&mut self, reading: u16) -> i8 {
        let reading = f32::from(reading);
        let smoothed = match self.smoothed {
            Some(before) => SMOOTHING * reading + (1.0 - SMOOTHING) * before,
            None => reading,
        };
        self.smoothed = Some(smoothed);

        // Cut to whole percent as in the C++ firmware.
        #[expect(clippy::cast_possible_truncation, reason = "see the comment above")]
        let percent = (((smoothed - CENTER) / CENTER * 100.0) as i32).clamp(-FULL, FULL);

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
