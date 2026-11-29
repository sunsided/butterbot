//! Finding out which module is plugged in, after `ModuleService` of the C++ firmware.

use butterbot_behaviour::module::{Kind, Pins, message, phrase};
use butterbot_phrases::Phrase;

/// The inputs of the expander with a module plugged in: detection pin 9 low, pin 5 high,
/// and the address on pins 10 to 15.
fn expander(address: u16) -> u16 {
    address << 10 | 1 << 5
}

#[test]
fn a_module_is_plugged_in_when_the_first_detection_pin_is_low_and_the_second_high() {
    assert!(Pins::read(1 << 5, false).inserted);
    assert!(!Pins::read(0, false).inserted);
    assert!(!Pins::read(1 << 9 | 1 << 5, false).inserted);
    assert!(!Pins::read(1 << 9, false).inserted);
}

#[test]
fn the_address_is_on_the_six_highest_pins() {
    assert_eq!(Pins::read(expander(61), false).address, 61);
    assert_eq!(Pins::read(expander(16), false).address, 16);
    assert_eq!(Pins::read(1 << 10, false).address, 1);
    assert_eq!(Pins::read(1 << 15, false).address, 32);
}

#[test]
fn the_sub_address_is_on_expander_pins_8_and_7_and_the_sixth_control_pin() {
    assert_eq!(Pins::read(1 << 8, false).sub_address, 1);
    assert_eq!(Pins::read(1 << 7, false).sub_address, 2);
    assert_eq!(Pins::read(0, true).sub_address, 4);
    assert_eq!(Pins::read(1 << 8 | 1 << 7, true).sub_address, 7);
}

#[test]
fn modules_of_the_shared_address_differ_by_their_sub_address() {
    let kind = |sub_address| {
        Pins {
            inserted: true,
            address: 16,
            sub_address,
        }
        .kind(false)
    };

    assert_eq!(kind(0), Some(Kind::Motion));
    assert_eq!(kind(1), Some(Kind::Gas));
    assert_eq!(kind(2), Some(Kind::Infrared));
    assert_eq!(kind(3), Some(Kind::Led));
    assert_eq!(kind(4), Some(Kind::Perfboard));
    assert_eq!(kind(5), Some(Kind::Gas));
    assert_eq!(kind(6), None);
}

#[test]
fn the_temperature_module_has_its_own_address_and_must_answer() {
    let pins = Pins {
        inserted: true,
        address: 61,
        sub_address: 0,
    };

    assert!(pins.may_be_temp_hum());
    assert_eq!(pins.kind(true), Some(Kind::TempHum));
    assert_eq!(pins.kind(false), None);
    assert_eq!(Pins { address: 3, ..pins }.kind(true), None);
}

#[test]
fn the_controller_is_told_wording_kind_and_direction() {
    assert_eq!(message(4, Some(Kind::Led), true), [4, 2, 1]);
    assert_eq!(message(0, Some(Kind::Perfboard), false), [0, 6, 0]);
    assert_eq!(message(1, None, true), [1, 0, 1]);
}

#[test]
fn every_module_has_its_phrases() {
    assert_eq!(phrase(Some(Kind::Led), true), Phrase::LEDModuleInsert);
    assert_eq!(phrase(Some(Kind::Motion), false), Phrase::PIRModuleRemove);
    assert_eq!(phrase(None, true), Phrase::UnknownModuleInsert);
    assert_eq!(phrase(None, false), Phrase::UnknownModuleRemove);
}
