//! The gas module, after `RM_CO2Sensor` and `GasModuleRoutine` of the C++ firmware.

use butterbot_behaviour::gas::{is_ok, message, phrase};
use butterbot_phrases::Phrase;

#[test]
fn the_air_is_good_above_the_threshold() {
    assert!(!is_ok(0));
    assert!(!is_ok(1_100));
    assert!(is_ok(1_101));
}

#[test]
fn phrases_and_messages() {
    assert_eq!(phrase(None), Phrase::GasModuleMissing);
    assert_eq!(phrase(Some(true)), Phrase::AirQualityOK);
    assert_eq!(phrase(Some(false)), Phrase::AirQualityBad);
    assert_eq!(message(4, None), [4, 1, 0]);
    assert_eq!(message(1, Some(true)), [1, 0, 1]);
    assert_eq!(message(2, Some(false)), [2, 0, 0]);
}
