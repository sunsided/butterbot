//! The battery gauge, after `Battery` and `Hysteresis` of the C++ firmware.

use butterbot_behaviour::battery::{Charge, Gauge, Level, Remark, ShutdownReason, status_message};

/// The ADC reading in mV for a charge in percent, on an uncalibrated board.
fn reading(percent: f32) -> f32 {
    (3_550.0 + percent * 5.5 - 50.0) / 4.0
}

#[test]
fn a_fresh_reading_gives_charge_and_level() {
    let mut gauge = Gauge::new();

    assert!((gauge.read(reading(50.0), true) - 50.0).abs() < 0.01);
    assert_eq!(gauge.level(), Level::Mid);
    assert!((gauge.read(reading(100.0), true) - 100.0).abs() < 0.01);
    assert_eq!(gauge.level(), Level::Full);
    assert!(gauge.read(0.0, true).abs() < 0.01);
    assert_eq!(gauge.level(), Level::Critical);
    // More than full is full.
    assert!((gauge.read(2_000.0, true) - 100.0).abs() < 0.01);
}

#[test]
fn readings_are_smoothed() {
    let mut gauge = Gauge::new();

    gauge.read(reading(50.0), true);

    // A fifth of the way to the new reading.
    assert!((gauge.read(reading(100.0), false) - 60.0).abs() < 0.01);
}

#[test]
fn the_level_changes_only_past_the_margin() {
    let mut gauge = Gauge::new();

    gauge.read(reading(20.5), true);
    assert_eq!(gauge.level(), Level::Low);

    // 12 % is under the limit of 15, but within the margin of 3.
    for _ in 0..100 {
        gauge.read(reading(12.5), false);
    }

    assert_eq!(gauge.level(), Level::Low);

    for _ in 0..100 {
        gauge.read(reading(11.5), false);
    }

    assert_eq!(gauge.level(), Level::VeryLow);

    // And back up only past 15 + 3.
    for _ in 0..100 {
        gauge.read(reading(17.5), false);
    }

    assert_eq!(gauge.level(), Level::VeryLow);
}

#[test]
fn calibration_corrects_the_readings() {
    let mut gauge = Gauge::new();

    // The reference reads 2400 mV instead of 2500: every reading is 100 mV low.
    gauge.calibrate(600.0);

    assert!((gauge.read(reading(50.0) - 25.0, true) - 50.0).abs() < 0.01);
}

#[test]
fn the_controller_is_told_level_and_charger() {
    assert_eq!(status_message(Level::Full, Charge::Charging), [6, 1]);
    assert_eq!(status_message(Level::Critical, Charge::Unplugged), [0, 0]);
    assert_eq!(Remark::Low.message(2), [2, 1]);
    assert_eq!(Remark::Charging.message(0), [0, 2]);
    assert_eq!(Remark::ChargingFull.message(1), [1, 3]);
}

#[test]
fn the_controller_is_told_why_the_robot_goes() {
    assert_eq!(ShutdownReason::Command.message(3), [3, 0]);
    assert_eq!(ShutdownReason::Battery.message(1), [1, 1]);
}

#[test]
fn the_controller_measures_with_its_own_numbers() {
    let mut gauge = Gauge::controller();

    // 3950 mV at the battery is the middle between 3600 and 4300 mV; 80 mV are added.
    assert!((gauge.read((3_950.0 - 80.0) / 4.0, true) - 50.0).abs() < 0.01);
    assert_eq!(gauge.level(), Level::Mid);
    // A tenth of the way to the new reading.
    assert!((gauge.read((4_300.0 - 80.0) / 4.0, false) - 55.0).abs() < 0.01);
}
