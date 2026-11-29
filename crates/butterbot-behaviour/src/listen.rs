//! What the robot plays when it starts to listen for a voice command: a few sound effects
//! and a spoken prompt, together about two and a half seconds.

/// How long the sound effects and the prompt take together, in milliseconds.
const WINDOW_MS: u32 = 2_500;

/// A spoken prompt and how long it takes to speak, in milliseconds.
const PROMPTS: [(&str, u32); 8] = [
    ("Yes?", 753),
    ("I'm listening", 978),
    ("How can I help?", 1_303),
    ("Another task?", 1_010),
    ("How may I assist?", 1_417),
    ("You have my attention", 1_531),
    ("Awaiting input", 1_144),
    ("State your request", 1_511),
];

/// The first family of sound effects: file and length in milliseconds.
const LASERS_1: [(&str, u32); 8] = [
    ("/spiffs/listen/lasers1/phaseJump1.aac", 384),
    ("/spiffs/listen/lasers1/phaseJump2.aac", 384),
    ("/spiffs/listen/lasers1/phaseJump3.aac", 320),
    ("/spiffs/listen/lasers1/phaseJump4.aac", 256),
    ("/spiffs/listen/lasers1/phaseJump5.aac", 384),
    ("/spiffs/listen/lasers1/phaserDown1.aac", 384),
    ("/spiffs/listen/lasers1/phaserDown2.aac", 320),
    ("/spiffs/listen/lasers1/phaserDown3.aac", 384),
];

/// The second family of sound effects: file and length in milliseconds.
const LASERS_2: [(&str, u32); 9] = [
    ("/spiffs/listen/lasers2/laser1.aac", 384),
    ("/spiffs/listen/lasers2/laser2.aac", 384),
    ("/spiffs/listen/lasers2/laser3.aac", 384),
    ("/spiffs/listen/lasers2/laser4.aac", 384),
    ("/spiffs/listen/lasers2/laser5.aac", 384),
    ("/spiffs/listen/lasers2/laser6.aac", 320),
    ("/spiffs/listen/lasers2/laser7.aac", 384),
    ("/spiffs/listen/lasers2/laser8.aac", 384),
    ("/spiffs/listen/lasers2/laser9.aac", 384),
];

/// The third family of sound effects: file and length in milliseconds.
const ROBOT: [(&str, u32); 4] = [
    ("/spiffs/listen/robot/robot_1.aac", 256),
    ("/spiffs/listen/robot/robot_2.aac", 384),
    ("/spiffs/listen/robot/robot_3.aac", 320),
    ("/spiffs/listen/robot/robot_4.aac", 256),
];

/// The families of sound effects. One intro uses one family.
const FAMILIES: [&[(&str, u32)]; 3] = [&LASERS_1, &LASERS_2, &ROBOT];

/// What the robot plays when it starts to listen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Intro {
    /// The files of the sound effects, in the order to play them.
    pub effects: Vec<&'static str>,
    /// The prompt to speak after them.
    pub prompt: &'static str,
}

/// Puts an intro together. `random` gives the random numbers for the choices.
///
/// The effects come from one family and fill the time the prompt leaves of the window. No
/// effect comes twice before all of its family had their turn.
pub fn intro(mut random: impl FnMut() -> u32) -> Intro {
    let mut choose = |from: usize| random() as usize % from;

    let (prompt, prompt_ms) = PROMPTS[choose(PROMPTS.len())];
    let family = FAMILIES[choose(FAMILIES.len())];
    let budget_ms = WINDOW_MS.saturating_sub(prompt_ms);

    let mut effects = Vec::new();
    let mut waiting: Vec<usize> = Vec::new();
    let mut filled_ms = 0;

    while filled_ms < budget_ms {
        if waiting.is_empty() {
            waiting.extend(0..family.len());
        }

        let (file, length_ms) = family[waiting.remove(choose(waiting.len()))];

        effects.push(file);
        filled_ms += length_ms;
    }

    Intro { effects, prompt }
}

/// How listening went, for the controller (`ListenData::Phase` of the C++ firmware).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Phase {
    /// The robot listens.
    Listening,
    /// The robot heard no command it knows.
    NotUnderstood,
    /// Listening was called off.
    Aborted,
}

impl Phase {
    /// The payload of the message that tells the controller.
    #[must_use]
    pub fn message(self) -> [u8; 1] {
        [self as u8]
    }
}
