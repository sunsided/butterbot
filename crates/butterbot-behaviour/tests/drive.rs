//! Driving without the controller, after `MovementCommandRoutine`, the voice movement
//! routines and `WanderRoutine` of the C++ firmware.

use butterbot_behaviour::drive::{Move, Refusal, Surroundings, voice_move, wander};
use butterbot_phrases::Phrase;

#[test]
fn voice_commands_move_as_in_the_cpp_firmware() {
    let forward = Move {
        left: 100,
        right: 100,
        ms: 2_700,
    };
    let backward = Move {
        left: -100,
        right: -100,
        ms: 2_700,
    };
    let left = Move {
        left: -100,
        right: 100,
        ms: 1_700,
    };
    let right = Move {
        left: 100,
        right: -100,
        ms: 1_700,
    };
    let around = Move {
        left: -100,
        right: 100,
        ms: 4_000,
    };

    assert_eq!(voice_move(0), Some((Phrase::VoiceForward, forward)));
    assert_eq!(voice_move(1), Some((Phrase::VoiceBackward, backward)));
    assert_eq!(voice_move(2), Some((Phrase::VoiceTurnLeft, left)));
    assert_eq!(voice_move(3), Some((Phrase::VoiceTurnRight, right)));
    assert_eq!(voice_move(4), Some((Phrase::VoiceTurn180, around)));
    assert_eq!(voice_move(5), None);
}

#[test]
fn a_wander_is_a_turn_and_a_stretch() {
    // Turn first; 90 + 90 degrees; to the right; 500 + 1000 ms.
    let mut numbers = [1, 90, 1, 1_000].into_iter();
    let moves = wander(|| numbers.next().unwrap_or(0));

    assert_eq!(
        moves[0],
        Move {
            left: 100,
            right: -100,
            ms: 4_000
        }
    );
    assert_eq!(
        moves[1],
        Move {
            left: 100,
            right: 100,
            ms: 1_500
        }
    );

    // The other order, the least turn to the left, the shortest stretch.
    let moves = wander(|| 0);

    assert_eq!(
        moves[0],
        Move {
            left: 100,
            right: 100,
            ms: 500
        }
    );
    assert_eq!(
        moves[1],
        Move {
            left: -100,
            right: 100,
            ms: 2_000
        }
    );

    // The most of both.
    let mut numbers = [0, 270, 0, 2_000].into_iter();
    let moves = wander(|| numbers.next().unwrap_or(0));

    assert_eq!(moves[0].ms, 2_500);
    assert_eq!(moves[1].ms, 8_000);
}

#[test]
fn the_sensors_forbid_driving() {
    let clear = Surroundings {
        front_covered: Some(false),
        bottom_covered: Some(true),
    };
    let wall = Surroundings {
        front_covered: Some(true),
        ..clear
    };
    let edge = Surroundings {
        bottom_covered: Some(false),
        ..clear
    };

    assert!(!Surroundings::default().blocked(true));
    assert!(!clear.blocked(true));
    assert!(wall.blocked(false));
    assert!(wall.blocked(true));
    // The edge counts only when the sensor under the robot is trusted.
    assert!(edge.blocked(true));
    assert!(!edge.blocked(false));
}

#[test]
fn a_refusal_is_said_and_told() {
    assert_eq!(Refusal::Charging.phrase(), Phrase::CannotPerformPlugged);
    assert_eq!(Refusal::Unstable.phrase(), Phrase::CannotMove);
    assert_eq!(Refusal::Blocked.phrase(), Phrase::CannotMove);
    assert_eq!(Refusal::Charging.message(), Some([0]));
    assert_eq!(Refusal::Unstable.message(), Some([1]));
    assert_eq!(Refusal::Blocked.message(), None);
}
