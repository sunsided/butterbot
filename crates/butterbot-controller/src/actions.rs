//! The list of things the controller can ask the robot to do, opened with a press on the
//! joystick: `ScenarioNameMap` of the C++ firmware.

//!
//! On screen the list starts with an entry for the settings; [`Menu`] counts it as
//! number 0 and moves through the list with the keys of the joystick.

use crate::keys::{Key, Keys};
use butterbot_protocol::{Command, Drive, Scenario};
use butterbot_voice::activations::ACTIVATIONS;

/// One entry of the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entry {
    /// The text on the screen.
    pub name: &'static str,
    /// What the robot carries out.
    scenario: Scenario,
    /// The detail of the scenario: which die, which direction and so on; 0 if it has none.
    detail: u8,
}

impl Entry {
    /// What to say to the robot for this entry, all ways joined with a backslash: the
    /// second line of the entry on screen.
    #[must_use]
    pub fn phrases(self) -> String {
        let mut texts: Vec<&str> = ACTIVATIONS
            .iter()
            .filter(|activation| {
                activation.scenario == self.scenario && activation.data == self.detail
            })
            .map(|activation| activation.text)
            .collect();

        // Some repeat with other phonemes ("roll a d twenty").
        texts.dedup();
        texts.join(" \\ ")
    }

    /// The command that asks the robot for this entry.
    #[must_use]
    pub fn command(self) -> Command {
        Command::Scenario(self.scenario, self.detail)
    }
}

/// Shorthand for an entry of [`ENTRIES`].
const fn entry(name: &'static str, scenario: Scenario, detail: u8) -> Entry {
    Entry {
        name,
        scenario,
        detail,
    }
}

/// The list in the order of the screen.
pub const ENTRIES: [Entry; 53] = [
    entry("Fact", Scenario::Fact, 0),
    entry("Joke", Scenario::Joke, 0),
    entry("Pass The Butter", Scenario::PassTheButter, 0),
    entry("You Pass The Butter", Scenario::YouPassButter, 0),
    entry("LED Turn On", Scenario::LedTurnOn, 0),
    entry("LED Turn Off", Scenario::LedTurnOff, 0),
    entry("LED Strobe", Scenario::LedStrobe, 0),
    entry("LED Breathe", Scenario::LedBreathe, 0),
    entry("LED Faster", Scenario::LedFaster, 0),
    entry("LED Slower", Scenario::LedSlower, 0),
    entry("Climate Module", Scenario::TempHumModule, 0),
    entry("Climate Scale Celsius", Scenario::TempHumScaleCelsius, 0),
    entry(
        "Climate Scale Fahrenheit",
        Scenario::TempHumScaleFahrenheit,
        0,
    ),
    entry("Climate Scale Kelvin", Scenario::TempHumScaleKelvin, 0),
    entry("Dice Roll", Scenario::DiceRoll, 0),
    entry("Roll a D4", Scenario::DiceRoll, 1),
    entry("Roll a D6", Scenario::DiceRoll, 2),
    entry("Roll a D8", Scenario::DiceRoll, 3),
    entry("Roll a D10", Scenario::DiceRoll, 4),
    entry("Roll a D12", Scenario::DiceRoll, 5),
    entry("Roll a D20", Scenario::DiceRoll, 6),
    entry("Roll a D100", Scenario::DiceRoll, 7),
    entry("Gas Module", Scenario::GasModule, 0),
    entry("Intruder Detection ON", Scenario::IntruderDetectionOn, 0),
    entry("Intruder Detection OFF", Scenario::IntruderDetectionOff, 0),
    entry("Eight Ball", Scenario::EightBall, 0),
    entry("Current Time", Scenario::CurrentTime, 0),
    entry("What is This?", Scenario::WhatsThis, 0),
    entry("Shutdown", Scenario::Shutdown, 0),
    entry("IR train", Scenario::IrTrain, 0),
    entry("IR list", Scenario::IrList, 0),
    entry("IR forget", Scenario::IrForget, 0),
    entry("IR forget all", Scenario::IrForgetAll, 0),
    entry("Phone List Notifications", Scenario::PhoneListNotifs, 0),
    entry("Phone What is Playing?", Scenario::PhoneWhatsPlaying, 0),
    entry("Phone Next Song", Scenario::PhoneNextSong, 0),
    entry("Phone Previous Song", Scenario::PhonePrevSong, 0),
    entry("Phone Play Music", Scenario::PhonePlayMusic, 0),
    entry("Phone Stop Music", Scenario::PhoneStopMusic, 0),
    entry("Go Forward", Scenario::VoiceControl, 0),
    entry("Go Backward", Scenario::VoiceControl, 1),
    entry("Turn Left", Scenario::VoiceControl, 2),
    entry("Turn Right", Scenario::VoiceControl, 3),
    entry("Turn Around", Scenario::VoiceControl, 4),
    entry("Who is this?", Scenario::FaceDetect, 0),
    entry("Remember this face", Scenario::FaceDetect, 1),
    entry("Forget Owner", Scenario::FaceDetectForget, 2),
    entry("Dance", Scenario::Dance, 0),
    entry("Activity Mode", Scenario::SettingsActivity, 0),
    entry("Activity Off", Scenario::SettingsActivity, 1),
    entry("Activity Chill", Scenario::SettingsActivity, 2),
    entry("Activity Active", Scenario::SettingsActivity, 3),
    entry("Activity Hyper", Scenario::SettingsActivity, 4),
];

/// What was chosen in the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    /// The settings, the first entry on screen.
    Settings,
    /// Something for the robot to do.
    Entry(Entry),
}

/// Moves through the list on screen with the joystick.
#[derive(Debug, Clone)]
pub struct Menu {
    /// The entry in focus; 0 is the settings, the others are [`ENTRIES`] from 1.
    index: usize,
    /// The joystick as keys.
    keys: Keys,
}

impl Menu {
    /// The number of entries on screen.
    pub const LEN: usize = ENTRIES.len() + 1;

    /// A list with this entry in focus, or the last one if there is no such entry.
    #[must_use]
    pub fn new(index: usize) -> Self {
        Self {
            index: index.min(Self::LEN - 1),
            keys: Keys::default(),
        }
    }

    /// The entry in focus.
    #[must_use]
    pub fn index(&self) -> usize {
        self.index
    }

    /// What the entry in focus stands for.
    #[must_use]
    pub fn choice(&self) -> Choice {
        match self.index.checked_sub(1) {
            Some(entry) => Choice::Entry(ENTRIES[entry]),
            None => Choice::Settings,
        }
    }

    /// Takes the position of the joystick at the time `now_ms`. Returns the entry that
    /// is in focus now, if that changed.
    ///
    /// A push up or down moves by one entry, around the ends; held, the list moves on by
    /// itself. A joystick pushed sideways moves nothing.
    pub fn steer(&mut self, position: Drive, now_ms: u32) -> Option<usize> {
        self.index = match self.keys.read(position, now_ms)? {
            Key::Up => (self.index + Self::LEN - 1) % Self::LEN,
            Key::Down => (self.index + 1) % Self::LEN,
            Key::Left | Key::Right => return None,
        };

        Some(self.index)
    }
}
