//! Which window the home screen shows: one window for what the robot is doing, changed in
//! the order of the reports of the robot, as `HomeScreen::handleDataEvent` and
//! `HomeScreen::processQueue` of the C++ firmware do it.
//!
//! ```mermaid
//! flowchart LR
//!     report --> same{same action?}
//!     same -- no --> queue
//!     same -- yes --> update[update last in queue, else the window]
//!     queue --> tick
//!     tick -- "robot is idle, 200 ms and 3 s passed" --> Clear
//!     tick -- "window is 1 s old" --> Show
//! ```

use butterbot_protocol::{Action, Idle, Message, Scenario, State};
use std::collections::VecDeque;

/// A window stays at least this long before the next one replaces it, in ms.
const SHOWN_AT_LEAST_MS: u32 = 1_000;

/// How long an idle robot may take to start something new before the window goes, in ms.
const GRACE_MS: u32 = 200;

/// How long a window stays after its last update when the robot went idle, in ms.
const SHOWN_AFTER_UPDATE_MS: u32 = 3_000;

/// How many reports wait at most; the oldest one goes when another arrives.
const MAX_WAITING: usize = 16;

/// The first phase of listening, the one a new controller assumes.
const LISTENING: u8 = 0;

/// Whether the home screen has a window for an action. For the others it shows nothing
/// new and keeps the window it has (`HomeScreen::createActionWindow` of the C++ firmware
/// knows no such action).
#[must_use]
pub fn makes_window(action: Action) -> bool {
    !matches!(
        action,
        Action::Rc(_)
            | Action::Scenario(Scenario::ReadNotifs)
            | Action::Idle(
                Idle::None
                    | Idle::PhoneNotif
                    | Idle::BatteryLevel
                    | Idle::ShutUp
                    | Idle::SettingsSync
            )
    )
}

/// What the screen has to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    /// Show a window for this report in place of the one on screen, if
    /// [`makes_window`] says that its action has one. Call [`Stage::shown`] once the
    /// window exists.
    Show(Message),
    /// Hand these details to the window on screen.
    Update(Vec<u8>),
    /// Remove the window.
    Clear,
}

/// The window on screen.
#[derive(Debug, Clone, Copy)]
struct Window {
    /// When it appeared, in ms.
    since_ms: u32,
    /// When it last got new details, in ms.
    updated_ms: u32,
}

/// Decides which window is on screen.
#[derive(Debug, Clone)]
pub struct Stage {
    /// What the robot last reported.
    action: Action,
    /// The phase of the last report about listening.
    listen_phase: u8,
    /// Reports whose window is yet to be shown, oldest first.
    waiting: VecDeque<Message>,
    /// The window on screen.
    window: Option<Window>,
    /// Since when the window is to be removed because the robot went idle, in ms.
    clear_since_ms: Option<u32>,
}

impl Default for Stage {
    fn default() -> Self {
        Self::new()
    }
}

impl Stage {
    /// An empty screen and an idle robot.
    #[must_use]
    pub fn new() -> Self {
        Self {
            action: Action::Idle(Idle::None),
            listen_phase: LISTENING,
            waiting: VecDeque::new(),
            window: None,
            clear_since_ms: None,
        }
    }

    /// Whether a window is on screen, a report waits, or the window is about to go.
    #[must_use]
    pub fn is_busy(&self) -> bool {
        self.window.is_some() || !self.waiting.is_empty() || self.clear_since_ms.is_some()
    }

    /// Whether a window is on screen.
    #[must_use]
    pub fn has_window(&self) -> bool {
        self.window.is_some()
    }

    /// Takes a report of the robot at the time `now_ms`. Returns the details for the
    /// window on screen if the report only updates it.
    ///
    /// Reports about remote control, the battery and the settings never make a window.
    pub fn report(&mut self, message: Message, now_ms: u32) -> Option<Change> {
        let action = message.action;
        let side_channel = matches!(
            action,
            Action::Idle(Idle::BatteryLevel | Idle::SettingsSync)
        );

        if action.state() == State::Rc || side_channel {
            return None;
        }

        // Listening tells its phase in the details: a new phase is a new window.
        let mut new_phase = false;

        if let (Action::Listen, [phase]) = (action, message.payload.as_slice()) {
            new_phase = *phase != self.listen_phase;
            self.listen_phase = *phase;
        }

        let changed = action != self.action || new_phase;
        self.action = action;

        if changed {
            if self.waiting.len() >= MAX_WAITING {
                self.waiting.pop_front();
            }

            self.waiting.push_back(message);
            return None;
        }

        if let Some(last) = self.waiting.back_mut() {
            last.payload = message.payload;
            return None;
        }

        let window = self.window.as_mut()?;
        window.updated_ms = now_ms;

        Some(Change::Update(message.payload))
    }

    /// Says what the screen has to do at the time `now_ms`. Call it regularly, and not
    /// while a window fades out.
    pub fn tick(&mut self, now_ms: u32) -> Option<Change> {
        let since = |then_ms: u32| now_ms.wrapping_sub(then_ms);

        if let Some(clear_since_ms) = self.clear_since_ms {
            let waited = since(clear_since_ms) >= GRACE_MS;
            let seen = self
                .window
                .is_none_or(|window| since(window.updated_ms) >= SHOWN_AFTER_UPDATE_MS);

            if self.waiting.is_empty() && !(waited && seen) {
                return None;
            }

            self.clear_since_ms = None;

            // Something new slides in over the window instead.
            if self.waiting.is_empty() {
                return self.window.take().map(|_| Change::Clear);
            }
        }

        if self
            .window
            .is_some_and(|window| since(window.since_ms) < SHOWN_AT_LEAST_MS)
        {
            return None;
        }

        let next = self.waiting.pop_front()?;

        if next.action == Action::Idle(Idle::None) {
            self.clear_since_ms = Some(now_ms);
            return None;
        }

        Some(Change::Show(next))
    }

    /// Notes that the window asked for with [`Change::Show`] is on screen since `now_ms`.
    pub fn shown(&mut self, now_ms: u32) {
        self.window = Some(Window {
            since_ms: now_ms,
            updated_ms: now_ms,
        });
    }
}
