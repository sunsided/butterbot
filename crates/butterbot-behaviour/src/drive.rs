//! Driving without the controller: the moves the robot makes on a voice command or on
//! its own, and the rule for when the sensors forbid them. After `MovementCommandRoutine`
//! and `WanderRoutine` of the C++ firmware.

use butterbot_phrases::Phrase;

/// Full motor speed.
const SPEED: i8 = 100;

/// How long the robot drives for "go forward" or "go backward", in milliseconds; about
/// 10 cm.
const STRAIGHT_MS: u32 = 2_700;

/// How long a quarter turn takes, in milliseconds.
const QUARTER_TURN_MS: u32 = 1_700;

/// How long a half turn takes, in milliseconds.
const HALF_TURN_MS: u32 = 4_000;

/// The least and the most the robot turns when it wanders, in degrees.
const WANDER_TURN_DEGREES: (u32, u32) = (90, 360);

/// The shortest and the longest stretch the robot drives when it wanders, in
/// milliseconds.
const WANDER_STRAIGHT_MS: (u32, u32) = (500, 2_500);

/// One stretch of driving: motor speeds from -100 to 100, held for a time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Move {
    /// The speed of the left motor.
    pub left: i8,
    /// The speed of the right motor.
    pub right: i8,
    /// How long the speeds are held, in milliseconds.
    pub ms: u32,
}

impl Move {
    /// Both motors forward for `ms`.
    const fn straight(ms: u32) -> Self {
        Self {
            left: SPEED,
            right: SPEED,
            ms,
        }
    }

    /// A turn on the spot for `ms`, to the right or to the left.
    const fn turn(right: bool, ms: u32) -> Self {
        let speed = if right { SPEED } else { -SPEED };

        Self {
            left: speed,
            right: -speed,
            ms,
        }
    }
}

/// The move for a voice command, by the number the command table gives it, which is
/// also the direction in the message to the controller (`VoiceControlData` of the C++
/// firmware): forward, backward, left, right, turn around. With it comes what the robot
/// says first.
#[must_use]
pub fn voice_move(direction: u8) -> Option<(Phrase, Move)> {
    Some(match direction {
        0 => (Phrase::VoiceForward, Move::straight(STRAIGHT_MS)),
        1 => (
            Phrase::VoiceBackward,
            Move {
                left: -SPEED,
                right: -SPEED,
                ms: STRAIGHT_MS,
            },
        ),
        2 => (Phrase::VoiceTurnLeft, Move::turn(false, QUARTER_TURN_MS)),
        3 => (Phrase::VoiceTurnRight, Move::turn(true, QUARTER_TURN_MS)),
        4 => (Phrase::VoiceTurn180, Move::turn(false, HALF_TURN_MS)),
        _ => return None,
    })
}

/// The two moves of a wander: a turn and a stretch forward, in either order. `random`
/// gives the numbers to choose with.
pub fn wander(mut random: impl FnMut() -> u32) -> [Move; 2] {
    let turn_first = random() % 2 == 1;
    let (least, most) = WANDER_TURN_DEGREES;
    let degrees = least + random() % (most - least + 1);
    let turn = Move::turn(random() % 2 == 1, degrees * HALF_TURN_MS / 180);
    let (shortest, longest) = WANDER_STRAIGHT_MS;
    let straight = Move::straight(shortest + random() % (longest - shortest + 1));

    if turn_first {
        [turn, straight]
    } else {
        [straight, turn]
    }
}

/// What the two distance sensors see. `None` stands for a sensor that has not reported.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Surroundings {
    /// Whether something is right in front of the robot.
    pub front_covered: Option<bool>,
    /// Whether there is ground under the robot.
    pub bottom_covered: Option<bool>,
}

impl Surroundings {
    /// Whether the robot must not drive: something is in the way, or, if the sensor
    /// under the robot is `trusted` (its mode is "on"), the ground ends.
    #[must_use]
    pub fn blocked(self, trusted: bool) -> bool {
        self.front_covered == Some(true) || (trusted && self.bottom_covered == Some(false))
    }
}

/// Why the robot does not drive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// It is on the charger.
    Charging,
    /// It does not stand upright on the ground.
    Unstable,
    /// The distance sensors forbid it.
    Blocked,
}

impl Refusal {
    /// What the robot says.
    #[must_use]
    pub fn phrase(self) -> Phrase {
        match self {
            Self::Charging => Phrase::CannotPerformPlugged,
            Self::Unstable | Self::Blocked => Phrase::CannotMove,
        }
    }

    /// The payload of the message to the controller (`CantMoveData` of the C++
    /// firmware); the sensors forbidding it is not reported.
    #[must_use]
    pub fn message(self) -> Option<[u8; 1]> {
        match self {
            Self::Charging => Some([0]),
            Self::Unstable => Some([1]),
            Self::Blocked => None,
        }
    }
}
