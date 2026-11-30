//! The action list, after `ScenarioMapping.h` and `Com::sendScenario` of the C++ firmware.

use butterbot_controller::actions::{Choice, ENTRIES, Menu};
use butterbot_protocol::Drive;

#[test]
fn an_entry_becomes_the_command_of_the_cpp_firmware() {
    let d20 = ENTRIES
        .iter()
        .find(|entry| entry.name == "Roll a D20")
        .unwrap();

    // Ctrl::Scenario is 8, BB::Action::Scenario::DiceRoll is 7, DiceType::D20 is 6.
    assert_eq!(d20.command().encode(), [8, 0, 0, 0, 7, 0, 0, 0, 6]);
}

#[test]
fn the_list_has_the_order_of_the_cpp_firmware() {
    assert_eq!(ENTRIES.len(), 53);
    assert_eq!(ENTRIES[0].name, "Fact");
    assert_eq!(ENTRIES[52].name, "Activity Hyper");
}

/// The joystick pushed this far forward.
fn pushed(y: i8) -> Drive {
    Drive { x: 0, y }
}

#[test]
fn an_entry_tells_what_to_say() {
    assert!(
        ENTRIES[0]
            .phrases()
            .starts_with("tell me a fact \\ give me a fact \\ ")
    );

    // Every entry can be asked for by voice, and no way to say it comes twice in a row.
    for entry in ENTRIES {
        let phrases = entry.phrases();
        let ways: Vec<_> = phrases.split(" \\ ").collect();

        assert!(!phrases.is_empty(), "{}", entry.name);
        assert!(
            ways.windows(2).all(|pair| pair[0] != pair[1]),
            "{}",
            entry.name
        );
    }
}

#[test]
fn the_joystick_moves_through_the_list_and_around_its_ends() {
    let mut menu = Menu::new(0);

    assert_eq!(menu.choice(), Choice::Settings);
    assert_eq!(menu.steer(pushed(-100), 0), Some(1));
    assert_eq!(menu.choice(), Choice::Entry(ENTRIES[0]));
    // Not far enough, and let go.
    assert_eq!(menu.steer(pushed(-39), 10), None);
    assert_eq!(menu.steer(pushed(100), 20), Some(0));
    assert_eq!(menu.steer(pushed(0), 30), None);
    assert_eq!(menu.steer(pushed(40), 40), Some(53));
    assert_eq!(menu.choice(), Choice::Entry(ENTRIES[52]));
}

#[test]
fn a_held_joystick_moves_on_by_itself() {
    let mut menu = Menu::new(0);

    assert_eq!(menu.steer(pushed(-100), 1_000), Some(1));
    assert_eq!(menu.steer(pushed(-100), 1_449), None);
    assert_eq!(menu.steer(pushed(-100), 1_450), Some(2));
    assert_eq!(menu.steer(pushed(-100), 1_549), None);
    assert_eq!(menu.steer(pushed(-100), 1_550), Some(3));
    // Turning round starts anew.
    assert_eq!(menu.steer(pushed(100), 1_560), Some(2));
    assert_eq!(menu.steer(pushed(100), 1_700), None);
}

#[test]
fn a_joystick_pushed_sideways_moves_nothing() {
    let mut menu = Menu::new(5);

    assert_eq!(menu.steer(Drive { x: 60, y: -100 }, 0), None);
    assert_eq!(menu.index(), 5);
    // A list that became shorter keeps its place in range.
    assert_eq!(Menu::new(1_000).index(), 53);
}
