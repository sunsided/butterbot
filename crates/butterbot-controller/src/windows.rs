//! What the window for a report of the robot shows: its title, and below it pictures and
//! sentences. The windows in `Components/HomeWindows` of the C++ firmware, as a table.
//!
//! The robot sends numbers; the sentences come from the copy of its phrases that the
//! controller has.

mod numbers;

use butterbot_phrases::Phrase;
use butterbot_protocol::{Action, Idle, Message, Scenario};

/// A piece of the content of a window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Part {
    /// A picture of the theme by its file name, for example `fall.bin`.
    Picture(String),
    /// A moving picture of the theme by the name of its folder, for example `dance`.
    Movie(&'static str),
    /// A sentence.
    Text(String),
    /// A text that may be longer than the window is wide, such as the title of a song.
    Marquee(String),
    /// The time of day, in large digits.
    Clock(String),
    /// Parts side by side. A text in a row is as wide as it needs to be.
    Row(Vec<Part>),
}

/// What a window shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Window {
    /// The text in the title bar.
    pub title: &'static str,
    /// The content, from top to bottom.
    pub parts: Vec<Part>,
}

/// A window with a sentence.
fn text(title: &'static str, sentence: impl Into<String>) -> Window {
    Window {
        title,
        parts: vec![Part::Text(sentence.into())],
    }
}

/// A window with a picture above a sentence. A name without a dot is the folder of a
/// moving picture.
fn pictured(title: &'static str, name: &'static str, sentence: impl Into<String>) -> Window {
    Window {
        title,
        parts: vec![picture(name), Part::Text(sentence.into())],
    }
}

/// A picture of the theme by its name. A name without a dot is the folder of a moving
/// picture.
fn picture(name: &'static str) -> Part {
    if name.contains('.') {
        Part::Picture(name.into())
    } else {
        Part::Movie(name)
    }
}

/// A window with a picture only.
fn wordless(title: &'static str, name: &'static str) -> Window {
    Window {
        title,
        parts: vec![picture(name)],
    }
}

/// The hint for everything that looks for a face.
const FACE_HINT: &str = "Keep face 0.5M from camera";

/// The window about a module that was plugged in or pulled. The details are the wording,
/// the kind of module and whether it was plugged in.
fn module(details: &[u8]) -> Window {
    let title = "Module Change";

    if details.get(2).is_none_or(|&inserted| inserted == 0) {
        return pictured(title, "module-unplugged.bin", "Lost a limb");
    }

    match details[1] {
        1 => pictured(title, "module-temp.bin", "Weather brain plugged!"),
        2 => pictured(title, "module-led.bin", "Light powers gained!"),
        3 => pictured(title, "module-intruder.bin", "Motion paranoia activated!"),
        4 => pictured(title, "module-gas.bin", "Air sniffer attached!"),
        5 => pictured(title, "module-ir.bin", "IR powers acquired!"),
        6 => pictured(title, "module-perf.bin", "Tinkering mode unlocked!"),
        _ => pictured(title, "module-unplugged.bin", "Unknown module detected!"),
    }
}

/// The window of looking for the face of the owner, by its state.
fn face(state: u8) -> Window {
    let title = "Face Detection";

    match state {
        0 => {
            let mut scanning = pictured(title, "face-scan", "Analyzing flesh geometry");

            scanning.parts.push(Part::Text(FACE_HINT.into()));
            scanning
        }
        1 => pictured(
            title,
            "face-prepoznavanje.bin",
            "It's you! Master of Butter!",
        ),
        2 => pictured(title, "face-neprepoznavanje.bin", "You are not my real dad"),
        3 => pictured(title, "face-nevidi.bin", "Nothing but void"),
        4 => pictured(title, "face-nesprema.bin", "Error: Emotional conflict"),
        _ => pictured(title, "face-novivlasnik", "Attachment forming rapidly"),
    }
}

/// The window of learning a remote control. The details are the state, the wording and
/// whether the module is missing.
fn infrared_training(details: &[u8]) -> Window {
    let title = "IR_train";

    if let [_, wording, missing, ..] = *details
        && missing != 0
    {
        return pictured(
            title,
            "module-unplugged.bin",
            shown(Phrase::IRModuleMissing, wording),
        );
    }

    match details.first().copied().unwrap_or_default() {
        0 => pictured(title, "ir-not-saved.bin", "New info denied"),
        1 => pictured(title, "ir-scan", "Laser eyes engaged"),
        2 => pictured(title, "ir-scanned.bin", "IR success, baby!"),
        3 => wordless(title, "listening.bin"),
        _ => pictured(title, "ir-saved.bin", "New power unlocked"),
    }
}

