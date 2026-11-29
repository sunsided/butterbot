//! The power button, after `IdleState::onButtonEvent` of the C++ firmware.

use butterbot_behaviour::button::{Action, Button};

#[test]
fn a_press_of_up_to_half_a_second_is_short() {
    let mut button = Button::new();

    assert_eq!(button.update(false, 0), None);
    assert_eq!(button.update(true, 1_000), Some(Action::Pressed));
    assert!(button.is_held());
    assert_eq!(button.update(true, 1_200), None);
    assert_eq!(button.update(false, 1_500), Some(Action::ShortPress));
    assert!(!button.is_held());
}

#[test]
fn a_longer_press_is_long() {
    let mut button = Button::new();

    button.update(true, 1_000);

    assert_eq!(button.update(false, 1_501), Some(Action::LongPress));
    assert_eq!(button.update(false, 1_600), None);
}

#[test]
fn three_seconds_switch_the_robot_off() {
    let mut button = Button::new();

    button.update(true, 1_000);
    assert_eq!(button.update(false, 3_999), Some(Action::LongPress));
    button.update(true, 5_000);
    assert_eq!(button.update(true, 7_999), None);
    // Without waiting for the release, and only once.
    assert_eq!(button.update(true, 8_000), Some(Action::PowerOff));
    assert_eq!(button.update(true, 9_000), None);
    assert_eq!(button.update(false, 9_500), None);
}
