//! The dance: random moves, each followed by its counterpart, so that the robot stays
//! about where it is. After `DanceRoutine` of the C++ firmware.

use crate::drive::Move;
use butterbot_phrases::Phrase;
use butterbot_voice::fuzzy::Phrase as Heard;

/// The shortest and the longest dance, in milliseconds.
const LENGTH_MS: (u32, u32) = (8_000, 25_000);

/// How long after the start the robot first considers a remark, in milliseconds.
pub const FIRST_REMARK_AFTER_MS: u32 = 3_000;

/// The shortest and the longest time between two chances of a remark, in milliseconds.
const REMARK_EVERY_MS: (u32, u32) = (3_000, 5_000);

/// How likely the robot says something at such a chance, in percent.
const REMARK_CHANCE_PERCENT: u32 = 35;

/// What ends the dance by voice: the text, and how the recognizer knows it.
pub const STOP: (&str, Heard<'static>) = (
    "stop dancing",
    Heard {
        phonemes: "STnP DaNSgl",
        core: Some("STnP"),
        threshold: 0.25,
    },
);

/// Why a dance ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    /// Its time was over.
    Natural,
    /// Somebody said "stop dancing".
    Voice,
    /// Something came in between: the button, the controller, a module, or the sensors.
    Interrupted,
}

impl End {
    /// What the robot says at the end, if anything.
    #[must_use]
    pub fn phrase(self) -> Option<Phrase> {
        match self {
            Self::Natural => None,
            Self::Voice => Some(Phrase::DanceStopped),
            Self::Interrupted => Some(Phrase::DanceInterrupted),
        }
    }
}

/// The pairs of moves: forward and backward, two turns on the spot at two speeds, and
/// two curves.
const PAIRS: [[Move; 2]; 4] = [
    [step(60, 60, 800), step(-60, -60, 800)],
    [step(-80, 80, 600), step(80, -80, 600)],
    [step(-100, 100, 900), step(100, -100, 900)],
    [step(70, 35, 500), step(35, 70, 500)],
];

/// A move from its speeds and its time.
const fn step(left: i8, right: i8, ms: u32) -> Move {
    Move { left, right, ms }
}

/// How long a dance lasts, in milliseconds, from a random number.
#[must_use]
pub fn length_ms(random: u32) -> u32 {
    LENGTH_MS.0 + random % (LENGTH_MS.1 - LENGTH_MS.0 + 1)
}

/// How long until the next chance of a remark, in milliseconds, from a random number.
#[must_use]
pub fn remark_pause_ms(random: u32) -> u32 {
    REMARK_EVERY_MS.0 + random % (REMARK_EVERY_MS.1 - REMARK_EVERY_MS.0)
}

/// Whether the robot says something at a chance of a remark, from a random number.
#[must_use]
pub fn remarks(random: u32) -> bool {
    random % 100 < REMARK_CHANCE_PERCENT
}

/// Picks the moves of a dance.
#[derive(Debug, Default)]
pub struct Choreography {
    /// The move that answers the one before, if that is still to come.
    counterpart: Option<Move>,
    /// The pair picked last, which is not picked again right away.
    last_pair: Option<usize>,
}

impl Choreography {
    /// The next move: the counterpart of the one before, or the first of a new pair in
    /// a random order. `random` gives the numbers to choose with.
    pub fn next(&mut self, mut random: impl FnMut() -> u32) -> Move {
        if let Some(counterpart) = self.counterpart.take() {
            return counterpart;
        }

        // One of the other pairs, so that the choice ends after one number.
        let others = PAIRS.len() - usize::from(self.last_pair.is_some());
        let mut pair = random() as usize % others;

        if self.last_pair.is_some_and(|last| pair >= last) {
            pair += 1;
        }

        let first = random() as usize % 2;

        self.last_pair = Some(pair);
        self.counterpart = Some(PAIRS[pair][1 - first]);

        PAIRS[pair][first]
    }
}
