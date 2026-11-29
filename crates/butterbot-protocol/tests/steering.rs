//! Checks the motor speeds against those of the C++ firmware for every joystick position.
//!
//! `fixtures/steering.bin` holds the reference; `fixtures/steering.cpp` produces it.

use butterbot_protocol::Drive;

/// Motor speeds of the C++ firmware: pairs (left, right) for y = -100..=100 (outer) and
/// x = -100..=100 (inner).
const REFERENCE: &[u8] = include_bytes!("fixtures/steering.bin");

#[test]
fn motor_speeds_match_the_cpp_firmware() {
    let mut expected = REFERENCE
        .chunks_exact(2)
        .map(|pair| (i8::from_le_bytes([pair[0]]), i8::from_le_bytes([pair[1]])));

    for y in -100..=100 {
        for x in -100..=100 {
            assert_eq!(
                Drive { x, y }.motor_speeds(),
                expected.next().unwrap(),
                "at ({x}, {y})"
            );
        }
    }

    assert_eq!(expected.next(), None);
}

#[test]
fn positions_beyond_the_range_of_the_joystick_stay_within_the_motor_range() {
    for (x, y) in [(127, 127), (-128, -128), (-128, 127), (0, -128), (127, 0)] {
        let (left, right) = Drive { x, y }.motor_speeds();

        assert!(
            (-100..=100).contains(&left) && (-100..=100).contains(&right),
            "at ({x}, {y})"
        );
    }
}
