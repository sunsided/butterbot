//! The settings of the controller as it stores them, byte for byte as `Settings` of the
//! C++ firmware does, so that either firmware reads what the other one stored.

use crate::keys::Key;
use butterbot_protocol::{ActivityMode, BottomSensorMode, FrontSensorMode};

/// Namespace of the settings in non-volatile storage.
pub const NAMESPACE: &str = "ButterbotCtrl";

/// Key of the settings in non-volatile storage.
pub const KEY: &str = "Settings";

/// The colours and pictures of the user interface.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(u8)]
pub enum Theme {
    /// Green on black, the theme of a new controller.
    #[default]
    Main = 0,
    /// Rose.
    Rose = 1,
    /// Red.
    Red = 2,
    /// Blue.
    Blue = 3,
}

/// The three colours of a theme, each as red, green and blue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Colors {
    /// Text and lines.
    pub primary: [u8; 3],
    /// Accents.
    pub secondary: [u8; 3],
    /// The background.
    pub tertiary: [u8; 3],
}

impl Theme {
    /// All themes, in the order of the settings screen.
    pub const ALL: [Self; 4] = [Self::Main, Self::Rose, Self::Red, Self::Blue];

    /// The colours of the theme.
    #[must_use]
    pub fn colors(self) -> Colors {
        let (primary, secondary, tertiary) = match self {
            Self::Main => ([160, 250, 0], [0, 180, 0], [0, 0, 0]),
            Self::Rose => ([233, 0, 129], [92, 0, 215], [0, 0, 0]),
            Self::Red => ([225, 56, 0], [255, 174, 0], [42, 22, 0]),
            Self::Blue => ([3, 0, 163], [255, 174, 0], [255, 255, 255]),
        };

        Colors {
            primary,
            secondary,
            tertiary,
        }
    }

    /// The file with the pictures of the theme, in the file system of the controller.
    #[must_use]
    pub fn archive(self) -> &'static str {
        match self {
            Self::Main => "t_1.sz.hs",
            Self::Rose => "t_2.sz.hs",
            Self::Red => "t_3.sz.hs",
            Self::Blue => "t_4.sz.hs",
        }
    }

    /// The theme with a stored number.
    fn stored(number: u8) -> Option<Self> {
        Self::ALL.into_iter().find(|&theme| theme as u8 == number)
    }
}

/// After how much time without a button press the controller switches off.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(u8)]
pub enum Timeout {
    /// Two minutes.
    Minutes2 = 2,
    /// Five minutes.
    Minutes5 = 5,
    /// Ten minutes, the setting of a new controller.
    #[default]
    Minutes10 = 10,
    /// Half an hour.
    Minutes30 = 30,
    /// The controller stays on.
    Off = 0xFF,
}

impl Timeout {
    /// All timeouts, in the order of the settings screen.
    pub const ALL: [Self; 5] = [
        Self::Off,
        Self::Minutes2,
        Self::Minutes5,
        Self::Minutes10,
        Self::Minutes30,
    ];

    /// The time in seconds; `None` if the controller stays on.
    #[must_use]
    pub fn seconds(self) -> Option<u32> {
        (self != Self::Off).then(|| u32::from(self as u8) * 60)
    }

    /// Whether the controller has to switch off after this many ms without a button
    /// (`ShutdownService::tick` of the C++ firmware).
    #[must_use]
    pub fn is_over(self, idle_ms: u32) -> bool {
        self.seconds()
            .is_some_and(|seconds| idle_ms / 1_000 >= seconds)
    }

    /// The timeout with a stored number.
    fn stored(number: u8) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|&timeout| timeout as u8 == number)
    }
}

/// Everything the controller remembers when it is off.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    /// Brightness of the screen, 0 to 1.
    pub brightness: f32,
    /// The colours and pictures of the user interface.
    pub theme: Theme,
    /// When the controller switches itself off.
    pub timeout: Timeout,
    /// Use of the front distance sensor of the robot.
    pub front_sensor: FrontSensorMode,
    /// Use of the bottom distance sensor of the robot.
    pub bottom_sensor: BottomSensorMode,
    /// How much the robot does on its own.
    pub activity: ActivityMode,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            brightness: 1.0,
            theme: Theme::default(),
            timeout: Timeout::default(),
            front_sensor: FrontSensorMode::On,
            bottom_sensor: BottomSensorMode::Reduced,
            activity: ActivityMode::Active,
        }
    }
}

