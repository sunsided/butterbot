//! What the app and the robot tell each other.

use crate::frame::split_fields;
use crate::{FIRMWARE_VERSION, PROTOCOL_VERSION};

/// The kind of a notification, as the robot tells them apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Category {
    /// Anything else.
    Other,
    /// A call that rings right now.
    IncomingCall,
    /// A call nobody answered.
    MissedCall,
    /// A message of a chat or a social network.
    Social,
    /// A calendar entry or a reminder.
    Schedule,
    /// News.
    News,
    /// Something about a place.
    Location,
    /// Music, video or a game.
    Entertainment,
}

impl Category {
    /// The category for the number the app sends. Unknown numbers are [`Category::Other`].
    #[must_use]
    pub fn from_app(number: u32) -> Self {
        match number {
            1 | 2 => Self::Social,
            3 => Self::Schedule,
            4 => Self::MissedCall,
            5 => Self::News,
            6 => Self::Location,
            7 => Self::Entertainment,
            _ => Self::Other,
        }
    }
}

/// A notification on the phone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notification {
    /// Number of the notification; the app uses it to change and remove it.
    pub id: u32,
    /// Its title. For a call: the name of the caller.
    pub title: String,
    /// Its text. For a call: the number of the caller.
    pub message: String,
    /// The app it comes from. Empty for a call.
    pub app: String,
    /// Its kind.
    pub category: Category,
}

/// Whether the phone plays media.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MediaState {
    /// Nothing plays.
    Stopped,
    /// Media plays.
    Playing,
    /// Media is paused.
    Paused,
}

/// What the phone plays.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediaInfo {
    /// Title of the track.
    pub title: String,
    /// Its artist.
    pub artist: String,
    /// Its album.
    pub album: String,
    /// The app that plays it.
    pub app: String,
}

/// What the app tells the robot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Message {
    /// The app introduces itself with the version of the protocol it speaks. Until then
    /// the robot ignores everything else.
    Hello {
        /// Version of the protocol of the app.
        version: String,
    },
    /// The time of the phone.
    Time {
        /// Seconds since 1970, in UTC.
        timestamp: i64,
        /// Offset of the time zone of the phone from UTC, in minutes.
        offset_minutes: i32,
    },
    /// A new notification, or a call that starts to ring.
    NotificationAdded(Notification),
    /// A notification changed.
    NotificationModified(Notification),
    /// The notification with this number is gone.
    NotificationRemoved(u32),
    /// The call with this number stopped ringing.
    CallStopped(u32),
    /// The phone stopped ringing after "find my phone".
    FindPhoneStopped,
    /// Whether the phone plays media.
    MediaState(MediaState),
    /// What the phone plays.
    MediaInfo(MediaInfo),
}

impl Message {
    /// Reads a line of the app. `None` if the command is unknown, a parameter is missing,
    /// or a number is not one.
    ///
    /// The C++ firmware stops with an error on a parameter that should be a number and is
    /// not; here the line is dropped.
    #[must_use]
    pub fn parse(line: &[u8]) -> Option<Self> {
        let fields = split_fields(line);
        let text = |index: usize| {
            fields
                .get(index)
                .map(|field| String::from_utf8_lossy(field).into_owned())
        };
        let id = |index: usize| fields.get(index).and_then(|field| unsigned(field));

        Some(match *fields.first()? {
            b"hello" => Self::Hello { version: text(1)? },
            b"time" => Self::Time {
                timestamp: signed(fields.get(1)?)?,
                offset_minutes: i32::try_from(signed(fields.get(2)?)?).ok()?,
            },
            // notifAdd;<id>;<title>;<content>;<app>;<sender>;<category>;<labelPos>;<labelNeg>
            command @ (b"notifAdd" | b"notifModify") => {
                let minimum = if command == b"notifAdd" { 9 } else { 7 };

                if fields.len() < minimum {
                    return None;
                }

                let category = match fields[6] {
                    [] => 0,
                    number => unsigned(number)?,
                };
                let notification = Notification {
                    id: id(1)?,
                    title: text(2)?,
                    message: text(3)?,
                    app: text(4)?,
                    category: Category::from_app(category),
                };

                if command == b"notifAdd" {
                    Self::NotificationAdded(notification)
                } else {
                    Self::NotificationModified(notification)
                }
            }
            b"notifDel" => Self::NotificationRemoved(id(1)?),
            b"callIncoming" => Self::NotificationAdded(Notification {
                id: id(1)?,
                title: text(2)?,
                message: text(3)?,
                app: String::new(),
                category: Category::IncomingCall,
            }),
            b"callIncomingStop" => Self::CallStopped(id(1)?),
            b"findPhoneStopAck" | b"findPhoneStopNack" => Self::FindPhoneStopped,
            b"mediaState" => Self::MediaState(match id(1)? {
                1 => MediaState::Playing,
                2 => MediaState::Paused,
                _ => MediaState::Stopped,
            }),
            b"mediaInfo" => Self::MediaInfo(MediaInfo {
                title: text(1)?,
                artist: text(2)?,
                album: text(3)?,
                app: text(4)?,
            }),
            _ => return None,
        })
    }
}

/// Reads an unsigned number of the app.
fn unsigned(field: &[u8]) -> Option<u32> {
    core::str::from_utf8(field).ok()?.trim().parse().ok()
}

/// Reads a signed number of the app.
fn signed(field: &[u8]) -> Option<i64> {
    core::str::from_utf8(field).ok()?.trim().parse().ok()
}

/// What the robot tells the app.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Request {
    /// Answer to [`Message::Hello`]: the versions of protocol and firmware.
    Version,
    /// Asks for the time of the phone.
    Time,
    /// Asks for all notifications.
    NotificationList,
    /// Takes the positive action of the notification with this number.
    AcceptNotification(u32),
    /// Takes the negative action of the notification with this number.
    DismissNotification(u32),
    /// Rejects the call with this number.
    RejectCall(u32),
    /// Makes the phone ring, to find it.
    FindPhoneStart,
    /// Stops the ringing.
    FindPhoneStop,
    /// Starts playback.
    MediaPlay,
    /// Pauses playback.
    MediaPause,
    /// Skips to the next track.
    MediaNext,
    /// Goes back to the previous track.
    MediaPrevious,
}

impl Request {
    /// The line to send, with its line feed.
    #[must_use]
    pub fn line(self) -> String {
        match self {
            Self::Version => format!("version;{PROTOCOL_VERSION};{FIRMWARE_VERSION}\n"),
            Self::Time => "time\n".into(),
            Self::NotificationList => "notifList\n".into(),
            Self::AcceptNotification(id) => format!("notifPos;{id}\n"),
            Self::DismissNotification(id) => format!("notifNeg;{id}\n"),
            Self::RejectCall(id) => format!("callReject;{id}\n"),
            Self::FindPhoneStart => "findPhoneStart\n".into(),
            Self::FindPhoneStop => "findPhoneStop\n".into(),
            Self::MediaPlay => "mediaPlay\n".into(),
            Self::MediaPause => "mediaPause\n".into(),
            Self::MediaNext => "mediaNext\n".into(),
            Self::MediaPrevious => "mediaPrev\n".into(),
        }
    }
}
