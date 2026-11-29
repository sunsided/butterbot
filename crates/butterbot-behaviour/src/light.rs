//! The red status light: it tells what the robot is doing.

/// What the light shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pattern {
    /// The robot waits: a short flash about once a second.
    Idle,
    /// The robot listens: a short flash about three times a second.
    Listening,
    /// The robot makes a sound: steady light.
    Sounding,
}

impl Pattern {
    /// The pattern for what the robot does. Listening wins over making a sound.
    #[must_use]
    pub fn of(listening: bool, sounding: bool) -> Self {
        if listening {
            Self::Listening
        } else if sounding {
            Self::Sounding
        } else {
            Self::Idle
        }
    }

    /// Whether the light is on, `elapsed_ms` milliseconds after the pattern began.
    #[must_use]
    pub fn is_lit(self, elapsed_ms: u64) -> bool {
        /// How long a flash lasts, in milliseconds.
        const FLASH_MS: u64 = 50;

        let dark_ms = match self {
            Self::Idle => 1_000,
            Self::Listening => 300,
            Self::Sounding => return true,
        };

        elapsed_ms % (FLASH_MS + dark_ms) < FLASH_MS
    }
}
