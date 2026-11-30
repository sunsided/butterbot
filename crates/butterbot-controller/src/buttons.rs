//! The buttons of the controller: when a contact counts as pressed (`ButtonInput` of the
//! C++ firmware), and what the buttons do on the home screen
//! (`HomeScreen::handleButtonEvent` and the holds in `HomeScreen::loop`).
//!
//! | Button | Does |
//! |---|---|
//! | Poke | pokes the robot, on release |
//! | Shut up | stops or resumes the talking, on press |
//! | Summon | short press: the robot listens. Held for 2 s: the robot comes |
//! | Manual override | held for 2 s: remote control. Short press: a hint to hold it |
//! | Joystick | on release: the list of actions |

use butterbot_protocol::Command;

/// A contact has to hold its level this long before it counts, in ms.
const DEBOUNCE_MS: u32 = 5;

/// A summon press shorter than this makes the robot listen, in ms.
const LISTEN_UNDER_MS: u32 = 250;

/// A summon press of this length makes the robot come, in ms.
const SUMMON_AFTER_MS: u32 = 2_000;

/// How often the robot is told to listen before it reports that listening is over.
const MAX_LISTENS: u8 = 2;

/// A manual override press of this length starts remote control, in ms.
const REMOTE_AFTER_MS: u32 = 2_000;

/// A manual override press up to this length shows the hint, in ms.
const HINT_UP_TO_MS: u32 = 300;

/// How long the hint stays, in ms.
const HINT_FOR_MS: u32 = 3_000;

/// How long the controller waits for the robot to enter remote control, in ms. The
/// buttons do nothing meanwhile.
const REMOTE_WAIT_MS: u32 = 2_000;

/// A button of the controller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    /// Hands the robot over to the joystick.
    ManualOverride,
    /// Pokes the robot.
    Poke,
    /// Makes the robot stop or resume talking.
    ShutUp,
    /// Makes the robot listen, or come.
    Summon,
    /// The press of the joystick.
    Joystick,
}

impl Button {
    /// All buttons.
    pub const ALL: [Self; 5] = [
        Self::ManualOverride,
        Self::Poke,
        Self::ShutUp,
        Self::Summon,
        Self::Joystick,
    ];
}

/// What a button just did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edge {
    /// It went down.
    Press,
    /// It came up.
    Release,
}

/// Tells presses from bouncing contacts. Feed it the contact every 5 ms or faster.
#[derive(Debug, Clone, Copy, Default)]
pub struct Debounce {
    /// Whether the button counts as down.
    down: bool,
    /// Since when the contact disagrees with `down`, in ms.
    since: Option<u32>,
}

impl Debounce {
    /// Takes the contact and the time, and says whether the button changed.
    pub fn read(&mut self, closed: bool, now_ms: u32) -> Option<Edge> {
        if closed == self.down {
            self.since = None;
            return None;
        }

        let since = *self.since.get_or_insert(now_ms);

        if now_ms.wrapping_sub(since) < DEBOUNCE_MS {
            return None;
        }

        self.down = closed;
        self.since = None;

        Some(if closed { Edge::Press } else { Edge::Release })
    }
}

/// What the home screen has to do after a button or after some time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    /// Send this command to the robot.
    Send(Command),
    /// Start remote control: tell the robot the network of the controller.
    StartRemote,
    /// Show a pop-up with this title and a bar that fills in this many ms. The pop-up
    /// hides itself when the bar is full.
    Hold {
        /// The title of the pop-up.
        title: &'static str,
        /// The time the bar takes, in ms.
        fill_ms: u32,
    },
    /// Replace the bar of the pop-up with this text.
    Hint(&'static str),
    /// Remove the pop-up.
    ClearPopup,
    /// Show the list of actions.
    OpenActions,
    /// Remove the list of actions.
    CloseActions,
    /// Do what is in focus in the list of actions. The list stays until
    /// [`Home::actions_closed`] says that it went.
    ChooseAction,
}

