//! Looking for a person: the robot turns on the spot in steps and looks for a face after
//! each, turns towards the face it finds, and drives a little towards it. After
//! `PersonRoutine` and `SummonEventRoutine` of the C++ firmware.

use crate::drive::Move;
use butterbot_phrases::Phrase;

/// How long the robot looks for a face between two turns, in milliseconds: time for
/// about seven pictures.
pub const LOOK_MS: u32 = 700;

/// How often the robot turns before it gives up: eight eighths of a circle.
pub const TURNS: u8 = 8;

/// How long one turn takes, in milliseconds.
const TURN_MS: u32 = 1_000;

/// The motor speed while the robot turns towards a face.
const CENTER_SPEED: i8 = 60;

/// How far from the middle of the picture a face may be, as a part of the width, to
/// count as straight ahead.
const CENTER_BAND: f32 = 0.15;

/// How long the robot turns towards a face at most, in milliseconds.
pub const CENTER_WITHIN_MS: u32 = 4_000;

/// The shortest and the longest stretch the robot drives towards a face, in milliseconds.
const APPROACH_MS: (u32, u32) = (1_000, 2_000);

/// One turn of the search, to the right or to the left.
#[must_use]
pub const fn turn(right: bool) -> Move {
    let speed = if right { 100 } else { -100 };

    Move {
        left: speed,
        right: -speed,
        ms: TURN_MS,
    }
}

/// The motor speeds that turn the robot towards a face whose middle is at `x`, from 0 at
/// the left edge of the picture to 1 at the right. `None` if the face is straight ahead.
#[must_use]
pub fn steer(x: f32) -> Option<(i8, i8)> {
    let error = x - 0.5;

    if error.abs() <= CENTER_BAND {
        None
    } else if error > 0.0 {
        Some((CENTER_SPEED, -CENTER_SPEED))
    } else {
        Some((-CENTER_SPEED, CENTER_SPEED))
    }
}

/// The stretch towards the face, from a random number.
#[must_use]
pub fn approach(random: u32) -> Move {
    Move {
        left: 100,
        right: 100,
        ms: APPROACH_MS.0 + random % (APPROACH_MS.1 - APPROACH_MS.0 + 1),
    }
}

/// How a search ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// The robot stands in front of a face; `known` if it is the owner's.
    Found {
        /// Whether the face is a known one.
        known: bool,
    },
    /// No face all the way round.
    NotFound,
    /// The sensors, or somebody's hands, stopped the robot.
    Interrupted,
}

/// What the robot says to the person it found on its own.
#[must_use]
pub fn greeting(known: bool) -> Phrase {
    if known {
        Phrase::PersonOwnerGreeting
    } else {
        Phrase::PersonStrangerGreeting
    }
}

/// The payload of the message to the controller about a greeting (`PersonData` of the
/// C++ firmware).
#[must_use]
pub fn greeting_message(known: bool, wording: u8) -> [u8; 2] {
    [wording, u8::from(known)]
}

/// A step of coming when called, as the controller is told (`SummonData::Phase` of the
/// C++ firmware).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Summon {
    /// The search starts.
    Start,
    /// The robot stands in front of somebody.
    Found,
    /// Nobody all the way round.
    NotFound,
    /// The robot is on the charger.
    Charging,
    /// The robot does not stand safely, or something is in the way.
    Unsafe,
    /// The search was stopped.
    Interrupted,
}

impl Summon {
    /// What the robot says.
    #[must_use]
    pub fn phrase(self) -> Phrase {
        match self {
            Self::Start => Phrase::SummonStart,
            Self::Found => Phrase::SummonFound,
            Self::NotFound => Phrase::SummonNotFound,
            Self::Charging => Phrase::SummonCharging,
            Self::Unsafe => Phrase::CannotMove,
            Self::Interrupted => Phrase::RoutineInterrupted,
        }
    }

    /// The payload of the message to the controller for a wording.
    #[must_use]
    pub fn message(self, wording: u8) -> [u8; 2] {
        [self as u8, wording]
    }
}

impl From<Outcome> for Summon {
    fn from(outcome: Outcome) -> Self {
        match outcome {
            Outcome::Found { .. } => Self::Found,
            Outcome::NotFound => Self::NotFound,
            Outcome::Interrupted => Self::Interrupted,
        }
    }
}
