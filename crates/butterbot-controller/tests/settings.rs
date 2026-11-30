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

#[test]
fn the_joystick_edits_the_settings() {
    use butterbot_controller::keys::Key;
    use butterbot_controller::settings::{Edit, Editor, Row};

    let mut editor = Editor::new(Settings::default());

    assert_eq!(editor.focus(), Row::Theme);
    assert_eq!(editor.value(Row::Theme), "GREEN MACHINE");
    // Left of the first theme is the last one.
    assert_eq!(editor.press(Key::Left), Some(Edit::Value(Row::Theme)));
    assert_eq!(editor.value(Row::Theme), "THE MEMO DEMO");
    assert_eq!(editor.settings().theme, Theme::Blue);

    assert_eq!(editor.press(Key::Down), Some(Edit::Focus(Row::Sleep)));
    assert_eq!(editor.value(Row::Sleep), "10 MIN");
    assert_eq!(editor.press(Key::Right), Some(Edit::Value(Row::Sleep)));
    assert_eq!(editor.value(Row::Sleep), "30 MIN");
    assert_eq!(editor.press(Key::Right), Some(Edit::Value(Row::Sleep)));
    assert_eq!(editor.value(Row::Sleep), "OFF");

    // Up from the first line is the last one.
    editor.press(Key::Up);
    assert_eq!(editor.press(Key::Up), Some(Edit::Focus(Row::Activity)));
    assert_eq!(editor.press(Key::Right), Some(Edit::Value(Row::Activity)));
    assert_eq!(editor.value(Row::Activity), "HYPER");
}

#[test]
fn the_brightness_stops_at_its_ends() {
    use butterbot_controller::keys::Key;
    use butterbot_controller::settings::{Edit, Editor, Row};

    let mut editor = Editor::new(Settings::default());

    editor.press(Key::Down);
    editor.press(Key::Down);
    assert_eq!(editor.focus(), Row::Brightness);
    assert_eq!(editor.brightness_step(), 20);
    assert_eq!(editor.press(Key::Right), None);
    assert_eq!(editor.press(Key::Left), Some(Edit::Value(Row::Brightness)));
    assert!((editor.settings().brightness - 0.95).abs() < 0.001);

    for _ in 0..30 {
        editor.press(Key::Left);
    }

    // Never dark: the screen stays readable.
    assert_eq!(editor.brightness_step(), 2);
    assert!((editor.settings().brightness - 0.1).abs() < 0.001);
}

#[test]
fn the_robot_can_overrule_its_settings_on_screen() {
    use butterbot_controller::settings::{Editor, Row};
    use butterbot_protocol::{ActivityMode, BottomSensorMode, FrontSensorMode};

    let mut editor = Editor::new(Settings::default());

    editor.sync(butterbot_protocol::Settings {
        front_sensor: FrontSensorMode::Off,
        bottom_sensor: BottomSensorMode::On,
        activity: ActivityMode::Chill,
    });

    assert_eq!(editor.value(Row::FrontSensor), "OFF");
    assert_eq!(editor.value(Row::BottomSensor), "ON");
    assert_eq!(editor.value(Row::Activity), "CHILL");
    assert_eq!(editor.settings().robot().activity, ActivityMode::Chill);
}

#[test]
fn settings_of_the_first_firmware_say_nothing_about_the_robot() {
    // Eight bytes as the C++ firmware 1.0 stored them: brightness, theme, timeout and two
    // bytes of padding.
    let mut stored = Settings::default().encode()[..8].to_vec();

    stored[4] = Theme::Rose as u8;
    stored[6] = 0;
    stored[7] = 0;

    let settings = Settings::decode(&stored);

    assert_eq!(settings.theme, Theme::Rose);
    assert_eq!(settings.front_sensor, FrontSensorMode::On);
    assert_eq!(settings.bottom_sensor, BottomSensorMode::Reduced);
    assert_eq!(settings.activity, ActivityMode::Active);
}

#[test]
fn the_controller_switches_off_after_its_time_without_a_button() {
    assert!(!Timeout::Minutes2.is_over(119_999));
    assert!(Timeout::Minutes2.is_over(120_000));
    assert!(!Timeout::Minutes30.is_over(120_000));
    assert!(!Timeout::Off.is_over(u32::MAX));
}
