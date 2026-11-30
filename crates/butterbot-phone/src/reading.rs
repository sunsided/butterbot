//! How the robot reads notifications aloud and says what plays, and what it tells the
//! controller about it. After `ListNotificationsRoutine` and `WhatsPlayingRoutine` of the
//! C++ firmware.

use crate::message::{Category, MediaInfo, Notification};

/// After how many notifications the robot asks whether to go on.
pub const ASK_EVERY: usize = 5;

/// The words that answer the question whether to go on, with their phonemes for the
/// speech recognizer: first "yes", then "no".
pub const YES_NO: [(&str, &str); 2] = [("yes", "YfS"), ("no", "Nb")];

/// Apps the robot names when it reads a message of a person.
const KNOWN_SOCIAL_APPS: [&str; 8] = [
    "WhatsApp",
    "Messenger",
    "Viber",
    "Instagram",
    "iMessage",
    "Snapchat",
    "TikTok",
    "Messages",
];

/// Titles of a missed call that do not name the caller.
const GENERIC_CALL_TITLES: [&str; 3] = ["Missed call", "Missed Call", "Voicemail"];

/// Longest text of one field in the message about what plays, in bytes.
const MAX_FIELD: usize = 64;

/// Where the robot is while it reads notifications, for the controller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// There are no notifications.
    None = 0,
    /// It says how many there are.
    Count = 1,
    /// It reads one.
    Reading = 3,
    /// It asks whether to go on.
    AskContinue = 4,
    /// It is done.
    Done = 5,
}

impl Step {
    /// The message to the controller: the step, the number of the wording, how many
    /// notifications there are, and how many are left.
    #[must_use]
    pub fn message(self, wording: u8, count: usize, remaining: usize) -> [u8; 4] {
        let byte = |number: usize| u8::try_from(number).unwrap_or(u8::MAX);

        [self as u8, wording, byte(count), byte(remaining)]
    }
}

/// The notifications worth reading, in their order: no calls that ring, none without a
/// text (the summary of a group, or only a badge), and none twice.
#[must_use]
pub fn worth_reading<'a>(
    notifications: impl IntoIterator<Item = &'a Notification>,
) -> Vec<&'a Notification> {
    let mut chosen: Vec<&Notification> = Vec::new();

    for candidate in notifications {
        let is_call = candidate.category == Category::MissedCall;
        let skipped = candidate.category == Category::IncomingCall
            || (candidate.message.is_empty() && !is_call);
        let twice = chosen.iter().any(|kept| {
            kept.app == candidate.app
                && kept.title == candidate.title
                && kept.message == candidate.message
        });

        if !skipped && !twice {
            chosen.push(candidate);
        }
    }

    chosen
}

/// How the robot says how many notifications there are.
#[must_use]
pub fn count(count: usize) -> String {
    if count == 1 {
        "You have 1 notification.".into()
    } else {
        format!("You have {count} notifications.")
    }
}

/// How the robot reads a notification.
#[must_use]
pub fn spoken(notification: &Notification) -> String {
    let Notification {
        title,
        message,
        app,
        ..
    } = notification;

    match notification.category {
        Category::MissedCall => format!("Missed call from {}", caller(title, message)),
        Category::News => format!("News from {app}: {message}"),
        Category::Schedule => format!("Reminder: {message}"),
        Category::Social if KNOWN_SOCIAL_APPS.contains(&app.as_str()) => {
            format!("{title} on {app} says: {message}")
        }
        Category::Social => format!("{title} says: {message}"),
        _ => format!("App {app} says: {message}"),
    }
}

/// Who called: the title if it names somebody, else the text, else nobody known.
fn caller<'a>(title: &'a str, message: &'a str) -> &'a str {
    if !title.is_empty() && !GENERIC_CALL_TITLES.contains(&title) {
        title
    } else if !message.is_empty() {
        message
    } else {
        "an unknown number"
    }
}

/// How the robot says what plays.
#[must_use]
pub fn playing(media: &MediaInfo) -> String {
    format!("{} by {}", media.title, media.artist)
}

/// The message to the controller about what plays: the number of the wording, then
/// title, artist and album, each as its length and at most 64 bytes of it.
#[must_use]
pub fn playing_message(wording: u8, media: &MediaInfo) -> Vec<u8> {
    let mut message = vec![wording];

    for field in [&media.title, &media.artist, &media.album] {
        let bytes = &field.as_bytes()[..field.len().min(MAX_FIELD)];

        // MAX_FIELD fits a byte.
        message.push(u8::try_from(bytes.len()).unwrap_or(u8::MAX));
        message.extend_from_slice(bytes);
    }

    message
}
