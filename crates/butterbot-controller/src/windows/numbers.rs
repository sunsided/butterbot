//! The windows that show numbers and names: dice, the time, the climate, notifications,
//! music and what the robot sees.

use super::{Part, Window, picture, pictured, shown, text};
use butterbot_phrases::Phrase;

/// A row of a picture and a short text beside it.
fn labelled(name: &'static str, value: impl Into<String>) -> Part {
    Part::Row(vec![picture(name), Part::Text(value.into())])
}

/// The sides of a die by its number in the messages; `None` for a die without pictures
/// (the one with a hundred sides) and for no die.
fn sides(kind: u8) -> Option<u16> {
    [4, 6, 8, 10, 12, 20].get(usize::from(kind)).copied()
}

/// The window of rolling dice. The details are the phase, the kind of die, how many, a
/// byte of padding and the result in two bytes, low first.
pub(super) fn dice(details: &[u8]) -> Window {
    let title = "Dice Roll";
    let &[phase, kind, count, _, low, high, ..] = details else {
        return text(title, "");
    };
    let result = u16::from_le_bytes([low, high]);
    let below = |sentence: &str, part: Part| Window {
        title,
        parts: vec![Part::Text(sentence.into()), part],
    };

    match phase {
        0 => below("Roll count, please", picture("dice-number.bin")),
        1 => below("Destiny format, please", picture("dice-all.bin")),
        2 => below("Destiny in progress", picture("roll")),
        _ => {
            let sentence = "The dice have spoken";

            // One die shows its face; the die with two digits has them in its file name.
            match sides(kind) {
                Some(sides) if count == 1 && (1..=sides).contains(&result) => {
                    let name = if sides < 10 {
                        format!("d{sides}-{result}.bin")
                    } else {
                        format!("d{sides}-{result:02}.bin")
                    };

                    below(sentence, Part::Picture(name))
                }
                _ => {
                    let die =
                        sides(kind).map_or_else(|| "d100".into(), |sides| format!("d{sides}"));

                    Window {
                        title,
                        parts: vec![
                            Part::Text(sentence.into()),
                            Part::Text(format!("{count} x {die}")),
                            Part::Text(result.to_string()),
                        ],
                    }
                }
            }
        }
    }
}

/// The window of the time. The details are whether the clock is set, padding to four
/// bytes, and a `struct tm` of the robot: seconds, minutes and hours of four bytes each.
///
/// The C++ firmware shows five past nine as `9:5`; here it is `9:05`.
pub(super) fn time(details: &[u8]) -> Window {
    let title = "Current Time";
    let number = |at: usize| {
        details
            .get(at..at + 4)
            .and_then(|bytes| bytes.try_into().ok())
            .map(i32::from_le_bytes)
    };

    match (details.first(), number(8), number(12)) {
        (Some(1), Some(minute), Some(hour)) => Window {
            title,
            parts: vec![
                Part::Clock(format!("{hour}:{minute:02}")),
                Part::Text("Present moment report!".into()),
            ],
        },
        _ => pictured(title, "time-no.bin", "Time is fake"),
    }
}

/// The window of temperature and humidity. The details are the wording, whether the
/// module is missing, the temperature in two bytes, low first, the humidity in percent
/// and the scale of the temperature.
pub(super) fn climate(details: &[u8]) -> Window {
    let title = "Temp Hum Module";
    let &[_, 0, low, high, humidity, scale, ..] = details else {
        return text(title, "Temp module missing!");
    };
    let temperature = i16::from_le_bytes([low, high]);
    let unit = ["C", "F", "K"].get(usize::from(scale)).unwrap_or(&"");

    Window {
        title,
        parts: vec![
            labelled("humidity.bin", format!("{humidity}%")),
            labelled("temperature.bin", format!("{temperature}{unit}")),
        ],
    }
}

/// The window of choosing the scale of the temperature: the three scales, the chosen one
/// lit. The details are the wording and the scale.
pub(super) fn scale(details: &[u8]) -> Window {
    let chosen = details.get(1).copied();
    let lit = |scale: u8, on: &'static str, off: &'static str| {
        picture(if chosen == Some(scale) { on } else { off })
    };

    Window {
        title: "Temp Hum Scale",
        parts: vec![
            Part::Row(vec![
                lit(0, "Temp-C-1.bin", "Temp-C-0.bin"),
                lit(1, "Temp-F-1.bin", "Temp-F-0.bin"),
                lit(2, "Temp-K-1.bin", "Temp-K-0.bin"),
            ]),
            Part::Text("Pick your flavor!".into()),
        ],
    }
}

/// The window of reading the notifications of the phone. The details are the phase, the
/// wording, how many there are and how many are left. It never shows their text.
pub(super) fn notifications(details: &[u8]) -> Window {
    let title = "Notifications";
    let number = |at: usize| details.get(at).copied().unwrap_or_default().to_string();
    let counted = |count: String, sentence: &str| Window {
        title,
        parts: vec![
            labelled("notif-general.bin", count),
            Part::Text(sentence.into()),
        ],
    };

    match details.first().copied().unwrap_or_default() {
        0 => pictured(title, "no-notif.bin", "Absolutely nothing new"),
        1 | 2 => counted(number(2), "Loading social anxiety"),
        3 | 4 => counted(number(3), "Reading..."),
        _ => pictured(title, "notif.bin", "All caught up"),
    }
}

/// Takes a text with its length in front from the details; empty if they end early.
fn field<'a>(details: &mut &'a [u8]) -> String {
    let Some((&length, rest)) = details.split_first() else {
        return String::new();
    };
    let (text, rest): (&'a [u8], _) = rest.split_at(usize::from(length).min(rest.len()));

    *details = rest;
    String::from_utf8_lossy(text).into_owned()
}

/// The window of what the phone plays. The details are the wording, then title, artist
/// and album, each with its length in front.
pub(super) fn playing(details: &[u8]) -> Window {
    let title = "Now Playing";
    let mut rest = details.get(1..).unwrap_or_default();
    let song = field(&mut rest);
    let artist = field(&mut rest);
    let album = field(&mut rest);

    if song.is_empty() {
        return pictured(title, "music-no.bin", "Only the void hums");
    }

    let mut parts = vec![Part::Text("Earworm detected".into())];
    let fields = [
        ("music-song.bin", song),
        ("music-artist.bin", artist),
        ("music-album.bin", album),
    ];

    for (name, value) in fields {
        if !value.is_empty() {
            parts.push(Part::Row(vec![picture(name), Part::Marquee(value)]));
        }
    }

    Window { title, parts }
}

/// The name of a kind of object by its number.
fn object(class: u8) -> &'static str {
    [
        "backpack",
        "bottle",
        "controller",
        "keyboard",
        "lamp",
        "laptop",
        "mug",
        "notebook",
        "phone",
        "plant",
    ]
    .get(usize::from(class))
    .unwrap_or(&"something")
}

/// The window of what the robot sees when asked. The details are a phrase in two bytes,
/// which the count overrules, the wording, how many objects, and the kinds of two.
pub(super) fn objects(details: &[u8]) -> Window {
    let title = "What's this?";
    let &[_, _, wording, count, first, second, ..] = details else {
        return text(title, "");
    };

    let sentence = match count {
        0 => shown(Phrase::WhatsThisNone, wording).to_owned(),
        // Every gap names the one object.
        1 => shown(Phrase::WhatsThisOne, wording).replace("%s", object(first)),
        _ => shown(Phrase::WhatsThisTwo, wording)
            .replacen("%s", object(first), 1)
            .replacen("%s", object(second), 1),
    };

    text(title, sentence)
}
