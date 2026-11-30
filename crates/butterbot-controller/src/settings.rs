//! The settings of the controller as it stores them, byte for byte as `Settings` of the
//! C++ firmware does, so that either firmware reads what the other one stored.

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
        Self::Minutes2,
        Self::Minutes5,
        Self::Minutes10,
        Self::Minutes30,
        Self::Off,
    ];

    /// The time in seconds; `None` if the controller stays on.
    #[must_use]
    pub fn seconds(self) -> Option<u32> {
        (self != Self::Off).then(|| u32::from(self as u8) * 60)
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
        stored[6..9].copy_from_slice(
            &butterbot_protocol::Settings {
                front_sensor: self.front_sensor,
                bottom_sensor: self.bottom_sensor,
                activity: self.activity,
            }
            .encode(),
        );

        stored
    }

    /// Reads stored settings. A value that is missing or unknown becomes the one of a new
    /// controller. The C++ firmware checks neither brightness nor theme; this does, because
    /// both are used without a further check.
    #[must_use]
    pub fn decode(stored: &[u8]) -> Self {
        let new = Self::default();
        let byte = |at: usize| stored.get(at).copied();
        let number = |at: usize| byte(at).map(u32::from);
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
