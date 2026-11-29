//! From the joystick of the controller to the speeds of the two motors.
//!
//! The C++ firmware does not mix the two axes. It sorts the direction of the joystick into
//! one of eight sectors of 45°, each with a fixed ratio of the two motors, and scales that
//! with twice the deflection:
//!
//! | Sector | Direction | Left | Right |
//! |---|---|---|---|
//! | 0 | forward | 1 | 1 |
//! | 1 | forward right | 1 | 0.2 |
//! | 2 | right | 1 | -1 |
//! | 3 | backward right | -1 | -0.2 |
//! | 4 | backward | -1 | -1 |
//! | 5 | backward left | -0.2 | -1 |
//! | 6 | left | -1 | 1 |
//! | 7 | forward left | 0.2 | 1 |

use crate::Drive;

/// Fastest speed of a motor, in either direction.
const MAX_SPEED: f32 = 100.0;

/// Width of a sector, in degrees.
const SECTOR: f32 = 360.0 / 8.0;

/// Factor from radians to degrees, as the C++ firmware has it.
const DEGREES_PER_RADIAN: f32 = 57.295_78;

/// Share of the speed that the left and the right motor get, per sector.
const RATIOS: [(f32, f32); 8] = [
    (1.0, 1.0),
    (1.0, 0.2),
    (1.0, -1.0),
    (-1.0, -0.2),
    (-1.0, -1.0),
    (-0.2, -1.0),
    (-1.0, 1.0),
    (0.2, 1.0),
];

impl Drive {
    /// The speeds of the left and the right motor for this position of the joystick, each
    /// from -100 (backward) to 100 (forward).
    ///
    /// Half deflection already gives full speed.
    #[must_use]
    pub fn motor_speeds(self) -> (i8, i8) {
        if self.x == 0 && self.y == 0 {
            return (0, 0);
        }

        let (x, y) = (f32::from(self.x), f32::from(self.y));
        let squared = x * x + y * y;
        let speed = squared.sqrt().clamp(0.0, MAX_SPEED);
        let (left, right) = RATIOS[sector(x, y, squared)];

        (to_speed(left * speed * 2.0), to_speed(right * speed * 2.0))
    }
}

/// The sector a direction lies in; `squared` is the squared length of the direction.
///
/// The steps follow the C++ firmware one by one, so that directions on the border between
/// two sectors fall to the same side.
fn sector(x: f32, y: f32, squared: f32) -> usize {
    let scale = 1.0 / squared.sqrt();
    let mut angle = (y * scale).clamp(-1.0, 1.0).acos() * DEGREES_PER_RADIAN;

    if x * scale < 0.0 {
        angle = 360.0 - angle;
    }

    let mut shifted = angle + SECTOR / 2.0;

    if shifted >= 360.0 {
        shifted -= 360.0;
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "the angle is in 0..360, so the quotient is in 0..8"
    )]
    let number = (shifted / SECTOR).floor() as usize;

    number.min(RATIOS.len() - 1)
}

/// Limits a speed to what a motor takes and drops its fraction, as the C++ firmware does.
fn to_speed(speed: f32) -> i8 {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the value is limited to -100..=100 first"
    )]
    let speed = speed.clamp(-MAX_SPEED, MAX_SPEED) as i8;

    speed
}
