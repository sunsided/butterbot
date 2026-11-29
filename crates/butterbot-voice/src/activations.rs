//! The voice commands of the robot: what can be said and what it starts.
//!
//! Generated from `Scenarios.h` of the C++ firmware (commit e3b8dd5) by way of
//! `tests/fixtures/activations.tsv`; a test keeps the two in step. The phoneme strings were
//! made with the grapheme-to-phoneme tool of esp-sr and must stay as they are.

use crate::fuzzy::Phrase;

/// What a voice command starts. The numbers are those of the C++ firmware, which sends
/// them to the controller.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Scenario {
    /// Read the phone notifications aloud.
    ReadNotifs,
    /// Answer a yes-or-no question like a magic eight ball.
    EightBall,
    /// Tell a fact.
    Fact,
    /// Tell a joke.
    Joke,
    /// Asked to pass the butter.
    PassTheButter,
    /// React to being sworn at.
    Profanity,
    /// Told what its purpose is.
    YouPassButter,
    /// Roll dice; the data is the kind of dice.
    DiceRoll,
    /// Tell the time.
    CurrentTime,
    /// Drive; the data is the direction.
    VoiceControl,
    /// Dance.
    Dance,
    /// Look for a face; the data is the phase (detect or remember).
    FaceDetect,
    /// Forget the remembered face.
    FaceDetectForget,
    /// Learn an infrared command.
    IrTrain,
    /// Forget one infrared command.
    IrForget,
    /// Forget all infrared commands.
    IrForgetAll,
    /// List the learned infrared commands.
    IrList,
    /// Send a learned infrared command.
    IrAction,
    /// Something about the LED module.
    LedModule,
    /// Switch the LED module on.
    LedTurnOn,
    /// Switch the LED module off.
    LedTurnOff,
    /// Make the LED module strobe.
    LedStrobe,
    /// Make the LED module breathe.
    LedBreathe,
    /// Speed the LED effect up.
    LedFaster,
    /// Slow the LED effect down.
    LedSlower,
    /// Report the air quality.
    GasModule,
    /// Report temperature and humidity.
    TempHumModule,
    /// Report temperatures in degrees Celsius.
    TempHumScaleCelsius,
    /// Report temperatures in degrees Fahrenheit.
    TempHumScaleFahrenheit,
    /// Report temperatures in kelvin.
    TempHumScaleKelvin,
    /// Start watching for intruders.
    IntruderDetectionOn,
    /// Stop watching for intruders.
    IntruderDetectionOff,
    /// Switch off.
    Shutdown,
    /// A phone feature was asked for without a phone.
    PhoneNotConnected,
    /// List the phone notifications.
    PhoneListNotifs,
    /// Tell what the phone is playing.
    PhoneWhatsPlaying,
    /// Skip to the next song on the phone.
    PhoneNextSong,
    /// Go back to the previous song on the phone.
    PhonePrevSong,
    /// Start the music on the phone.
    PhonePlayMusic,
    /// Stop the music on the phone.
    PhoneStopMusic,
    /// Name the object in front of the camera.
    WhatsThis,
    /// Set how active the robot is; the data is the level.
    SettingsActivity,
}

/// One way to say a voice command.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Activation {
    /// What the command starts.
    pub scenario: Scenario,
    /// A detail for the scenario, such as the kind of dice; 0 if it has none.
    pub data: u8,
    /// The words to say.
    pub text: &'static str,
    /// The words as phonemes of the speech recognizer.
    pub phonemes: &'static str,
    /// The words that must be heard for a fuzzy match, as phonemes.
    pub fuzzy_core: Option<&'static str>,
    /// The distance below which a fuzzy match is accepted.
    pub fuzzy_threshold: f32,
}

impl Activation {
    /// The command as a phrase for the fuzzy matcher.
    #[must_use]
    pub fn phrase(&self) -> Phrase<'static> {
        Phrase {
            phonemes: self.phonemes,
            core: self.fuzzy_core,
            threshold: self.fuzzy_threshold,
        }
    }
}

/// Shorthand for the rows of [`ACTIVATIONS`].
const fn row(
    scenario: Scenario,
    data: u8,
    text: &'static str,
    phonemes: &'static str,
    fuzzy_core: &'static str,
    fuzzy_threshold: f32,
) -> Activation {
    let fuzzy_core = if fuzzy_core.is_empty() {
        None
    } else {
        Some(fuzzy_core)
    };

    Activation {
        scenario,
        data,
        text,
        phonemes,
        fuzzy_core,
        fuzzy_threshold,
    }
}