/// The text the controller shows for a wording of a phrase; empty if there is none.
fn shown(phrase: Phrase, wording: u8) -> &'static str {
    phrase
        .outputs()
        .get(usize::from(wording))
        .map_or("", |output| output.shown())
}

/// The text the robot speaks for a wording of a phrase; empty if there is none.
fn spoken(phrase: Phrase, wording: u8) -> &'static str {
    phrase
        .outputs()
        .get(usize::from(wording))
        .map_or("", |output| output.spoken)
}

/// The window of a command to the light module: its picture and sentence, or the
/// complaint that the module is missing. The details are the wording and whether the
/// module is missing.
fn light(
    title: &'static str,
    picture: &'static str,
    sentence: &'static str,
    details: &[u8],
) -> Window {
    match *details {
        [wording, 1, ..] => pictured(
            title,
            "module-unplugged.bin",
            shown(Phrase::LEDModuleMissingPhrases, wording),
        ),
        _ => pictured(title, picture, sentence),
    }
}

/// The window about the air. The details are the wording, whether the module is missing
/// and whether the air is good.
fn gas(details: &[u8]) -> Window {
    let (picture, phrase) = match *details {
        [_, missing, ..] if missing != 0 => ("module-unplugged.bin", Phrase::GasModuleMissing),
        [_, _, ok, ..] if ok != 0 => ("air-good.bin", Phrase::AirQualityOK),
        _ => ("air-bad.bin", Phrase::AirQualityBad),
    };
    let wording = details.first().copied().unwrap_or_default();

    pictured("Gas Module", picture, shown(phrase, wording))
}

/// The window about switching the alarm on or off: a sentence above a picture. The details
/// are the wording and whether the module is missing.
fn alarm(armed: bool, details: &[u8]) -> Window {
    let missing = details.get(1).is_some_and(|&missing| missing != 0);
    let (sentence, picture) = match (missing, armed) {
        (true, _) => ("Intruder detection module missing", "module-unplugged.bin"),
        (false, true) => ("Intruder detection activated", "intruder-yes.bin"),
        (false, false) => ("Intruder detection deactivated", "intruder-no.bin"),
    };

    Window {
        title: "Intruder Detection",
        parts: vec![Part::Text(sentence.into()), self::picture(picture)],
    }
}

/// Whether the window of an action takes the details of a later report of the same
/// action; the other windows stay as they are (`onData` of the C++ windows).
#[must_use]
pub fn follows_updates(action: Action) -> bool {
    matches!(
        action,
        Action::Listen
            | Action::Idle(
                Idle::Person
                    | Idle::ModuleChange
                    | Idle::Gas
                    | Idle::Intruder
                    | Idle::PhoneConnect
                    | Idle::SettingsChange
            )
            | Action::Scenario(
                Scenario::GasModule
                    | Scenario::EightBall
                    | Scenario::FaceDetect
                    | Scenario::FaceDetectForget
                    | Scenario::IrTrain
                    | Scenario::IrForget
                    | Scenario::IrForgetAll
                    | Scenario::IrList
                    | Scenario::IrAction
                    | Scenario::DiceRoll
                    | Scenario::CurrentTime
                    | Scenario::PhoneListNotifs
                    | Scenario::PhoneWhatsPlaying
                    | Scenario::VoiceControl
                    | Scenario::SettingsActivity
            )
    )
}

/// The window of a command to the infrared module other than learning, by its state.
fn infrared(scenario: Scenario, state: u8) -> Window {
    match (scenario, state) {
        (Scenario::IrForget, 0) => wordless("IR_forget", "listening.bin"),
        (Scenario::IrForget, 1) => pictured("IR_forget", "ir-unknown.bin", "IR confusion"),
        (Scenario::IrForget, 2) => pictured("IR_forget", "ir-delete", "Memory purged"),
        (Scenario::IrForget, _) => pictured("IR_forget", "ir-no-actions.bin", "Nothing to forget"),
        (Scenario::IrForgetAll, 0) => pictured("IR Forget All", "ir-delete", "Memory purged"),
        (Scenario::IrForgetAll, _) => {
            pictured("IR Forget All", "ir-no-actions.bin", "Nothing to forget")
        }
        (Scenario::IrList, 0) => {
            pictured("IR_list", "ir-no-actions.bin", "Blank slate, smooth brain")
        }
        (Scenario::IrList, _) => pictured("IR_list", "ir-list", "Behold my IR powers"),
        _ => pictured("IR_action", "ir-play.bin", "Light magic activated"),
    }
}

