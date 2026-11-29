//! Rolling dice: the words the robot understands as a number of dice and as a kind of dice,
//! the roll, and the messages to the controller.

use butterbot_voice::fuzzy::Phrase;

/// The distance below which a word is accepted, unless the word has its own.
pub const THRESHOLD: f32 = 0.2;

/// A word of [`COUNTS`] or [`KINDS`]: what to say, and how the recognizer knows it.
#[derive(Debug, Clone, Copy)]
pub struct Word<T> {
    /// The words to say.
    pub text: &'static str,
    /// The words for the fuzzy matcher.
    pub phrase: Phrase<'static>,
    /// What the words mean.
    pub meaning: T,
}

/// Shorthand for a row of [`COUNTS`] and [`KINDS`].
#[must_use]
pub const fn word<T>(
    text: &'static str,
    phonemes: &'static str,
    core: &'static str,
    threshold: f32,
    meaning: T,
) -> Word<T> {
    Word {
        text,
        phrase: Phrase {
            phonemes,
            core: Some(core),
            threshold,
        },
        meaning,
    }
}

/// How many dice to roll, as words.
pub const COUNTS: [Word<u8>; 14] = [
    word("one", "WcN", "WcN", THRESHOLD, 1),
    word("two", "To", "To", THRESHOLD, 2),
    word("three", "vRm", "vRm", THRESHOLD, 3),
    word("four", "FeR", "FeR", THRESHOLD, 4),
    word("five", "FiV", "FiV", THRESHOLD, 5),
    word("six", "SgKS", "SgKS", THRESHOLD, 6),
    word("seven", "SfVcN", "SfVcN", THRESHOLD, 7),
    word("eight", "dT", "dT", THRESHOLD, 8),
    word("nine", "NiN", "NiN", THRESHOLD, 9),
    word("ten", "TfN", "TfN", 0.34, 10),
    word("eleven", "gLfVcN", "gLfVcN", THRESHOLD, 11),
    word("twelve", "TWfLV", "TWfLV", THRESHOLD, 12),
    word("thirteen", "vkTmN", "vkTmN", THRESHOLD, 13),
    word("one hundred", "WcN hcNDRcD", "WcN hcNDRcD", THRESHOLD, 100),
];

/// Which dice to roll, as words. "Twenty" is there twice: once as it is often said,
/// "twenny".
pub const KINDS: [Word<Kind>; 24] = [
    word("d four", "Dm FeR", "FeR", THRESHOLD, Kind::D4),
    word("d six", "Dm SgKS", "SgKS", THRESHOLD, Kind::D6),
    word("d eight", "Dm dT", "dT", THRESHOLD, Kind::D8),
    word("d ten", "Dm TfN", "TfN", THRESHOLD, Kind::D10),
    word("d twelve", "Dm TWfLV", "TWfLV", THRESHOLD, Kind::D12),
    word("d twenty", "Dm TWfNTm", "TWfNTm", 0.3, Kind::D20),
    word("d twenty", "Dm TWfNm", "TWfNm", 0.3, Kind::D20),
    word(
        "d one hundred",
        "Dm WcN hcNDRcD",
        "WcN hcNDRcD",
        THRESHOLD,
        Kind::D100,
    ),
    word("four sided", "FeR SiDcD", "FeR", THRESHOLD, Kind::D4),
    word("six sided", "SgKS SiDcD", "SgKS", THRESHOLD, Kind::D6),
    word("eight sided", "dT SiDcD", "dT", THRESHOLD, Kind::D8),
    word("ten sided", "TfN SiDcD", "TfN", THRESHOLD, Kind::D10),
    word("twelve sided", "TWfLV SiDcD", "TWfLV", THRESHOLD, Kind::D12),
    word("twenty sided", "TWfNTm SiDcD", "TWfNTm", 0.3, Kind::D20),
    word("twenty sided", "TWfNm SiDcD", "TWfNm", 0.3, Kind::D20),
    word(
        "one hundred sided",
        "WcN hcNDRcD SiDcD",
        "WcN hcNDRcD",
        THRESHOLD,
        Kind::D100,
    ),
    word("four", "FeR", "FeR", THRESHOLD, Kind::D4),
    word("six", "SgKS", "SgKS", THRESHOLD, Kind::D6),
    word("eight", "dT", "dT", THRESHOLD, Kind::D8),
    word("ten", "TfN", "TfN", 0.34, Kind::D10),
    word("twelve", "TWfLV", "TWfLV", 0.3, Kind::D12),
    word("twenty", "TWfNTm", "TWfNTm", 0.3, Kind::D20),
    word("twenty", "TWfNm", "TWfNm", 0.3, Kind::D20),
    word(
        "one hundred",
        "WcN hcNDRcD",
        "WcN hcNDRcD",
        THRESHOLD,
        Kind::D100,
    ),
];

