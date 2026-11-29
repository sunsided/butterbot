//! The power button as a way to talk to the robot: a short press makes it listen, a press
//! of three seconds switches it off.

/// The longest press, in milliseconds, that still counts as short.
const SHORT_PRESS_MS: u64 = 500;

/// How long the button has to be held, in milliseconds, to switch the robot off.
const POWER_OFF_MS: u64 = 3_000;

/// What the button just did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// The button went down.
    Pressed,
    /// The button came up after a short press.
    ShortPress,
    /// The button came up after a longer press.
    LongPress,
    /// The button is held long enough to switch the robot off. Reported once, while the
    /// button is still down; the C++ firmware waits for the release instead.
    PowerOff,
}

/// Follows the power button from one reading to the next.
#[derive(Debug, Clone, Default)]
pub struct Button {
    /// Since when the button is down, in milliseconds since the robot started; `None`
    /// while it is up.
    down_since_ms: Option<u64>,
    /// Whether the current press was already reported as [`Action::PowerOff`].
    power_off_reported: bool,
}

impl Button {
    /// A button that is up.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether the button is held down.
    #[must_use]
    pub fn is_held(&self) -> bool {
        self.down_since_ms.is_some()
    }

    /// Takes a reading of the button at `now_ms`, milliseconds since the robot started, and
    /// says what the button did since the last reading, if anything.
    pub fn update(&mut self, pressed: bool, now_ms: u64) -> Option<Action> {
        match (self.down_since_ms, pressed) {
            (None, true) => {
                self.down_since_ms = Some(now_ms);
                Some(Action::Pressed)
            }
            (Some(since), true)
                if !self.power_off_reported && now_ms.saturating_sub(since) >= POWER_OFF_MS =>
            {
                self.power_off_reported = true;
                Some(Action::PowerOff)
            }
            (Some(since), false) => {
                self.down_since_ms = None;

                if core::mem::take(&mut self.power_off_reported) {
                    None
                } else if now_ms.saturating_sub(since) > SHORT_PRESS_MS {
                    Some(Action::LongPress)
                } else {
                    Some(Action::ShortPress)
                }
            }
            _ => None,
        }
    }
}
