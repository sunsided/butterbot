//! The joystick, after `Joystick::mapSample` and `RCScreen::loop` of the C++ firmware.

use butterbot_controller::joystick::{Axis, Joystick, Sender, Travel};
use butterbot_protocol::Drive;

#[test]
fn an_axis_maps_readings_to_percent() {
    let fresh = |reading| Axis::default().read(reading);

    assert_eq!(fresh(2_048), 0);
    // 14 % of the range is inside the dead zone, 15 % is the first step outside.
    assert_eq!(fresh(2_048 + 300), 0);
    assert_eq!(fresh(2_048 + 308), 23);
    assert_eq!(fresh(2_048 - 308), -23);
    // 65 % of the range and more is full deflection.
    assert_eq!(fresh(2_048 + 1_332), 100);
    assert_eq!(fresh(4_095), 100);
    assert_eq!(fresh(0), -100);
}

#[test]
fn an_axis_reaches_full_deflection_at_the_ends_of_its_travel() {
    let travel = Travel {
        low: 1_100,
        rest: 2_200,
        high: 2_700,
    };
    let fresh = |reading| Axis::new(travel).read(reading);

    assert!(travel.is_valid());
    assert_eq!(fresh(2_200), 0);
    assert_eq!(fresh(2_700), 100);
    assert_eq!(fresh(1_100), -100);
    // Half of the way to either end, cut to whole steps of a sixty-fifth.
    assert_eq!(fresh(2_450), 49);
    assert_eq!(fresh(1_650), -49);
    assert!(
        !Travel {
            rest: 3_000,
            ..travel
        }
        .is_valid()
    );
}

#[test]
fn readings_are_smoothed() {
    let mut axis = Axis::default();

    assert_eq!(axis.read(2_048), 0);
    // Three tenths of the way to full deflection: 29 % of the range in whole percent, 44 % of the travel.
    assert_eq!(axis.read(4_095), 44);
}

#[test]
fn the_horizontal_axis_is_mirrored() {
    let position = Joystick::default().read(4_095, 4_095);

    assert_eq!(position, Drive { x: -100, y: 100 });
}

#[test]
fn a_position_is_sent_when_it_changed_and_not_too_often() {
    let mut sender = Sender::new();
    let rest = Drive { x: 0, y: 0 };
    let forward = Drive { x: 0, y: 100 };

    assert_eq!(sender.due(rest, 0), None);
    assert_eq!(sender.due(forward, 10), Some(forward));
    assert_eq!(sender.due(forward, 500), None);
    assert_eq!(sender.due(rest, 100), None);
    assert_eq!(sender.due(rest, 110), Some(rest));
}
