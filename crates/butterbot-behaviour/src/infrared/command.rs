//! A learned command: the name the user gave it, as phonemes, and the signal. The
//! stored form is `IRCommand` of the C++ firmware, byte for byte, so that either
//! firmware replays what the other learned.

use super::Symbol;
use super::process::{MAX_SYMBOLS, Signal};

/// How many commands the robot can learn.
pub const MAX_COMMANDS: usize = 10;

/// The room for the name, with its closing zero.
const NAME_LEN: usize = 64;

/// Where the frame begins in the stored form.
const FRAME_AT: usize = NAME_LEN;

/// Where the number of symbols of the frame is.
const FRAME_COUNT_AT: usize = FRAME_AT + MAX_SYMBOLS * 4;

/// Where the number of sends is.
const SEND_COUNT_AT: usize = FRAME_COUNT_AT + 2;

/// Where the period is; one byte of padding lies before it.
const PERIOD_AT: usize = SEND_COUNT_AT + 2;

/// Where the carrier is.
const CARRIER_AT: usize = PERIOD_AT + 4;

/// Where the duty of the carrier is; three bytes of padding follow it.
const DUTY_AT: usize = CARRIER_AT + 4;

/// The size of the stored form, in bytes.
pub const ENCODED_LEN: usize = DUTY_AT + 4;

/// Two names are too much alike when less than this part of the longer one differs.
const TOO_SIMILAR: f32 = 0.25;

/// A learned command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Command {
    /// The name as the speech recognizer heard it, in its phonemes.
    pub name: String,
    /// The signal to send.
    pub signal: Signal,
}

impl Command {
    /// The stored form. A name that is too long is cut; a frame that is too long is cut
    /// as well, but [`super::process`] never makes one.
    #[must_use]
    pub fn encode(&self) -> [u8; ENCODED_LEN] {
        let mut bytes = [0; ENCODED_LEN];
        let name = self.name.as_bytes();
        let name = &name[..name.len().min(NAME_LEN - 1)];
        let frame = &self.signal.frame[..self.signal.frame.len().min(MAX_SYMBOLS)];

        bytes[..name.len()].copy_from_slice(name);

        for (place, symbol) in frame.iter().enumerate() {
            let at = FRAME_AT + place * 4;

            bytes[at..at + 4].copy_from_slice(&symbol.to_word().to_le_bytes());
        }

        let count = u16::try_from(frame.len()).unwrap_or(0);

        bytes[FRAME_COUNT_AT..FRAME_COUNT_AT + 2].copy_from_slice(&count.to_le_bytes());
        bytes[SEND_COUNT_AT] = self.signal.send_count;
        bytes[PERIOD_AT..PERIOD_AT + 4].copy_from_slice(&self.signal.period_us.to_le_bytes());
        bytes[CARRIER_AT..CARRIER_AT + 4].copy_from_slice(&self.signal.carrier_hz.to_le_bytes());
        bytes[DUTY_AT] = self.signal.carrier_duty_percent;

        bytes
    }

    /// Reads the stored form. `None` if the size is wrong, the frame is empty or too
    /// long, or the name is no text.
    #[must_use]
    pub fn decode(bytes: &[u8]) -> Option<Self> {
        let bytes: &[u8; ENCODED_LEN] = bytes.try_into().ok()?;
        let word = |at: usize| {
            u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
        };
        let count = usize::from(u16::from_le_bytes([
            bytes[FRAME_COUNT_AT],
            bytes[FRAME_COUNT_AT + 1],
        ]));

        if count == 0 || count > MAX_SYMBOLS {
            return None;
        }

        let name = &bytes[..NAME_LEN - 1];
        let name = &name[..name
            .iter()
            .position(|&byte| byte == 0)
            .unwrap_or(name.len())];

        Some(Self {
            name: core::str::from_utf8(name).ok()?.to_owned(),
            signal: Signal {
                frame: (0..count)
                    .map(|place| Symbol::from_word(word(FRAME_AT + place * 4)))
                    .collect(),
                send_count: bytes[SEND_COUNT_AT],
                period_us: word(PERIOD_AT),
                carrier_hz: word(CARRIER_AT),
                carrier_duty_percent: bytes[DUTY_AT],
            },
        })
    }
}

/// The number of single-character edits that turn one text into the other.
fn edits(a: &[u8], b: &[u8]) -> usize {
    let mut row: Vec<usize> = (0..=b.len()).collect();

    for (i, &from) in a.iter().enumerate() {
        let mut diagonal = row[0];

        row[0] = i + 1;

        for (j, &to) in b.iter().enumerate() {
            let above = row[j + 1];

            row[j + 1] = if from == to {
                diagonal
            } else {
                1 + diagonal.min(above).min(row[j])
            };
            diagonal = above;
        }
    }

    row[b.len()]
}

/// Whether two names, as phonemes, sound too much alike to tell apart.
#[must_use]
pub fn too_similar(a: &str, b: &str) -> bool {
    let longest = a.len().max(b.len());

    // Names are a few dozen characters, far inside what `f32` holds exactly.
    #[expect(clippy::cast_precision_loss, reason = "see the comment above")]
    let differing = edits(a.as_bytes(), b.as_bytes()) as f32 / longest as f32;

    longest > 0 && differing < TOO_SIMILAR
}
