//! The stored settings, after `Settings` of the C++ firmware.

use butterbot_behaviour::climate::Scale;
use butterbot_behaviour::settings::{Settings, activity_of_detail, change_message};
use butterbot_phrases::Phrase;
use butterbot_protocol::{ActivityMode, BottomSensorMode, FrontSensorMode};

#[test]
fn the_defaults_are_stored_as_the_cpp_firmware_stores_them() {
    // testVariable, Celsius, padding, 0.4f, 2.0f, not configured, On, Reduced, Active.
    assert_eq!(
        Settings::default().encode(),
        [
            1, 0, 0, 0, 0xCD, 0xCC, 0xCC, 0x3E, 0, 0, 0, 0x40, 0, 1, 1, 2
        ]
    );
}

#[test]
fn stored_settings_are_read_back() {
    let settings = Settings {
        scale: Scale::Kelvin,
        strobe_period_s: 0.1,
        breathe_period_s: 8.0,
        gas_configured: true,
        front_sensor: FrontSensorMode::Off,
        bottom_sensor: BottomSensorMode::On,
        activity: ActivityMode::Hyper,
    };

    assert_eq!(Settings::decode(&settings.encode()), settings);
}

#[test]
fn missing_bytes_and_unknown_values_give_defaults() {
    let default = Settings::default();

    assert_eq!(Settings::decode(&[]), default);
    // Only the scale is stored.
    assert_eq!(
        Settings::decode(&[1, 1]),
        Settings {
            scale: Scale::Fahrenheit,
            ..default
        }
    );

    let mut bytes = default.encode();

    bytes[1] = 9;
    bytes[4..8].copy_from_slice(&f32::NAN.to_le_bytes());
    bytes[8..12].copy_from_slice(&0.0_f32.to_le_bytes());
    bytes[13] = 7;
    bytes[14] = 7;
    bytes[15] = 7;

    assert_eq!(Settings::decode(&bytes), default);
}

#[test]
fn a_voice_command_names_the_activity_by_its_detail() {
    assert_eq!(activity_of_detail(0), None);
    assert_eq!(activity_of_detail(1), Some(ActivityMode::Off));
    assert_eq!(activity_of_detail(4), Some(ActivityMode::Hyper));
    assert_eq!(activity_of_detail(5), None);
}

#[test]
fn a_change_is_reported_with_phrase_and_wording() {
    assert_eq!(
        change_message(Phrase::SettingsActivityChill, 2),
        [170, 0, 2]
    );
}