/// All voice commands, in the order of the C++ firmware.
#[rustfmt::skip]
pub static ACTIVATIONS: [Activation; 249] = [
    row(Scenario::Fact, 0, "tell me a fact", "TfL Mm c FaKT", "FaKT", 0.3),
    row(Scenario::Fact, 0, "give me a fact", "GgV Mm c FaKT", "FaKT", 0.3),
    row(Scenario::Fact, 0, "i want a fact", "i WnNT c FaKT", "FaKT", 0.3),
    row(Scenario::Fact, 0, "do you know a fact", "Do Yo Nb c FaKT", "FaKT", 0.3),
    row(Scenario::Fact, 0, "tell me something interesting", "TfL Mm ScMvgl gNTRcSTgl", "gNTRcSTgl", 0.2),
    row(Scenario::Fact, 0, "hit me with a fact", "hgT Mm Wgj c FaKT", "FaKT", 0.2),
    row(Scenario::Fact, 0, "drop some knowledge", "DRnP ScM NnLcq", "NnLcq", 0.2),
    row(Scenario::Fact, 0, "blow my mind", "BLb Mi MiND", "BLb MiND", 0.2),
    row(Scenario::Fact, 0, "teach me something new", "Tmp Mm ScMvgl No", "Tmp No", 0.2),
    row(Scenario::Joke, 0, "tell me a joke", "TfL Mm c qbK", "qbK", 0.2),
    row(Scenario::Joke, 0, "make a joke", "MdK c qbK", "qbK", 0.2),
    row(Scenario::Joke, 0, "do you know a joke", "Do Yo Nb c qbK", "qbK", 0.2),
    row(Scenario::Joke, 0, "give me a joke", "GgV Mm c qbK", "qbK", 0.2),
    row(Scenario::Joke, 0, "i want a joke", "i WnNT c qbK", "qbK", 0.2),
    row(Scenario::Joke, 0, "say something funny", "Sd ScMvgl FcNm", "FcNm", 0.2),
    row(Scenario::Joke, 0, "make me laugh", "MdK Mm LaF", "LaF", 0.2),
    row(Scenario::Joke, 0, "crack a joke", "KRaK c qbK", "qbK", 0.2),
    row(Scenario::Joke, 0, "amuse me", "cMYoZ Mm", "cMYoZ", 0.2),
    row(Scenario::Joke, 0, "give me some humor", "GgV Mm ScM hYoMk", "hYoMk", 0.2),
    row(Scenario::PassTheButter, 0, "pass the butter", "PaS jc BcTk", "BcTk", 0.27),
    row(Scenario::PassTheButter, 0, "give me the butter", "GgV Mm jc BcTk", "BcTk", 0.24),
    row(Scenario::PassTheButter, 0, "hand me the butter", "haND Mm jc BcTk", "BcTk", 0.27),
    row(Scenario::PassTheButter, 0, "bring the butter", "BRgl jc BcTk", "BcTk", 0.27),
    row(Scenario::PassTheButter, 0, "i need the butter", "i NmD jc BcTk", "BcTk", 0.27),
    row(Scenario::PassTheButter, 0, "butter please", "BcTk PLmZ", "BcTk", 0.27),
    row(Scenario::PassTheButter, 0, "can you pass the butter", "KaN Yo PaS jc BcTk", "BcTk", 0.27),
    row(Scenario::YouPassButter, 0, "you pass butter", "Yo PaS BcTk", "PaS BcTk", 0.25),
    row(Scenario::Profanity, 0, "you are stupid", "Yo nR SToPcD", "SToPcD", 0.2),
    row(Scenario::Profanity, 0, "you are useless", "Yo nR YoSLcS", "YoSLcS", 0.2),
    row(Scenario::Profanity, 0, "you are dumb", "Yo nR DcM", "DcM", 0.2),
    row(Scenario::Profanity, 0, "you are broken", "Yo nR BRbKcN", "BRbKcN", 0.25),
    row(Scenario::Profanity, 0, "you do not work", "Yo Do NnT WkK", "WkK", 0.2),
    row(Scenario::Profanity, 0, "you are worthless", "Yo nR WkvLcS", "WkvLcS", 0.25),
    row(Scenario::Profanity, 0, "you are bad at this", "Yo nR BaD aT jgS", "BaD", 0.2),
    row(Scenario::Profanity, 0, "you are terrible", "Yo nR TfRcBcL", "TfRcBcL", 0.2),
    row(Scenario::Profanity, 0, "what is wrong with you", "WcT gZ Rel Wgj Yo", "Rel", 0.2),
    row(Scenario::Profanity, 0, "you idiot", "Yo gDmcT", "gDmcT", 0.3),
    row(Scenario::Profanity, 0, "moron", "MeRnN", "MeRnN", 0.2),
    row(Scenario::Profanity, 0, "you failure", "Yo FdLYk", "FdLYk", 0.2),
    row(Scenario::Profanity, 0, "waste of time", "WdST cV TiM", "WdST", 0.27),
    row(Scenario::Profanity, 0, "you are disappointing", "Yo nR DgScPuNTgl", "DgScPuNTgl", 0.2),
    row(Scenario::Profanity, 0, "screw you", "SKRo Yo", "SKRo", 0.2),
    row(Scenario::Profanity, 0, "you suck", "Yo ScK", "ScK", 0.3),
    row(Scenario::Profanity, 0, "you are a piece of junk", "Yo nR c PmS cV qclK", "PmS cV qclK", 0.2),
    row(Scenario::Profanity, 0, "you are garbage", "Yo nR GnRBgq", "GnRBgq", 0.2),
    row(Scenario::Profanity, 0, "you are trash", "Yo nR TRas", "TRas", 0.2),
    row(Scenario::Profanity, 0, "absolute failure", "aBScLoT FdLYk", "FdLYk", 0.2),
    row(Scenario::Profanity, 0, "complete waste", "KcMPLmT WdST", "WdST", 0.2),
    row(Scenario::Profanity, 0, "worthless machine", "WkvLcS McsmN", "WkvLcS", 0.2),
    row(Scenario::Profanity, 0, "stupid robot", "SToPcD RbBnT", "SToPcD", 0.2),
    row(Scenario::Profanity, 0, "stupid machine", "SToPcD McsmN", "SToPcD", 0.2),
    row(Scenario::LedTurnOn, 0, "turn on the lights", "TkN nN jc LiTS", "nN LiTS", 0.25),
    row(Scenario::LedTurnOn, 0, "switch on the lights", "SWgp nN jc LiTS", "nN LiTS", 0.25),
    row(Scenario::LedTurnOn, 0, "power on the lights", "Ptk nN jc LiTS", "nN LiTS", 0.25),
    row(Scenario::LedTurnOn, 0, "enable the lights", "fNdBcL jc LiTS", "fNdBcL LiTS", 0.2),
    row(Scenario::LedTurnOn, 0, "lights on", "LiTS nN", "LiTS nN", 0.2),
    row(Scenario::LedTurnOff, 0, "turn off the lights", "TkN eF jc LiTS", "eF LiTS", 0.2),
    row(Scenario::LedTurnOff, 0, "switch off the lights", "SWgp eF jc LiTS", "eF LiTS", 0.2),
    row(Scenario::LedTurnOff, 0, "power off the lights", "Ptk eF jc LiTS", "eF LiTS", 0.2),
    row(Scenario::LedTurnOff, 0, "disable the lights", "DgSdBcL jc LiTS", "DgSdBcL LiTS", 0.2),
    row(Scenario::LedTurnOff, 0, "lights off", "LiTS eF", "LiTS eF", 0.2),
    row(Scenario::LedStrobe, 0, "light strobe", "LiT STRbB", "STRbB", 0.3),
    row(Scenario::LedStrobe, 0, "Turn on strobe", "TkN nN STRbB", "STRbB", 0.3),
    row(Scenario::LedStrobe, 0, "Enable strobe", "fNdBcL STRbB", "STRbB", 0.3),
    row(Scenario::LedStrobe, 0, "Start strobe", "STnRT STRbB", "STRbB", 0.3),
    row(Scenario::LedStrobe, 0, "light flash", "LiT FLas", "FLas", 0.25),
    row(Scenario::LedBreathe, 0, "light breathe", "LiT BRmj", "BRmj", 0.25),
    row(Scenario::LedBreathe, 0, "Turn on breathing", "TkN nN BRmjgl", "BRmjgl", 0.21),
    row(Scenario::LedBreathe, 0, "Enable breathing", "fNdBcL BRmjgl", "BRmjgl", 0.2),
    row(Scenario::LedBreathe, 0, "Start breathing", "STnRT BRmjgl", "BRmjgl", 0.2),
    row(Scenario::LedBreathe, 0, "lights pulse", "LiTS PcLS", "PcLS", 0.2),
    row(Scenario::LedFaster, 0, "lights faster", "LiTS FaSTk", "FaSTk", 0.3),
    row(Scenario::LedSlower, 0, "lights slower", "LiTS SLbk", "SLbk", 0.2),
    row(Scenario::TempHumModule, 0, "temperature report", "TfMPRcpk RgPeRT", "TfMPRcpk", 0.25),
    row(Scenario::TempHumModule, 0, "humidity report", "hYoMgDcTm RgPeRT", "hYoMgDcTm", 0.3),
    row(Scenario::TempHumModule, 0, "climate report", "KLiMcT RgPeRT", "KLiMcT", 0.3),
    row(Scenario::TempHumModule, 0, "show temperature and humidity", "sb TfMPRcpk cND hYoMgDcTm", "TfMPRcpk hYoMgDcTm", 0.3),
    row(Scenario::TempHumModule, 0, "check temperature", "pfK TfMPRcpk", "TfMPRcpk", 0.25),
    row(Scenario::TempHumModule, 0, "check humidity", "pfK hYoMgDcTm", "hYoMgDcTm", 0.3),
    row(Scenario::TempHumModule, 0, "what is the temperature", "WcT gZ jc TfMPRcpk", "TfMPRcpk", 0.25),
    row(Scenario::TempHumModule, 0, "what is the humidity", "WcT gZ jc hYoMgDcTm", "hYoMgDcTm", 0.3),
    row(Scenario::TempHumModule, 0, "climate status", "KLiMcT STaTcS", "KLiMcT", 0.3),
    row(Scenario::TempHumScaleCelsius, 0, "switch to celsius", "SWgp To SfLSmcS", "SfLSmcS", 0.3),
    row(Scenario::TempHumScaleCelsius, 0, "set celsius", "SfT SfLSmcS", "SfLSmcS", 0.3),
    row(Scenario::TempHumScaleCelsius, 0, "use celsius", "YoZ SfLSmcS", "SfLSmcS", 0.3),
    row(Scenario::TempHumScaleCelsius, 0, "change to celsius", "pdNq To SfLSmcS", "SfLSmcS", 0.3),
    row(Scenario::TempHumScaleCelsius, 0, "celsius mode", "SfLSmcS MbD", "SfLSmcS", 0.3),
    row(Scenario::TempHumScaleFahrenheit, 0, "switch to fahrenheit", "SWgp To FfRcNhiT", "FfRcNhiT", 0.2),
    row(Scenario::TempHumScaleFahrenheit, 0, "set fahrenheit", "SfT FfRcNhiT", "FfRcNhiT", 0.2),
    row(Scenario::TempHumScaleFahrenheit, 0, "use fahrenheit", "YoZ FfRcNhiT", "FfRcNhiT", 0.2),
    row(Scenario::TempHumScaleFahrenheit, 0, "change to fahrenheit", "pdNq To FfRcNhiT", "FfRcNhiT", 0.2),
    row(Scenario::TempHumScaleFahrenheit, 0, "fahrenheit mode", "FfRcNhiT MbD", "FfRcNhiT", 0.2),
    row(Scenario::TempHumScaleKelvin, 0, "switch to kelvin", "SWgp To KfLVcN", "KfLVcN", 0.3),
    row(Scenario::TempHumScaleKelvin, 0, "set kelvin", "SfT KfLVcN", "KfLVcN", 0.3),
    row(Scenario::TempHumScaleKelvin, 0, "use kelvin", "YoZ KfLVcN", "KfLVcN", 0.3),
    row(Scenario::TempHumScaleKelvin, 0, "change to kelvin", "pdNq To KfLVcN", "KfLVcN", 0.3),
    row(Scenario::TempHumScaleKelvin, 0, "kelvin mode", "KfLVcN MbD", "KfLVcN", 0.3),
    row(Scenario::DiceRoll, 0, "roll a dice", "RbL c DiS", "DiS", 0.1),
    row(Scenario::DiceRoll, 1, "roll a d four", "RbL c Dm FeR", "FeR", 0.25),
    row(Scenario::DiceRoll, 2, "roll a d six", "RbL c Dm SgKS", "SgKS", 0.3),
    row(Scenario::DiceRoll, 3, "roll a d eight", "RbL c Dm dT", "dT", 0.1),
    row(Scenario::DiceRoll, 4, "roll a d ten", "RbL c Dm TfN", "TfN", 0.2),
    row(Scenario::DiceRoll, 5, "roll a d twelve", "RbL c Dm TWfLV", "TWfLV", 0.2),
    row(Scenario::DiceRoll, 6, "roll a d twenty", "RbL c Dm TWfNTm", "TWfNTm", 0.2),
    row(Scenario::DiceRoll, 6, "roll a d twenty", "RbL c Dm TWfNm", "TWfNm", 0.2),
    row(Scenario::DiceRoll, 7, "roll a d one hundred", "RbL c Dm WcN hcNDRcD", "WcN hcNDRcD", 0.2),
    row(Scenario::DiceRoll, 0, "roll dice", "RbL DiS", "DiS", 0.27),
    row(Scenario::DiceRoll, 0, "roll the dice", "RbL jc DiS", "DiS", 0.27),
    row(Scenario::DiceRoll, 0, "i want to roll dice", "i WnNT To RbL DiS", "DiS", 0.13),
    row(Scenario::DiceRoll, 0, "dice roll", "DiS RbL", "DiS", 0.21),
    row(Scenario::GasModule, 0, "get air quality", "GfT fR KWnLcTm", "KWnLcTm", 0.2),
    row(Scenario::GasModule, 0, "check air quality", "pfK fR KWnLcTm", "KWnLcTm", 0.2),
    row(Scenario::GasModule, 0, "air quality status", "fR KWnLcTm STaTcS", "KWnLcTm", 0.2),
    row(Scenario::GasModule, 0, "what is the air quality", "WcT gZ jc fR KWnLcTm", "KWnLcTm", 0.2),
    row(Scenario::IntruderDetectionOn, 0, "enable intruder detection", "fNdBcL gNTRoDk DgTfKscN", "fNdBcL gNTRoDk", 0.35),
    row(Scenario::IntruderDetectionOn, 0, "motion sensor on", "MbscN SfNSk nN", "MbscN SfNSk nN", 0.35),
    row(Scenario::IntruderDetectionOn, 0, "turn on intruder detection", "TkN nN gNTRoDk DgTfKscN", "nN gNTRoDk", 0.35),
    row(Scenario::IntruderDetectionOff, 0, "disable intruder detection", "DgSdBcL gNTRoDk DgTfKscN", "DgSdBcL gNTRoDk", 0.35),
    row(Scenario::IntruderDetectionOff, 0, "motion sensor off", "MbscN SfNSk eF", "MbscN SfNSk eF", 0.35),
    row(Scenario::IntruderDetectionOff, 0, "turn off intruder detection", "TkN eF gNTRoDk DgTfKscN", "eF gNTRoDk", 0.35),
    row(Scenario::EightBall, 0, "i need advice", "i NmD cDViS", "cDViS", 0.3),
    row(Scenario::EightBall, 0, "give me advice", "GgV Mm cDViS", "cDViS", 0.15),
    row(Scenario::EightBall, 0, "any advice", "fNm cDViS", "cDViS", 0.2),
    row(Scenario::EightBall, 0, "help me decide", "hfLP Mm DgSiD", "DgSiD", 0.3),
    row(Scenario::EightBall, 0, "what do you think", "WcT Do Yo vglK", "vglK", 0.2),
    row(Scenario::EightBall, 0, "i need guidance", "i NmD GiDcNS", "GiDcNS", 0.3),
    row(Scenario::EightBall, 0, "can you help me", "KaN Yo hfLP Mm", "hfLP Mm", 0.2),
    row(Scenario::EightBall, 0, "help me out", "hfLP Mm tT", "hfLP Mm tT", 0.2),
    row(Scenario::EightBall, 0, "tell me what to do", "TfL Mm WcT To Do", "WcT To Do", 0.2),
    row(Scenario::EightBall, 0, "show me the way", "sb Mm jc Wd", "jc Wd", 0.2),
    row(Scenario::CurrentTime, 0, "what time is it", "WcT TiM gZ gT", "TiM", 0.15),
    row(Scenario::CurrentTime, 0, "tell me the time", "TfL Mm jc TiM", "TiM", 0.2),
    row(Scenario::CurrentTime, 0, "current time", "KkcNT TiM", "TiM", 0.2),
    row(Scenario::CurrentTime, 0, "give me the time", "GgV Mm jc TiM", "TiM", 0.15),
    row(Scenario::CurrentTime, 0, "time now", "TiM Nt", "TiM", 0.2),
    row(Scenario::CurrentTime, 0, "do you know the time", "Do Yo Nb jc TiM", "TiM", 0.2),
    row(Scenario::CurrentTime, 0, "what is the current time", "WcT gZ jc KkcNT TiM", "TiM", 0.2),
    row(Scenario::WhatsThis, 0, "what is this", "WcT gZ jgS", "jgS", 0.2),
    row(Scenario::WhatsThis, 0, "what's this", "WcTS jgS", "jgS", 0.2),
    row(Scenario::WhatsThis, 0, "what do you see", "WcT Do Yo Sm", "Sm", 0.2),
    row(Scenario::WhatsThis, 0, "what is in front of you", "WcT gZ gN FRcNT cV Yo", "FRcNT", 0.2),
    row(Scenario::WhatsThis, 0, "what's in front of you", "WcTS gN FRcNT cV Yo", "FRcNT", 0.2),
    row(Scenario::Shutdown, 0, "shut down", "scT DtN", "scT DtN", 0.2),
    row(Scenario::Shutdown, 0, "deactivate", "DmaKTgVdT", "DmaKTgVdT", 0.2),
    row(Scenario::Shutdown, 0, "shut yourself down", "scT YkSfLF DtN", "scT DtN", 0.2),
    row(Scenario::Shutdown, 0, "power down", "Ptk DtN", "Ptk DtN", 0.2),
    row(Scenario::Shutdown, 0, "turn yourself off", "TkN YkSfLF eF", "YkSfLF eF", 0.2),
    row(Scenario::Shutdown, 0, "battery off", "BaTkm eF", "BaTkm eF", 0.2),
    row(Scenario::IrTrain, 0, "learn new infrared command", "LkN No gNFRkfD KcMaND", "LkN gNFRkfD", 0.2),
    row(Scenario::IrTrain, 0, "train infrared command", "TRdN gNFRkfD KcMaND", "TRdN gNFRkfD", 0.25),
    row(Scenario::IrTrain, 0, "record infrared signal", "RgKeRD gNFRkfD SgGNcL", "RgKeRD gNFRkfD", 0.28),
    row(Scenario::IrTrain, 0, "add new infrared action", "aD No gNFRkfD aKscN", "aD gNFRkfD", 0.25),
    row(Scenario::IrList, 0, "list infrared commands", "LgST gNFRkfD KcMaNDS", "LgST gNFRkfD", 0.27),
    row(Scenario::IrList, 0, "what infrared commands do you know", "WcT gNFRkfD KcMaNDS Do Yo Nb", "gNFRkfD KcMaNDS", 0.3),
    row(Scenario::IrForget, 0, "forget infrared", "FkGfT gNFRkfD", "FkGfT gNFRkfD", 0.3),
    row(Scenario::IrForget, 0, "remove infrared", "RmMoV gNFRkfD", "RmMoV gNFRkfD", 0.2),
    row(Scenario::IrForget, 0, "delete infrared", "DgLmT gNFRkfD", "DgLmT gNFRkfD", 0.2),
    row(Scenario::IrForgetAll, 0, "forget all infrared", "FkGfT eL gNFRkfD", "FkGfT eL gNFRkfD", 0.25),
    row(Scenario::IrForgetAll, 0, "delete all infrared", "DgLmT eL gNFRkfD", "DgLmT eL gNFRkfD", 0.25),
    row(Scenario::IrForgetAll, 0, "clear all infrared", "KLgR eL gNFRkfD", "KLgR eL gNFRkfD", 0.2),
    row(Scenario::PhoneListNotifs, 0, "list notifications", "LgST NbTcFcKdscNZ", "NbTcFcKdscNZ", 0.2),
    row(Scenario::PhoneListNotifs, 0, "show notifications", "sb NbTcFcKdscNZ", "NbTcFcKdscNZ", 0.2),
    row(Scenario::PhoneListNotifs, 0, "what notifications do i have", "WcT NbTcFcKdscNZ Do i haV", "NbTcFcKdscNZ", 0.2),
    row(Scenario::PhoneListNotifs, 0, "read my notifications", "RmD Mi NbTcFcKdscNZ", "NbTcFcKdscNZ", 0.2),
    row(Scenario::PhoneListNotifs, 0, "check notifications", "pfK NbTcFcKdscNZ", "NbTcFcKdscNZ", 0.3),
    row(Scenario::PhoneListNotifs, 0, "do i have notifications", "Do i haV NbTcFcKdscNZ", "NbTcFcKdscNZ", 0.2),
    row(Scenario::PhoneListNotifs, 0, "tell me my notifications", "TfL Mm Mi NbTcFcKdscNZ", "NbTcFcKdscNZ", 0.23),
    row(Scenario::PhoneWhatsPlaying, 0, "what is playing", "WcT gZ PLdgl", "PLdgl", 0.2),
    row(Scenario::PhoneWhatsPlaying, 0, "what song is playing", "WcT Sel gZ PLdgl", "PLdgl", 0.2),
    row(Scenario::PhoneWhatsPlaying, 0, "what is this song", "WcT gZ jgS Sel", "Sel", 0.2),
    row(Scenario::PhoneWhatsPlaying, 0, "current song", "KkcNT Sel", "Sel", 0.25),
    row(Scenario::PhoneWhatsPlaying, 0, "what music is playing", "WcT MYoZgK gZ PLdgl", "MYoZgK PLdgl", 0.2),
    row(Scenario::PhoneWhatsPlaying, 0, "tell me what is playing", "TfL Mm WcT gZ PLdgl", "PLdgl", 0.2),
    row(Scenario::PhoneWhatsPlaying, 0, "what is playing right now", "WcT gZ PLdgl RiT Nt", "PLdgl", 0.2),
    row(Scenario::PhoneNextSong, 0, "next song", "NfKST Sel", "NfKST", 0.2),
    row(Scenario::PhoneNextSong, 0, "skip song", "SKgP Sel", "SKgP", 0.2),
    row(Scenario::PhoneNextSong, 0, "play next", "PLd NfKST", "NfKST", 0.3),
    row(Scenario::PhoneNextSong, 0, "next track", "NfKST TRaK", "NfKST", 0.2),
    row(Scenario::PhonePrevSong, 0, "previous song", "PRmVmcS Sel", "PRmVmcS", 0.2),
    row(Scenario::PhonePrevSong, 0, "play previous", "PLd PRmVmcS", "PRmVmcS", 0.2),
    row(Scenario::PhonePrevSong, 0, "previous track", "PRmVmcS TRaK", "PRmVmcS", 0.2),
    row(Scenario::PhonePlayMusic, 0, "play music", "PLd MYoZgK", "PLd MYoZgK", 0.2),
    row(Scenario::PhonePlayMusic, 0, "start music", "STnRT MYoZgK", "STnRT MYoZgK", 0.2),
    row(Scenario::PhonePlayMusic, 0, "start playback", "STnRT PLdBaK", "STnRT PLdBaK", 0.2),
    row(Scenario::PhonePlayMusic, 0, "resume music", "RgZoM MYoZgK", "RgZoM MYoZgK", 0.2),
    row(Scenario::PhoneStopMusic, 0, "stop music", "STnP MYoZgK", "STnP MYoZgK", 0.2),
    row(Scenario::PhoneStopMusic, 0, "pause music", "PeZ MYoZgK", "PeZ MYoZgK", 0.2),
    row(Scenario::PhoneStopMusic, 0, "stop playback", "STnP PLdBaK", "STnP PLdBaK", 0.2),
    row(Scenario::PhoneStopMusic, 0, "pause playback", "PeZ PLdBaK", "PeZ PLdBaK", 0.2),
    row(Scenario::VoiceControl, 0, "move forward", "MoV FeRWkD", "FeRWkD", 0.2),
    row(Scenario::VoiceControl, 0, "go forward", "Gb FeRWkD", "FeRWkD", 0.2),
    row(Scenario::VoiceControl, 0, "drive forward", "DRiV FeRWkD", "FeRWkD", 0.2),
    row(Scenario::VoiceControl, 1, "move backward", "MoV BaKWkD", "BaKWkD", 0.24),
    row(Scenario::VoiceControl, 1, "go backward", "Gb BaKWkD", "BaKWkD", 0.2),
    row(Scenario::VoiceControl, 1, "drive backward", "DRiV BaKWkD", "BaKWkD", 0.23),
    row(Scenario::VoiceControl, 4, "turn around", "TkN ktND", "ktND", 0.2),
    row(Scenario::VoiceControl, 4, "turn 180", "TkN WcN dTm", "WcN dTm", 0.2),
    row(Scenario::VoiceControl, 4, "rotate 180", "RbTdT WcN dTm", "WcN dTm", 0.2),
    row(Scenario::VoiceControl, 4, "spin around", "SPgN ktND", "ktND", 0.2),
    row(Scenario::VoiceControl, 2, "turn left", "TkN LfFT", "LfFT", 0.25),
    row(Scenario::VoiceControl, 2, "go left", "Gb LfFT", "LfFT", 0.21),
    row(Scenario::VoiceControl, 2, "rotate left", "RbTdT LfFT", "LfFT", 0.21),
    row(Scenario::VoiceControl, 3, "turn right", "TkN RiT", "RiT", 0.21),
    row(Scenario::VoiceControl, 3, "go right", "Gb RiT", "RiT", 0.21),
    row(Scenario::VoiceControl, 3, "rotate right", "RbTdT RiT", "RiT", 0.21),
    row(Scenario::FaceDetect, 0, "who is this", "ho gZ jgS", "ho", 0.15),
    row(Scenario::FaceDetect, 0, "who is that", "ho gZ jaT", "ho", 0.15),
    row(Scenario::FaceDetect, 0, "who do you see", "ho Do Yo Sm", "ho Sm", 0.25),
    row(Scenario::FaceDetect, 0, "identify this person", "iDfNTcFi jgS PkScN", "iDfNTcFi PkScN", 0.2),
    row(Scenario::FaceDetect, 0, "identify face", "iDfNTcFi FdS", "iDfNTcFi FdS", 0.2),
    row(Scenario::FaceDetect, 0, "do you know this person", "Do Yo Nb jgS PkScN", "PkScN", 0.25),
    row(Scenario::FaceDetect, 0, "recognize this person", "RfKcGNiZ jgS PkScN", "RfKcGNiZ PkScN", 0.25),
    row(Scenario::FaceDetect, 0, "who is in front of you", "ho gZ gN FRcNT cV Yo", "FRcNT", 0.2),
    row(Scenario::FaceDetect, 1, "remember this face", "RgMfMBk jgS FdS", "RgMfMBk FdS", 0.2),
    row(Scenario::FaceDetect, 1, "learn this face", "LkN jgS FdS", "LkN FdS", 0.2),
    row(Scenario::FaceDetect, 1, "save this face", "SdV jgS FdS", "SdV FdS", 0.2),
    row(Scenario::FaceDetect, 1, "set as owner", "SfT aZ bNk", "SfT bNk", 0.2),
    row(Scenario::FaceDetect, 1, "this is my face", "jgS gZ Mi FdS", "jgS FdS", 0.2),
    row(Scenario::FaceDetect, 1, "recognize me as owner", "RfKcGNiZ Mm aZ bNk", "RfKcGNiZ bNk", 0.2),
    row(Scenario::FaceDetect, 1, "register this face", "RfqgSTk jgS FdS", "RfqgSTk FdS", 0.23),
    row(Scenario::FaceDetect, 1, "make me the owner", "MdK Mm jc bNk", "MdK bNk", 0.2),
    row(Scenario::FaceDetectForget, 2, "forget owner", "FkGfT bNk", "FkGfT bNk", 0.3),
    row(Scenario::FaceDetectForget, 2, "remove owner", "RmMoV bNk", "RmMoV bNk", 0.2),
    row(Scenario::FaceDetectForget, 2, "delete owner", "DgLmT bNk", "DgLmT bNk", 0.2),
    row(Scenario::FaceDetectForget, 2, "forget creator", "FkGfT KRmdTk", "FkGfT KRmdTk", 0.3),
    row(Scenario::FaceDetectForget, 2, "remove creator", "RmMoV KRmdTk", "RmMoV KRmdTk", 0.3),
    row(Scenario::FaceDetectForget, 2, "delete creator", "DgLmT KRmdTk", "DgLmT KRmdTk", 0.2),
    row(Scenario::FaceDetectForget, 2, "clear saved face", "KLgR SdVD FdS", "KLgR FdS", 0.2),
    row(Scenario::FaceDetectForget, 2, "remove stored face", "RmMoV STeRD FdS", "RmMoV FdS", 0.2),
    row(Scenario::FaceDetectForget, 2, "forget my face", "FkGfT Mi FdS", "FkGfT FdS", 0.21),
    row(Scenario::FaceDetectForget, 2, "delete saved owner", "DgLmT SdVD bNk", "DgLmT bNk", 0.2),
    row(Scenario::Dance, 0, "show me your moves", "sb Mm YeR MoVZ", "MoVZ", 0.3),
    row(Scenario::Dance, 0, "do a dance", "Do c DaNS", "DaNS", 0.2),
    row(Scenario::Dance, 0, "move it, move it", "MoV gT MoV gT", "MoV", 0.2),
    row(Scenario::Dance, 0, "i want to see you dance", "i WnNT To Sm Yo DaNS", "DaNS", 0.2),
    row(Scenario::Dance, 0, "get your groove on", "GfT YeR GRoV nN", "GRoV", 0.2),
    row(Scenario::Dance, 0, "bust a move", "BcST c MoV", "BcST MoV", 0.2),
    row(Scenario::Dance, 0, "show me what you got", "sb Mm WcT Yo GnT", "", 0.22),
    row(Scenario::SettingsActivity, 0, "activity mode", "aKTgVcTm MbD", "aKTgVcTm MbD", 0.2),
    row(Scenario::SettingsActivity, 0, "idle activity", "iDcL aKTgVcTm", "iDcL aKTgVcTm", 0.2),
    row(Scenario::SettingsActivity, 1, "activity off", "aKTgVcTm eF", "aKTgVcTm eF", 0.2),
    row(Scenario::SettingsActivity, 2, "activity chill", "aKTgVcTm pgL", "aKTgVcTm pgL", 0.2),
    row(Scenario::SettingsActivity, 3, "activity active", "aKTgVcTm aKTgV", "aKTgVcTm aKTgV", 0.2),
    row(Scenario::SettingsActivity, 4, "activity hyper", "aKTgVcTm hiPk", "aKTgVcTm hiPk", 0.2),
    row(Scenario::SettingsActivity, 2, "be chill", "Bm pgL", "Bm pgL", 0.2),
    row(Scenario::SettingsActivity, 3, "be active", "Bm aKTgV", "Bm aKTgV", 0.2),
    row(Scenario::SettingsActivity, 4, "be hyper", "Bm hiPk", "Bm hiPk", 0.2),
    row(Scenario::SettingsActivity, 2, "calm down", "KnM DtN", "KnM DtN", 0.2),
    row(Scenario::SettingsActivity, 4, "go crazy", "Gb KRdZm", "KRdZm", 0.2),
];