/// The window for a report of the robot. `None` for a report that has no window.
///
/// `random` picks the sentence where the controller chooses one itself.
#[must_use]
pub fn describe(message: &Message, random: u32) -> Option<Window> {
    let details = message.payload.as_slice();
    let first = details.first().copied().unwrap_or_default();

    Some(match message.action {
        Action::Rc(_) => return None,
        Action::Listen => match first {
            0 => pictured("Listen", "listening.bin", "Listening... reluctantly"),
            1 => pictured("Listen", "listening-notunder.bin", "Try... human language?"),
            _ => pictured("Listen", "mute.bin", "Silent... but resentful"),
        },
        Action::Idle(idle) => describe_idle(idle, details, random)?,
        Action::Scenario(scenario) => describe_scenario(scenario, details)?,
    })
}

/// The window for something the robot does on its own.
fn describe_idle(idle: Idle, details: &[u8], random: u32) -> Option<Window> {
    let first = details.first().copied().unwrap_or_default();
    let second = details.get(1).copied().unwrap_or_default();

    Some(match idle {
        Idle::None | Idle::PhoneNotif | Idle::BatteryLevel | Idle::ShutUp | Idle::SettingsSync => {
            return None;
        }
        Idle::Ramble => text("Ramble", shown(Phrase::Ramble, first)),
        Idle::Wander => {
            let wordings = Phrase::Ramble.outputs();
            let pick = wordings.get(random as usize % wordings.len().max(1));

            text("Wander", pick.map_or("", |output| output.shown()))
        }
        Idle::Person if second != 0 => pictured(
            "Person",
            "face-prepoznavanje.bin",
            shown(Phrase::PersonOwnerGreeting, first),
        ),
        Idle::Person => pictured(
            "Person",
            "face-neprepoznavanje.bin",
            shown(Phrase::PersonStrangerGreeting, first),
        ),
        // The details are the level and the wording.
        Idle::Poke => {
            let phrase = [Phrase::PokeLvl1, Phrase::PokeLvl2, Phrase::PokeLvl3]
                .get(usize::from(first))
                .copied()?;

            text("Poke", shown(phrase, second))
        }
        // Whatever the phase.
        Idle::Summon => pictured("Summon", "face-scan", FACE_HINT),
        Idle::Fall => pictured("Fall", "fall.bin", "My dignity... slipping"),
        Idle::UpsideDown => pictured("Upside Down", "upside-down.bin", "Wrong way, human"),
        Idle::PickUp => pictured("Pick Up", "pick-up.bin", "Unhand me, mortal"),
        Idle::Shake => pictured("Shake", "shake", "Blender mode??? Nooooooo"),
        Idle::ModuleChange => module(details),
        Idle::Gas => gas(details),
        // The sentence comes first here.
        Idle::Intruder => {
            let (sentence, picture) = if second != 0 {
                ("Suspicious lifeform spotted!", "intruder-yes.bin")
            } else {
                ("Zone clear!", "intruder-no.bin")
            };

            Window {
                title: "Intruder Detection",
                parts: vec![Part::Text(sentence.into()), self::picture(picture)],
            }
        }
        // These three show what the robot says, not the shorter text for the display.
        Idle::BatteryLow => pictured(
            "Battery Low",
            "battery-low.bin",
            spoken(Phrase::BatteryLow, first),
        ),
        Idle::Charging => pictured(
            "Charging",
            "battery-charging.bin",
            spoken(Phrase::BatteryCharging, first),
        ),
        Idle::ChargingFull => pictured(
            "Charged",
            "battery-full.bin",
            spoken(Phrase::BatteryChargingFull, first),
        ),
        Idle::PhoneConnect if second != 0 => {
            pictured("Phone", "phone.bin", "Phone link established")
        }
        Idle::PhoneConnect => pictured("Phone", "no-phone.bin", "Phone? What phone?"),
        Idle::Observe => text("Observation", referenced(details)),
        Idle::GasConfigureStart => text(
            "Gas Config Start",
            shown(Phrase::GasModuleFirstInsert, first),
        ),
        Idle::GasConfigureEnd => text(
            "Gas Config End",
            shown(Phrase::GasCalibrationFinished, first),
        ),
        Idle::CantMove if first == 0 => {
            pictured("Can't Move", "battery-charging.bin", "Can't Move. Charging")
        }
        Idle::CantMove => pictured("Can't Move", "fall.bin", "Can't Move. Unstable"),
        Idle::SettingsChange => text("Settings", referenced(details)),
    })
}

/// The sentence for details that name a phrase by its number (two bytes, low first) and a
/// wording; empty if there is no such phrase.
fn referenced(details: &[u8]) -> &'static str {
    match *details {
        [low, high, wording, ..] => Phrase::ALL
            .get(usize::from(u16::from_le_bytes([low, high])))
            .map_or("", |&phrase| shown(phrase, wording)),
        _ => "",
    }
}