impl Settings {
    /// Length of the stored settings: the size of `SettingsStruct` on the ESP32-S3, a
    /// `float` and five bytes, filled up to a multiple of four.
    pub const LEN: usize = 12;

    /// The stored form of the settings.
    #[must_use]
    pub fn encode(&self) -> [u8; Self::LEN] {
        let mut stored = [0; Self::LEN];

        stored[..4].copy_from_slice(&self.brightness.to_le_bytes());
        stored[4] = self.theme as u8;
        stored[5] = self.timeout as u8;
        stored[6..9].copy_from_slice(&self.robot().encode());

        stored
    }

    /// Reads stored settings. A value that is missing or unknown becomes the one of a new
    /// controller. The C++ firmware checks neither brightness nor theme; this does, because
    /// both are used without a further check.
    ///
    /// The C++ firmware up to 1.0.1 stored eight bytes, without the settings of the
    /// robot: where those are now, it had two bytes of padding. Read as settings they
    /// switch both sensors of the robot off, so anything shorter than [`Settings::LEN`]
    /// has the settings of the robot of a new controller.
    #[must_use]
    pub fn decode(stored: &[u8]) -> Self {
        let new = Self::default();
        let byte = |at: usize| stored.get(at).copied();
        let with_robot = stored.len() >= Self::LEN;
        let number = |at: usize| byte(at).filter(|_| with_robot).map(u32::from);
        let brightness = stored
            .first_chunk()
            .map(|bytes| f32::from_le_bytes(*bytes))
            .filter(|brightness| (0.0..=1.0).contains(brightness));

        Self {
            brightness: brightness.unwrap_or(new.brightness),
            theme: byte(4).and_then(Theme::stored).unwrap_or(new.theme),
            timeout: byte(5).and_then(Timeout::stored).unwrap_or(new.timeout),
            front_sensor: number(6)
                .and_then(FrontSensorMode::from_wire)
                .unwrap_or(new.front_sensor),
            bottom_sensor: number(7)
                .and_then(BottomSensorMode::from_wire)
                .unwrap_or(new.bottom_sensor),
            activity: number(8)
                .and_then(ActivityMode::from_wire)
                .unwrap_or(new.activity),
        }
    }
}

/// The steps of the brightness on the settings screen: the darkest, and the brightest,
/// which is full brightness.
const BRIGHTNESS_STEPS: core::ops::RangeInclusive<u8> = 2..=20;

/// A line of the settings screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Row {
    /// The colours and pictures.
    Theme,
    /// When the controller switches itself off.
    Sleep,
    /// The brightness of the screen.
    Brightness,
    /// The front distance sensor of the robot.
    FrontSensor,
    /// The bottom distance sensor of the robot.
    BottomSensor,
    /// How much the robot does on its own.
    Activity,
}

impl Row {
    /// All lines, from top to bottom.
    pub const ALL: [Self; 6] = [
        Self::Theme,
        Self::Sleep,
        Self::Brightness,
        Self::FrontSensor,
        Self::BottomSensor,
        Self::Activity,
    ];

    /// The name of the line on screen.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Theme => "THEME",
            Self::Sleep => "SLEEP",
            Self::Brightness => "BRIGHTNESS",
            Self::FrontSensor => "FRONT SENSOR",
            Self::BottomSensor => "BOTTOM SENSOR",
            Self::Activity => "ACTIVITY",
        }
    }
}

/// What a key changed on the settings screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edit {
    /// Another line is in focus.
    Focus(Row),
    /// The setting of this line has another value.
    Value(Row),
}

/// The neighbour of `current` in `all`, around the ends; the first one if `current` is
/// not among them.
fn neighbour<T: Copy + PartialEq>(all: &[T], current: T, forward: bool) -> T {
    let at = all.iter().position(|&value| value == current).unwrap_or(0);
    let step = if forward { 1 } else { all.len() - 1 };

    all[(at + step) % all.len()]
}

/// The settings screen: the settings as they are being changed, and the line in focus.
#[derive(Debug, Clone, PartialEq)]
pub struct Editor {
    /// The settings as changed so far.
    settings: Settings,
    /// The line in focus, as its place in [`Row::ALL`].
    focus: usize,
}

impl Editor {
    /// The screen for these settings, with the first line in focus.
    #[must_use]
    pub fn new(settings: Settings) -> Self {
        Self { settings, focus: 0 }
    }

    /// The settings as changed so far.
    #[must_use]
    pub fn settings(&self) -> Settings {
        self.settings
    }

