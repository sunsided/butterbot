//! Turns the phonemes of the speech recognizer into the phones of the speech synthesizer,
//! so the robot can say a name it only ever heard.
//!
//! After `SpeechGen::multinetToCMU` and `SpeechGen::CMUToFlitePhone` of the C++ firmware.
//! That one marks every vowel as unstressed (`ih0`); the synthesizer takes the mark off
//! again, and a phrase without stress marks sounds the same, so this one leaves them out.
//!
//! A phone the synthesizer does not know stops the firmware, so [`phone`] names only
//! phones of its US English set.

/// The phone of the synthesizer for one symbol of the recognizer. `None` for a symbol
/// that is no phoneme, for example the space between two words.
#[must_use]
pub fn phone(symbol: char) -> Option<&'static str> {
    let phone = match symbol {
        'a' => "ae",
        'b' => "ow",
        'c' => "ah",
        'd' => "ey",
        'e' => "ao",
        'f' => "eh",
        'g' => "ih",
        'h' => "hh",
        'i' => "ay",
        'j' => "dh",
        'k' => "er",
        'l' => "ng",
        'm' => "iy",
        'n' => "aa",
        'o' => "uw",
        'p' => "ch",
        'q' => "jh",
        'r' => "zh",
        's' => "sh",
        't' => "aw",
        'u' => "oy",
        'v' => "th",
        'w' => "uh",
        'N' => "n",
        'V' => "v",
        'L' => "l",
        'F' => "f",
        'S' => "s",
        'B' => "b",
        'R' => "r",
        'D' => "d",
        'G' => "g",
        'K' => "k",
        'W' => "w",
        'T' => "t",
        'M' => "m",
        'Z' => "z",
        'P' => "p",
        'Y' => "y",
        _ => return None,
    };

    Some(phone)
}

/// The phones of the synthesizer for a phrase of the recognizer, separated by spaces and
/// with a pause at both ends. Symbols that are no phonemes are left out.
#[must_use]
pub fn spoken(phonemes: &str) -> String {
    let mut phones = String::from("pau");

    for phone in phonemes.chars().filter_map(phone) {
        phones.push(' ');
        phones.push_str(phone);
    }

    phones.push_str(" pau");
    phones
}
