//! What the robot knows of the phone: whether the app is there, its notifications, and
//! what it plays. After `Phone` and `Android` of the C++ firmware.
//!
//! Left out, because nothing in the firmware of the robot uses it: answering and
//! rejecting notifications and calls, and "find my phone".

use crate::PROTOCOL_VERSION;
use crate::frame::Framer;
use crate::message::{MediaInfo, MediaState, Message, Notification, Request};
use std::collections::VecDeque;

/// How many notifications the robot keeps; the oldest goes when one more comes.
pub const MAX_NOTIFICATIONS: usize = 20;

/// What the robot has to do after bytes of the app. Carries no text of the phone, so it
/// may be logged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    /// Send this to the app.
    Send(Request),
    /// The app introduced itself: the phone is there now.
    Connected,
    /// The phone told its time.
    Time {
        /// Seconds since 1970, in UTC.
        timestamp: i64,
        /// Offset of the time zone of the phone from UTC, in minutes.
        offset_minutes: i32,
    },
}

/// The phone, as far as the app told the robot about it.
pub struct Phone {
    /// Cuts the bytes of the app into lines.
    framer: Framer,
    /// Whether the app introduced itself with the right version of the protocol.
    connected: bool,
    /// The notifications on the phone, oldest first. Never more than
    /// [`MAX_NOTIFICATIONS`].
    notifications: VecDeque<Notification>,
    /// Whether the phone plays media.
    media_state: MediaState,
    /// What the phone plays.
    media: MediaInfo,
}

impl Default for Phone {
    fn default() -> Self {
        Self {
            framer: Framer::new(),
            connected: false,
            notifications: VecDeque::new(),
            media_state: MediaState::Stopped,
            media: no_media(),
        }
    }
}

impl Phone {
    /// Whether the app is there and introduced itself.
    #[must_use]
    pub fn is_connected(&self) -> bool {
        self.connected
    }

    /// The notifications on the phone, oldest first.
    pub fn notifications(&self) -> impl Iterator<Item = &Notification> {
        self.notifications.iter()
    }

    /// Whether the phone plays media.
    #[must_use]
    pub fn media_state(&self) -> MediaState {
        self.media_state
    }

    /// What the phone plays; empty texts if the app did not say.
    #[must_use]
    pub fn media(&self) -> &MediaInfo {
        &self.media
    }

    /// Takes bytes of the app, cut anywhere, and returns what the robot has to do.
    pub fn receive(&mut self, bytes: &[u8]) -> Vec<Effect> {
        let mut effects = Vec::new();

        self.framer.push(bytes);

        while let Some(line) = self.framer.next_line() {
            if let Some(message) = Message::parse(&line) {
                self.take(message, &mut effects);
            }
        }

        effects
    }

    /// Forgets everything, for when the app is gone. Returns whether the phone was there.
    pub fn disconnect(&mut self) -> bool {
        let was_connected = self.connected;

        *self = Self::default();
        was_connected
    }

    /// Takes one message of the app. All but the hello are ignored until the app
    /// introduced itself.
    fn take(&mut self, message: Message, effects: &mut Vec<Effect>) {
        match message {
            Message::Hello { version } => self.greet(&version, effects),
            _ if !self.connected => {}
            Message::Time {
                timestamp,
                offset_minutes,
            } => effects.push(Effect::Time {
                timestamp,
                offset_minutes,
            }),
            Message::NotificationAdded(notification)
            | Message::NotificationModified(notification) => self.keep(notification),
            Message::NotificationRemoved(id) | Message::CallStopped(id) => {
                self.notifications.retain(|kept| kept.id != id);
            }
            Message::FindPhoneStopped => {}
            Message::MediaState(state) => self.media_state = state,
            Message::MediaInfo(media) => self.media = media,
        }
    }

    /// Answers the hello of the app, and with the right version of the protocol takes the
    /// phone as there.
    fn greet(&mut self, version: &str, effects: &mut Vec<Effect>) {
        effects.push(Effect::Send(Request::Version));

        if version != PROTOCOL_VERSION || self.connected {
            return;
        }

        self.connected = true;
        self.notifications.clear();
        self.media_state = MediaState::Stopped;
        self.media = no_media();

        effects.extend([
            Effect::Connected,
            Effect::Send(Request::Time),
            Effect::Send(Request::NotificationList),
        ]);
    }

    /// Keeps a new or changed notification. One without title and text is dropped.
    fn keep(&mut self, notification: Notification) {
        if notification.title.is_empty() && notification.message.is_empty() {
            return;
        }

        if let Some(kept) = self
            .notifications
            .iter_mut()
            .find(|kept| kept.id == notification.id)
        {
            *kept = notification;
            return;
        }

        while self.notifications.len() >= MAX_NOTIFICATIONS {
            self.notifications.pop_front();
        }

        self.notifications.push_back(notification);
    }
}

/// Media of which nothing is known.
fn no_media() -> MediaInfo {
    MediaInfo {
        title: String::new(),
        artist: String::new(),
        album: String::new(),
        app: String::new(),
    }
}
