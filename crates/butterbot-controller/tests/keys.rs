//! The joystick as keys, after `JoystickInputLVGL` of the C++ firmware.

use butterbot_controller::keys::{Key, Keys};
use butterbot_protocol::Drive;

#[test]
fn a_push_is_a_key_and_sideways_wins() {
    let mut keys = Keys::default();

    assert_eq!(keys.read(Drive { x: 0, y: 39 }, 0), None);
    assert_eq!(keys.read(Drive { x: 0, y: 40 }, 10), Some(Key::Up));
    assert_eq!(keys.read(Drive { x: 0, y: 0 }, 20), None);
    assert_eq!(keys.read(Drive { x: -40, y: -100 }, 30), Some(Key::Left));
    // Another key at once, without letting go.
    assert_eq!(keys.read(Drive { x: 0, y: -100 }, 40), Some(Key::Down));
    assert_eq!(keys.read(Drive { x: 100, y: 0 }, 50), Some(Key::Right));
}

#[test]
fn a_held_key_repeats() {
    let mut keys = Keys::default();
    let right = Drive { x: 100, y: 0 };

    assert_eq!(keys.read(right, 1_000), Some(Key::Right));
    assert_eq!(keys.read(right, 1_449), None);
    assert_eq!(keys.read(right, 1_450), Some(Key::Right));
    assert_eq!(keys.read(right, 1_549), None);
    assert_eq!(keys.read(right, 1_550), Some(Key::Right));
}
