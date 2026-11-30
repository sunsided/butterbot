//! The stored settings, after `SettingsStruct` and `Settings::load` of the C++ firmware.

use butterbot_controller::settings::{Settings, Theme, Timeout};
use butterbot_protocol::{ActivityMode, BottomSensorMode, FrontSensorMode};

#[test]
fn settings_are_stored_as_the_cpp_struct() {
    let settings = Settings {
        brightness: 0.5,
        theme: Theme::Red,
        timeout: Timeout::Minutes30,
        front_sensor: FrontSensorMode::Off,
        bottom_sensor: BottomSensorMode::On,
        activity: ActivityMode::Hyper,
    };
    // float 0.5, Theme::Red, 30 minutes, Off, On, Hyper, three bytes to fill up.
    let stored = [0, 0, 0, 0x3F, 2, 30, 0, 2, 3, 0, 0, 0];

    assert_eq!(settings.encode(), stored);
    assert_eq!(Settings::decode(&stored), settings);
}

#[test]
fn a_new_controller_has_the_defaults_of_the_cpp_firmware() {
    let new = Settings::decode(&[]);

    assert_eq!(new, Settings::default());
    assert_eq!(new.encode(), [0, 0, 0x80, 0x3F, 0, 10, 1, 1, 2, 0, 0, 0]);
}

#[test]
fn unknown_values_become_defaults() {
    // Brightness 2.0 and every other value out of range.
    let settings = Settings::decode(&[0, 0, 0, 0x40, 9, 3, 2, 3, 4, 0, 0, 0]);

    assert_eq!(settings, Settings::default());
}

#[test]
fn a_timeout_is_given_in_seconds() {
    assert_eq!(Timeout::Minutes2.seconds(), Some(120));
    assert_eq!(Timeout::Off.seconds(), None);
}

#[test]
fn every_theme_has_its_colours_and_pictures() {
    assert_eq!(Theme::Main.colors().primary, [160, 250, 0]);
    assert_eq!(Theme::Blue.colors().tertiary, [255, 255, 255]);
    assert_eq!(Theme::Main.archive(), "t_1.sz.hs");
    assert_eq!(Theme::Blue.archive(), "t_4.sz.hs");
}
