//! The infrared module: the robot learns the signals of remote controls, each under a
//! spoken name, and sends one again when it hears the name.
//!
//! This is the part without hardware: turning a captured burst into a signal that can
//! be replayed ([`process`]), the stored form of a learned command ([`Command`]), and
//! the rule against names that sound alike ([`too_similar`]).

mod command;
mod process;

pub use command::{Command, ENCODED_LEN, MAX_COMMANDS, too_similar};
pub use process::{MAX_FRAMES, MAX_SYMBOLS, RAW_MAX_SYMBOLS, RawFrame, Signal, process};

/// One pair of durations in microseconds, as the RMT peripheral of the chip counts
/// them. In a raw capture the pair is one cycle of the carrier; in a signal it is a mark
/// (carrier on) and the space after it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Symbol {
    /// The first duration: the mark.
    pub first_us: u16,
    /// The second duration: the space; 0 ends a frame.
    pub second_us: u16,
}

impl Symbol {
    /// The longest duration a symbol can hold.
    const MAX_US: u32 = 32_767;

    /// A symbol from durations that are cut to what a symbol can hold.
    fn clamped(first_us: u32, second_us: u32) -> Self {
        Self {
            first_us: first_us.min(Self::MAX_US) as u16,
            second_us: second_us.min(Self::MAX_US) as u16,
        }
    }

    /// The symbol as the RMT peripheral sends it: the mark at level 1, the space at
    /// level 0.
    #[must_use]
    pub fn to_word(self) -> u32 {
        u32::from(self.first_us) | 1 << 15 | u32::from(self.second_us) << 16
    }

    /// The durations of a word of the RMT peripheral, whatever its levels.
    #[must_use]
    pub fn from_word(word: u32) -> Self {
        Self {
            first_us: (word & 0x7FFF) as u16,
            second_us: (word >> 16 & 0x7FFF) as u16,
        }
    }
}
