//! The way to the robot, after `BLE::GAP`, `BLE::Client` and `Com` of the C++ firmware.

use butterbot_controller::link::{Action, Event, Link, Status, is_robot};

/// Feeds the events and returns what the link asked for.
fn run(link: &mut Link, events: &[Event]) -> Vec<Option<Action>> {
    events.iter().map(|&event| link.on(event)).collect()
}

/// A link that saw the robot and connected to it.
fn connecting() -> Link {
    let mut link = Link::new();

    run(
        &mut link,
        &[
            Event::Connect,
            Event::ScanReady,
            Event::Found,
            Event::ScanEnded,
        ],
    );

    link
}

#[test]
fn only_the_robot_is_the_robot() {
    assert!(is_robot(b"CircuitMess Butter Bot"));
    assert!(!is_robot(b"C"));
    assert!(!is_robot(b""));
    assert!(!is_robot(b"CircuitMess Bit"));
}

#[test]
fn the_link_comes_up_step_by_step() {
    let mut link = Link::new();

    assert_eq!(
        run(
            &mut link,
            &[
                Event::Connect,
                Event::ScanReady,
                Event::Found,
                Event::ScanEnded,
                // Stopping the scan and its timeout may both report the end.
                Event::ScanEnded,
                Event::LinkUp,
                Event::Opened,
                Event::MtuSet,
                Event::Searched,
                Event::Registered,
                Event::Secured,
            ]
        ),
        [
            Some(Action::SetScan),
            Some(Action::StartScan),
            Some(Action::StopScan),
            Some(Action::Open),
            None,
            Some(Action::Encrypt),
            Some(Action::AskMtu),
            Some(Action::Search),
            Some(Action::Register),
            None,
            Some(Action::Subscribe),
        ]
    );
    assert!(link.is_ready());
}

#[test]
fn encryption_may_finish_before_the_search() {
    let mut link = connecting();

    assert_eq!(
        run(&mut link, &[Event::LinkUp, Event::Secured, Event::Opened]),
        [Some(Action::Encrypt), None, Some(Action::AskMtu)]
    );
    assert!(!link.is_ready());
    assert_eq!(
        run(
            &mut link,
            &[Event::MtuSet, Event::Searched, Event::Registered]
        ),
        [
            Some(Action::Search),
            Some(Action::Register),
            Some(Action::Subscribe)
        ]
    );
    // Only once.
    assert_eq!(link.on(Event::Registered), None);
}

#[test]
fn a_scan_without_the_robot_fails() {
    let mut link = Link::new();

    assert_eq!(
        run(
            &mut link,
            &[Event::Connect, Event::ScanReady, Event::ScanEnded]
        ),
        [
            Some(Action::SetScan),
            Some(Action::StartScan),
            Some(Action::Tell(Status::Failed))
        ]
    );
    // And the controller can look again.
    assert_eq!(link.on(Event::Connect), Some(Action::SetScan));
}

#[test]
fn a_device_nobody_asked_for_is_dropped() {
    let mut link = Link::new();

    assert_eq!(link.on(Event::LinkUp), Some(Action::Drop));
    link.on(Event::Connect);
    assert_eq!(link.on(Event::LinkUp), Some(Action::Drop));
}

#[test]
fn a_link_that_goes_is_lost_or_failed() {
    let mut link = connecting();

    assert_eq!(link.on(Event::Closed), Some(Action::Tell(Status::Failed)));
    // The radio reports the end twice; the second report says nothing.
    assert_eq!(link.on(Event::Closed), None);

    let mut link = connecting();

    run(
        &mut link,
        &[Event::LinkUp, Event::Registered, Event::Secured],
    );
    assert_eq!(link.on(Event::Closed), Some(Action::Tell(Status::Lost)));
    assert!(!link.is_ready());
}