    /// The line in focus.
    #[must_use]
    pub fn focus(&self) -> Row {
        Row::ALL[self.focus]
    }

    /// The brightness as a step of the bar on screen, 2 to 20.
    #[must_use]
    pub fn brightness_step(&self) -> u8 {
        // 0 to 20 by the check on reading the settings.
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "see the comment above"
        )]
        let step = (self.settings.brightness * f32::from(*BRIGHTNESS_STEPS.end())).round() as u8;

        step.clamp(*BRIGHTNESS_STEPS.start(), *BRIGHTNESS_STEPS.end())
    }

    /// The value of a line as the text on screen. The brightness has a bar instead, see
    /// [`Editor::brightness_step`].
    #[must_use]
    pub fn value(&self, row: Row) -> &'static str {
        match row {
            Row::Theme => match self.settings.theme {
                Theme::Main => "GREEN MACHINE",
                Theme::Rose => "BOOGIE OOGIE",
                Theme::Red => "COZY CORE",
                Theme::Blue => "THE MEMO DEMO",
            },
            Row::Sleep => match self.settings.timeout {
                Timeout::Off => "OFF",
                Timeout::Minutes2 => "2 MIN",
                Timeout::Minutes5 => "5 MIN",
                Timeout::Minutes10 => "10 MIN",
                Timeout::Minutes30 => "30 MIN",
            },
            Row::Brightness => "",
            Row::FrontSensor => match self.settings.front_sensor {
                FrontSensorMode::Off => "OFF",
                FrontSensorMode::On => "ON",
            },
            Row::BottomSensor => match self.settings.bottom_sensor {
                BottomSensorMode::Off => "OFF",
                BottomSensorMode::Reduced => "REDUCED",
                BottomSensorMode::On => "ON",
            },
            Row::Activity => match self.settings.activity {
                ActivityMode::Off => "OFF",
                ActivityMode::Chill => "CHILL",
                ActivityMode::Active => "ACTIVE",
                ActivityMode::Hyper => "HYPER",
            },
        }
    }

    /// Takes a key of the joystick: up and down move the focus, left and right change the
    /// setting in focus. Both go around the ends, but for the brightness, which stops.
    pub fn press(&mut self, key: Key) -> Option<Edit> {
        let forward = match key {
            Key::Up => {
                self.focus = (self.focus + Row::ALL.len() - 1) % Row::ALL.len();
                return Some(Edit::Focus(self.focus()));
            }
            Key::Down => {
                self.focus = (self.focus + 1) % Row::ALL.len();
                return Some(Edit::Focus(self.focus()));
            }
            Key::Left => false,
            Key::Right => true,
        };
        let row = self.focus();
        let settings = &mut self.settings;

        match row {
            Row::Theme => settings.theme = neighbour(&Theme::ALL, settings.theme, forward),
            Row::Sleep => settings.timeout = neighbour(&Timeout::ALL, settings.timeout, forward),
            Row::Brightness => {
                let step = self.brightness_step();
                let next = if forward { step + 1 } else { step - 1 };

                if !BRIGHTNESS_STEPS.contains(&next) {
                    return None;
                }

                self.settings.brightness = f32::from(next) / f32::from(*BRIGHTNESS_STEPS.end());
            }
            Row::FrontSensor => {
                settings.front_sensor =
                    neighbour(FrontSensorMode::ALL, settings.front_sensor, forward);
            }
            Row::BottomSensor => {
                settings.bottom_sensor =
                    neighbour(BottomSensorMode::ALL, settings.bottom_sensor, forward);
            }
            Row::Activity => {
                settings.activity = neighbour(ActivityMode::ALL, settings.activity, forward);
            }
        }

        Some(Edit::Value(row))
    }

    /// Takes the settings the robot says it has, in place of the ones on screen.
    pub fn sync(&mut self, robot: butterbot_protocol::Settings) {
        self.settings.take(robot);
    }
}

impl Settings {
    /// The settings of the robot among these, as the robot is told them.
    #[must_use]
    pub fn robot(&self) -> butterbot_protocol::Settings {
        butterbot_protocol::Settings {
            front_sensor: self.front_sensor,
            bottom_sensor: self.bottom_sensor,
            activity: self.activity,
        }
    }

    /// Takes the settings the robot says it has.
    pub fn take(&mut self, robot: butterbot_protocol::Settings) {
        self.front_sensor = robot.front_sensor;
        self.bottom_sensor = robot.bottom_sensor;
        self.activity = robot.activity;
    }
}
