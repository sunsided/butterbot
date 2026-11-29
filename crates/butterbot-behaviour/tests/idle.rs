//! What the robot does on its own, after `IdleState` and `ObserveRoutine` of the C++
//! firmware.

use butterbot_behaviour::idle::{Routine, observation, pause_ms};
use butterbot_phrases::Phrase;
use butterbot_protocol::ActivityMode;
use butterbot_vision::object::Class;

#[test]
fn the_pause_depends_on_the_activity() {
    assert_eq!(pause_ms(ActivityMode::Off, 5), None);
    assert_eq!(pause_ms(ActivityMode::Active, 0), Some(60_000));
    assert_eq!(pause_ms(ActivityMode::Active, 239_999), Some(299_999));
    assert_eq!(pause_ms(ActivityMode::Active, 240_000), Some(60_000));
    assert_eq!(pause_ms(ActivityMode::Chill, 1), Some(300_001));
    assert_eq!(pause_ms(ActivityMode::Hyper, 44_999), Some(59_999));
}

#[test]
fn on_the_charger_the_robot_only_rambles_and_observes() {
    let picks: Vec<_> = (0..5).map(|random| Routine::pick(random, false)).collect();

    assert_eq!(picks[..4], [Some(Routine::Ramble); 4]);
    assert_eq!(picks[4], Some(Routine::Observe));
    assert_eq!(Routine::pick(5, false), Some(Routine::Ramble));
}

#[test]
fn off_the_charger_it_also_drives() {
    let picks: Vec<_> = (0..8).map(|random| Routine::pick(random, true)).collect();

    assert_eq!(picks[..4], [Some(Routine::Ramble); 4]);
    assert_eq!(picks[4], Some(Routine::Observe));
    assert_eq!(picks[5..7], [Some(Routine::Wander); 2]);
    assert_eq!(picks[7], Some(Routine::Person));
}

#[test]
fn an_observation_prefers_the_remark_on_a_pair() {
    assert_eq!(observation(&[]), Phrase::ObserveNone);
    assert_eq!(observation(&[Class::Mug]), Phrase::ObserveMug);
    assert_eq!(
        observation(&[Class::Mug, Class::Laptop]),
        Phrase::ObserveLaptopMug
    );
    assert_eq!(
        observation(&[Class::Laptop, Class::Mug]),
        Phrase::ObserveLaptopMug
    );
    assert_eq!(
        observation(&[Class::Plant, Class::Laptop]),
        Phrase::ObservePlantLaptop
    );
    // No remark on this pair: the first object alone.
    assert_eq!(observation(&[Class::Lamp, Class::Mug]), Phrase::ObserveLamp);
}