/// The sounds of rolling dice; the robot plays one of them.
pub const ROLL_SOUNDS: [&str; 5] = [
    "/spiffs/dice/roll_1.aac",
    "/spiffs/dice/roll_2.aac",
    "/spiffs/dice/roll_3.aac",
    "/spiffs/dice/roll_4.aac",
    "/spiffs/dice/roll_5.aac",
];

/// A kind of dice, in the numbering of the messages to the controller
/// (`DiceRollData::DiceType` of the C++ firmware).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Kind {
    /// Four sides.
    D4,
    /// Six sides.
    D6,
    /// Eight sides.
    D8,
    /// Ten sides.
    D10,
    /// Twelve sides.
    D12,
    /// Twenty sides.
    D20,
    /// A hundred sides.
    D100,
}

impl Kind {
    /// All kinds, smallest first.
    const ALL: [Self; 7] = [
        Self::D4,
        Self::D6,
        Self::D8,
        Self::D10,
        Self::D12,
        Self::D20,
        Self::D100,
    ];

    /// The kind a command names in its detail (`DiceScenarioData` of the C++ firmware): 1
    /// for four sides up to 7 for a hundred. `None` for 0, a command that names no kind,
    /// and for anything else.
    #[must_use]
    pub fn from_detail(detail: u8) -> Option<Self> {
        Self::ALL.get(usize::from(detail).checked_sub(1)?).copied()
    }

    /// The number of sides.
    #[must_use]
    pub fn sides(self) -> u8 {
        match self {
            Self::D4 => 4,
            Self::D6 => 6,
            Self::D8 => 8,
            Self::D10 => 10,
            Self::D12 => 12,
            Self::D20 => 20,
            Self::D100 => 100,
        }
    }
}

/// Where the routine is, for the controller (`DiceRollData::Phase` of the C++ firmware).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Phase {
    /// The robot asks how many dice.
    AskCount,
    /// The robot asks which dice.
    AskKind,
    /// The dice roll.
    Rolling,
    /// The dice have fallen.
    Result,
}

/// The number the messages use for "no kind of dice yet".
const NO_KIND: u8 = 7;

/// The payload of a message to the controller, in the layout of `DiceRollData`: phase,
/// kind, count, one byte of padding, and the result with the low byte first.
#[must_use]
pub fn message(phase: Phase, kind: Option<Kind>, count: u8, result: u16) -> [u8; 6] {
    let [low, high] = result.to_le_bytes();

    [
        phase as u8,
        kind.map_or(NO_KIND, |kind| kind as u8),
        count,
        0,
        low,
        high,
    ]
}

/// Rolls `count` dice of a kind and adds them up. `random` gives the random numbers.
pub fn roll(count: u8, kind: Kind, mut random: impl FnMut() -> u32) -> u16 {
    let sides = u32::from(kind.sides());

    (0..count).fold(0, |total: u16, _| {
        // At most 100 a roll, and at most 255 rolls: the total fits.
        total + u16::try_from(random() % sides + 1).unwrap_or(0)
    })
}