/// What the buttons need to know about the screen.
#[derive(Debug, Clone, Copy, Default)]
pub struct Context {
    /// Whether a window for what the robot does is on screen.
    pub window: bool,
    /// Whether the robot said that it is idle and does nothing.
    pub robot_idle: bool,
}

/// The pop-up on screen.
#[derive(Debug, Clone, Copy)]
struct Popup {
    /// The button it belongs to.
    owner: Button,
    /// When it appeared, in ms.
    since: u32,
    /// The time its bar takes, in ms.
    fill_ms: u32,
    /// Since when it shows the hint in place of the bar, in ms.
    hint_since: Option<u32>,
}

/// The buttons on the home screen.
#[derive(Debug, Clone, Default)]
pub struct Home {
    /// Since when summon is down, in ms; `None` once the press is used up.
    summon_since: Option<u32>,
    /// Whether holding summon counts: not while a window was on screen at the press.
    summon_hold: bool,
    /// Since when manual override is down, in ms; `None` once the press is used up.
    override_since: Option<u32>,
    /// How often the robot was told to listen since it last stopped listening.
    listens: u8,
    /// The pop-up on screen.
    popup: Option<Popup>,
    /// Whether the list of actions is on screen.
    actions: bool,
    /// The button that closed the list of actions and is still down.
    dismissing: Option<Button>,
    /// Since when the controller waits for remote control, in ms.
    remote_since: Option<u32>,
}

impl Home {
    /// The buttons of a fresh home screen.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether the controller waits for the robot to enter remote control.
    #[must_use]
    pub fn awaits_remote(&self) -> bool {
        self.remote_since.is_some()
    }

    /// Whether a pop-up or the list of actions is on screen.
    #[must_use]
    pub fn covers_screen(&self) -> bool {
        self.popup.is_some() || self.actions
    }

    /// The robot stopped listening, or is idle: a short summon press works again.
    pub fn listening_over(&mut self) {
        self.listens = 0;
    }

    /// The list of actions went because an action was chosen.
    pub fn actions_closed(&mut self) {
        self.actions = false;
    }

    /// Takes a press or release.
    pub fn on(&mut self, button: Button, edge: Edge, now_ms: u32, context: Context) -> Vec<Effect> {
        let mut effects = Vec::new();

        if self.remote_since.is_some() {
            return effects;
        }

        // The list moves with the joystick and takes what is in focus when its button is
        // let go; any other press closes the list and does no more.
        if self.actions {
            if button == Button::Joystick && edge == Edge::Release {
                effects.push(Effect::ChooseAction);
            } else if button != Button::Joystick && edge == Edge::Press {
                self.actions = false;
                self.dismissing = Some(button);
                effects.push(Effect::CloseActions);
            }

            return effects;
        }

        if self.dismissing == Some(button) && edge == Edge::Release {
            self.dismissing = None;
            return effects;
        }

        if self.blocked_by_popup(button, now_ms) {
            return effects;
        }

        match (button, edge) {
            (Button::Joystick, Edge::Release) => {
                self.clear_popup(None, &mut effects);
                self.summon_since = None;
                self.override_since = None;
                self.actions = true;
                effects.push(Effect::OpenActions);
            }
            (Button::ShutUp, Edge::Press) => effects.push(Effect::Send(Command::ShutUp)),
            (Button::Poke, Edge::Release) => effects.push(Effect::Send(Command::Poke)),
            (Button::Summon, Edge::Press) => {
                if self.popup.is_some_and(|popup| popup.hint_since.is_some()) {
                    self.clear_popup(Some(Button::ManualOverride), &mut effects);
                }

                self.summon_since = Some(now_ms);
                self.summon_hold = !context.window;
            }
            (Button::Summon, Edge::Release) => {
                let short = self
                    .summon_since
                    .take()
                    .is_some_and(|since| now_ms.wrapping_sub(since) < LISTEN_UNDER_MS);

                if short && self.listens < MAX_LISTENS {
                    self.listens += 1;
                    effects.push(Effect::Send(Command::Listen));
                }

                self.clear_popup(Some(Button::Summon), &mut effects);
            }
            // Remote control can only start while the robot does nothing.
            (Button::ManualOverride, Edge::Press) if context.robot_idle => {
                self.override_since = Some(now_ms);
                self.show(
                    Button::ManualOverride,
                    "Connecting",
                    REMOTE_AFTER_MS,
                    now_ms,
                    &mut effects,
                );
            }
            (Button::ManualOverride, Edge::Release) => {
                self.release_override(now_ms, context, &mut effects);
            }
            _ => {}
        }

        effects
    }