/// The window for a scenario.
fn describe_scenario(scenario: Scenario, details: &[u8]) -> Option<Window> {
    let first = details.first().copied().unwrap_or_default();

    Some(match scenario {
        Scenario::ReadNotifs => return None,
        // The details are the phase and the wording of the answer.
        Scenario::EightBall => match first {
            0 => wordless("Eight Ball", "listening.bin"),
            1 => pictured("Eight Ball", "8-ball-thinking", "Consulting the void"),
            _ => text(
                "Eight Ball",
                shown(
                    Phrase::EightBall,
                    details.get(1).copied().unwrap_or_default(),
                ),
            ),
        },
        Scenario::Fact => text("Fact", shown(Phrase::Fact, first)),
        Scenario::Joke => text("Joke", shown(Phrase::Joke, first)),
        Scenario::PassTheButter => text("Pass The Butter", shown(Phrase::PassTheButter, first)),
        Scenario::Profanity => text("Profanity", shown(Phrase::Profanity, first)),
        Scenario::YouPassButter => text("You Pass Butter", shown(Phrase::YouPassButter, first)),
        Scenario::DiceRoll => numbers::dice(details),
        Scenario::CurrentTime => numbers::time(details),
        Scenario::VoiceControl => match first {
            0 => pictured("Voice Control", "arrow-up.bin", "Onward, butter soldier"),
            1 => pictured("Voice Control", "arrow-down.bin", "Backwards like my life"),
            2 => pictured("Voice Control", "arrow-left.bin", "Leftward wobble"),
            3 => pictured("Voice Control", "arrow-right.bin", "Right turn... probably"),
            _ => pictured("Voice Control", "arrow-180.bin", "Dramatic U turn"),
        },
        Scenario::Dance => pictured("Dance", "dance", "Rhythm.exe unleashed"),
        Scenario::FaceDetect => face(first),
        Scenario::FaceDetectForget if first == 0 => {
            pictured("Face Forget", "face-nemaspremljeno.bin", "Forget... What?")
        }
        Scenario::FaceDetectForget => {
            pictured("Face Forget", "face-izbrisano.bin", "Void where love was")
        }
        Scenario::IrTrain => infrared_training(details),
        Scenario::IrForget | Scenario::IrForgetAll | Scenario::IrList | Scenario::IrAction => {
            infrared(scenario, first)
        }
        Scenario::LedModule => light(
            "LED Module",
            "module-led.bin",
            "Light powers gained!",
            details,
        ),
        Scenario::LedTurnOn => light(
            "LED Turn On",
            "led-on.bin",
            "Activated. Fear my shine",
            details,
        ),
        Scenario::LedTurnOff => light(
            "LED Turn Off",
            "led-off.bin",
            "Lightless. Loveless.",
            details,
        ),
        Scenario::LedStrobe => light(
            "LED Strobe",
            "led-strobing",
            "Warning: rave imminent",
            details,
        ),
        Scenario::LedBreathe => light(
            "LED Breathe",
            "led-breath",
            "Serenity protocol active",
            details,
        ),
        Scenario::LedFaster => light("LED Faster", "led-faster", "Fast and luminous", details),
        Scenario::LedSlower => light("LED Slower", "led-slower", "Taking it slow, bro", details),
        Scenario::GasModule => gas(details),
        Scenario::TempHumModule => numbers::climate(details),
        Scenario::TempHumScaleCelsius
        | Scenario::TempHumScaleFahrenheit
        | Scenario::TempHumScaleKelvin => numbers::scale(details),
        Scenario::IntruderDetectionOn => alarm(true, details),
        Scenario::IntruderDetectionOff => alarm(false, details),
        // The details are the wording and the reason: 1 for an empty battery.
        Scenario::Shutdown if details.get(1) == Some(&1) => {
            pictured("Shutdown", "battery-low.bin", "Shutting down")
        }
        Scenario::Shutdown => pictured("Shutdown", "led-off.bin", "Shutting down"),
        Scenario::PhoneNotConnected => pictured("Phone", "no-phone.bin", "Phone? What phone?"),
        Scenario::PhoneListNotifs => numbers::notifications(details),
        Scenario::PhoneWhatsPlaying => numbers::playing(details),
        Scenario::PhoneNextSong => {
            pictured("Music", "music-forward.bin", "Next track, same sadness")
        }
        Scenario::PhonePrevSong => pictured("Music", "music-back.bin", "This sounds familiar"),
        Scenario::PhonePlayMusic => pictured("Music", "music-play.bin", "Resuming the noise"),
        Scenario::PhoneStopMusic => pictured("Music", "music-pause.bin", "Silence, finally"),
        Scenario::WhatsThis => numbers::objects(details),
        Scenario::SettingsActivity => text("Settings", referenced(details)),
    })
}
