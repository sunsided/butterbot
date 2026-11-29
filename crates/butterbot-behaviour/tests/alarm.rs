//! The alarm module, after `RM_MotionSensor` and the intruder routines of the C++ firmware.

use butterbot_behaviour::alarm::{Sensor, command_phrase, indicator, intruder_phrase, message};
use butterbot_phrases::Phrase;

#[test]
fn a_change_counts_after_the_sensor_was_quiet() {
    let mut sensor = Sensor::new(false);

    assert_eq!(sensor.update(false, 0), None);
    assert_eq!(sensor.update(true, 100), None);
    assert_eq!(sensor.update(true, 299), None);
    assert_eq!(sensor.update(true, 300), Some(true));
    assert_eq!(sensor.update(true, 1_000), None);
    assert_eq!(sensor.update(false, 2_000), None);
    assert_eq!(sensor.update(false, 2_200), Some(false));
}

#[test]
fn a_flicker_is_no_change() {
    let mut sensor = Sensor::new(false);

    sensor.update(true, 100);
    // Back before the time is up: the wait starts over, and nothing changed in the end.
    assert_eq!(sensor.update(false, 200), None);
    assert_eq!(sensor.update(false, 400), None);
    assert_eq!(sensor.update(false, 5_000), None);
}

#[test]
fn the_indicator_shows_the_state() {
    assert!(!indicator(false, None));
    assert!(!indicator(false, Some(0)));
    assert!(indicator(true, None));
    assert!(indicator(true, Some(0)));
    assert!(indicator(true, Some(499)));
    assert!(!indicator(true, Some(500)));
    assert!(indicator(true, Some(1_000)));
}

#[test]
fn phrases_and_messages() {
    assert_eq!(intruder_phrase(true), Phrase::IntruderYes);
    assert_eq!(intruder_phrase(false), Phrase::IntruderNo);
    assert_eq!(command_phrase(true, false), Phrase::IntruderDetectionOn);
    assert_eq!(command_phrase(false, false), Phrase::IntruderDetectionOff);
    assert_eq!(command_phrase(true, true), Phrase::PIRModuleMissing);
    assert_eq!(message(2, true), [2, 1]);
    assert_eq!(message(0, false), [0, 0]);
}