    /// Takes the time: holds that are long enough act, and the hint goes.
    pub fn tick(&mut self, now_ms: u32) -> Vec<Effect> {
        let mut effects = Vec::new();
        let passed =
            |since: Option<u32>, ms| since.is_some_and(|since| now_ms.wrapping_sub(since) >= ms);

        if passed(self.remote_since, REMOTE_WAIT_MS) {
            self.remote_since = None;
        }

        if self.summon_hold && self.popup.is_none() && passed(self.summon_since, LISTEN_UNDER_MS) {
            let fill_ms = SUMMON_AFTER_MS - LISTEN_UNDER_MS;
            self.show(Button::Summon, "Summon", fill_ms, now_ms, &mut effects);
        }

        if self.summon_hold && passed(self.summon_since, SUMMON_AFTER_MS) {
            self.summon_since = None;
            effects.push(Effect::Send(Command::Summon));
        }

        if passed(self.override_since, REMOTE_AFTER_MS) {
            self.override_since = None;
            self.summon_since = None;
            self.remote_since = Some(now_ms);
            self.clear_popup(None, &mut effects);
            effects.push(Effect::StartRemote);
        }

        if passed(self.popup.and_then(|popup| popup.hint_since), HINT_FOR_MS) {
            self.clear_popup(Some(Button::ManualOverride), &mut effects);
        }

        effects
    }

    /// Whether the pop-up of another button keeps this one from acting.
    fn blocked_by_popup(&self, button: Button, now_ms: u32) -> bool {
        self.popup.is_some_and(|popup| {
            let full =
                popup.hint_since.is_none() && now_ms.wrapping_sub(popup.since) >= popup.fill_ms;

            popup.owner != button
                && (full || self.override_since.is_some() || self.summon_since.is_some())
        })
    }

    /// Ends a manual override press: a short one leaves a hint unless a window is shown.
    fn release_override(&mut self, now_ms: u32, context: Context, effects: &mut Vec<Effect>) {
        let short = self
            .override_since
            .take()
            .is_some_and(|since| now_ms.wrapping_sub(since) <= HINT_UP_TO_MS);

        match &mut self.popup {
            Some(popup) if short && popup.owner == Button::ManualOverride && !context.window => {
                popup.hint_since = Some(now_ms);
                effects.push(Effect::Hint("Hold for RC"));
            }
            _ => self.clear_popup(Some(Button::ManualOverride), effects),
        }
    }

    /// Shows a pop-up in place of the one on screen.
    fn show(
        &mut self,
        owner: Button,
        title: &'static str,
        fill_ms: u32,
        now_ms: u32,
        effects: &mut Vec<Effect>,
    ) {
        self.clear_popup(None, effects);
        self.popup = Some(Popup {
            owner,
            since: now_ms,
            fill_ms,
            hint_since: None,
        });
        effects.push(Effect::Hold { title, fill_ms });
    }

    /// Removes the pop-up, if there is one and it belongs to `owner` or no owner is asked for.
    fn clear_popup(&mut self, owner: Option<Button>, effects: &mut Vec<Effect>) {
        if self
            .popup
            .is_some_and(|popup| owner.is_none_or(|owner| popup.owner == owner))
        {
            self.popup = None;
            effects.push(Effect::ClearPopup);
        }
    }
}
