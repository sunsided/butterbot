//! Poking the robot: it complains, and more so when poked again and again.

use butterbot_phrases::Phrase;

/// A poke after this many milliseconds without one starts the count again.
const RESET_AFTER_MS: u64 = 60_000;

/// The annoyance rises by one level every this many pokes.
const POKES_PER_LEVEL: u8 = 5;

/// How annoyed the robot is by a poke.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Level {
    /// The first pokes.
    One,
    /// From the fifth poke in a row.
    Two,
    /// From the tenth poke in a row.
    Three,
}

impl Level {
    /// The phrase the robot answers a poke of this level with.
    #[must_use]
    pub fn phrase(self) -> Phrase {
        match self {
            Self::One => Phrase::PokeLvl1,
            Self::Two => Phrase::PokeLvl2,
            Self::Three => Phrase::PokeLvl3,
        }
    }

    /// The payload of the message that tells the controller about the poke: this level and
    /// the number of the wording the robot speaks (`PokeData` of the C++ firmware).
    #[must_use]
    pub fn message(self, wording: u8) -> [u8; 2] {
        [self as u8, wording]
    }
}

/// Counts the pokes in a row.
#[derive(Debug, Clone, Default)]
pub struct Pokes {
    /// When the last poke came, in milliseconds since the robot started; 0 before the first.
    last_ms: u64,
    /// How many pokes came in a row, the last one included.
    in_a_row: u8,
}

impl Pokes {
    /// Nobody poked yet.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Counts a poke at `now_ms`, milliseconds since the robot started, and returns how
    /// annoyed the robot is by it.
    ///
    /// The C++ firmware counts in eight bits and so falls back to [`Level::One`] at the
    /// 256th poke in a row. Here the count stops at 255.
    pub fn poke(&mut self, now_ms: u64) -> Level {
        if now_ms.saturating_sub(self.last_ms) >= RESET_AFTER_MS {
            self.in_a_row = 1;
        } else {
            self.in_a_row = self.in_a_row.saturating_add(1);
        }

        self.last_ms = now_ms;

        match self.in_a_row / POKES_PER_LEVEL {
            0 => Level::One,
            1 => Level::Two,
            _ => Level::Three,
        }
    }
}
