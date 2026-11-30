//! Looking for a person, after `PersonRoutine` and `SummonEventRoutine` of the C++
//! firmware.

use butterbot_behaviour::drive::Move;
use butterbot_behaviour::seek::{
    Outcome, Summon, approach, greeting, greeting_message, steer, turn,
};
use butterbot_phrases::Phrase;

#[test]
fn the_robot_turns_towards_the_face() {
    assert_eq!(steer(0.5), None);
    assert_eq!(steer(0.36), None);
    assert_eq!(steer(0.64), None);
    // A face on the right of the picture is to the right of the robot.
    assert_eq!(steer(0.7), Some((60, -60)));
    assert_eq!(steer(0.2), Some((-60, 60)));
}

#[test]
fn turns_and_the_approach_follow_the_cpp_firmware() {
    assert_eq!(
        turn(true),
        Move {
            left: 100,
            right: -100,
            ms: 1_000
        }
    );
    assert_eq!(
        turn(false),
        Move {
            left: -100,
            right: 100,
            ms: 1_000
        }
    );
    assert_eq!(
        approach(0),
        Move {
            left: 100,
            right: 100,
            ms: 1_000
        }
    );
    assert_eq!(approach(1_000).ms, 2_000);
    assert_eq!(approach(1_001).ms, 1_000);
}

#[test]
fn the_controller_is_told_as_by_the_cpp_firmware() {
    assert_eq!(Summon::Start.message(2), [0, 2]);
    assert_eq!(Summon::Interrupted.message(0), [5, 0]);
    assert_eq!(Summon::from(Outcome::Found { known: false }), Summon::Found);
    assert_eq!(
        Summon::from(Outcome::NotFound).phrase(),
        Phrase::SummonNotFound
    );
    assert_eq!(Summon::Unsafe.phrase(), Phrase::CannotMove);

    assert_eq!(greeting(true), Phrase::PersonOwnerGreeting);
    assert_eq!(greeting(false), Phrase::PersonStrangerGreeting);
    assert_eq!(greeting_message(true, 3), [3, 1]);
}
