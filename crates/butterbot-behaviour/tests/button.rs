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
