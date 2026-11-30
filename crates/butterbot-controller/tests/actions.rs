//! The action list, after `ScenarioMapping.h` and `Com::sendScenario` of the C++ firmware.

use butterbot_controller::actions::ENTRIES;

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
