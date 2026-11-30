//! The buttons, after `ButtonInput` and `HomeScreen` of the C++ firmware.

use butterbot_controller::buttons::{Button, Context, Debounce, Edge, Effect, Home};
use butterbot_protocol::Command;

/// A screen with nothing on it and a robot that does nothing.
const QUIET: Context = Context {
    window: false,
    robot_idle: true,
};

#[test]
fn a_contact_counts_after_five_ms() {
    let mut button = Debounce::default();

    assert_eq!(button.read(true, 100), None);
    assert_eq!(button.read(true, 104), None);
    // A bounce starts the time over.
    assert_eq!(button.read(false, 105), None);
    assert_eq!(button.read(true, 106), None);
    assert_eq!(button.read(true, 111), Some(Edge::Press));
    assert_eq!(button.read(true, 200), None);
    assert_eq!(button.read(false, 300), None);
    assert_eq!(button.read(false, 305), Some(Edge::Release));
}

#[test]
fn poke_and_shut_up_send_at_once() {
    let mut home = Home::new();

    assert_eq!(
        home.on(Button::ShutUp, Edge::Press, 0, QUIET),
        [Effect::Send(Command::ShutUp)]
    );
    assert_eq!(home.on(Button::ShutUp, Edge::Release, 50, QUIET), []);
    assert_eq!(home.on(Button::Poke, Edge::Press, 100, QUIET), []);
    assert_eq!(
        home.on(Button::Poke, Edge::Release, 150, QUIET),
        [Effect::Send(Command::Poke)]
    );
}

#[test]
fn a_short_summon_press_makes_the_robot_listen_twice_at_most() {
    let mut home = Home::new();
    let tap = |home: &mut Home, at| {
        home.on(Button::Summon, Edge::Press, at, QUIET);
        home.on(Button::Summon, Edge::Release, at + 100, QUIET)
    };

    assert_eq!(tap(&mut home, 0), [Effect::Send(Command::Listen)]);
    assert_eq!(tap(&mut home, 1_000), [Effect::Send(Command::Listen)]);
    assert_eq!(tap(&mut home, 2_000), []);
    home.listening_over();
    assert_eq!(tap(&mut home, 3_000), [Effect::Send(Command::Listen)]);
}

#[test]
fn holding_summon_makes_the_robot_come() {
    let mut home = Home::new();

    home.on(Button::Summon, Edge::Press, 1_000, QUIET);
    assert_eq!(home.tick(1_200), []);
    assert_eq!(
        home.tick(1_250),
        [Effect::Hold {
            title: "Summon",
            fill_ms: 1_750
        }]
    );
    assert_eq!(home.tick(2_999), []);
    assert_eq!(home.tick(3_000), [Effect::Send(Command::Summon)]);
    assert_eq!(home.tick(3_100), []);
    // The release sends nothing more and takes the pop-up away.
    assert_eq!(
        home.on(Button::Summon, Edge::Release, 3_200, QUIET),
        [Effect::ClearPopup]
    );
}

#[test]
fn holding_summon_does_nothing_while_a_window_is_shown() {
    let mut home = Home::new();
    let busy = Context {
        window: true,
        robot_idle: false,
    };

    home.on(Button::Summon, Edge::Press, 0, busy);
    assert_eq!(home.tick(3_000), []);
    assert_eq!(home.on(Button::Summon, Edge::Release, 3_100, busy), []);
}

#[test]
fn holding_manual_override_starts_remote_control() {
    let mut home = Home::new();

    assert_eq!(
        home.on(Button::ManualOverride, Edge::Press, 0, QUIET),
        [Effect::Hold {
            title: "Connecting",
            fill_ms: 2_000
        }]
    );
    // Other buttons wait while the hold runs.
    assert_eq!(home.on(Button::ShutUp, Edge::Press, 500, QUIET), []);
    assert_eq!(home.tick(1_999), []);
    assert_eq!(home.tick(2_000), [Effect::ClearPopup, Effect::StartRemote]);
    assert!(home.awaits_remote());
    // Nothing works until the robot answers or 2 s passed.
    assert_eq!(home.on(Button::ShutUp, Edge::Press, 2_500, QUIET), []);
    assert_eq!(home.tick(4_000), []);
    assert!(!home.awaits_remote());
}

#[test]
fn manual_override_needs_an_idle_robot() {
    let mut home = Home::new();
    let busy = Context {
        window: false,
        robot_idle: false,
    };

    assert_eq!(home.on(Button::ManualOverride, Edge::Press, 0, busy), []);
    assert_eq!(home.tick(5_000), []);
}

#[test]
fn a_short_manual_override_press_leaves_a_hint() {
    let mut home = Home::new();

    home.on(Button::ManualOverride, Edge::Press, 0, QUIET);
    assert_eq!(
        home.on(Button::ManualOverride, Edge::Release, 200, QUIET),
        [Effect::Hint("Hold for RC")]
    );
    assert!(home.covers_screen());
    assert_eq!(home.tick(3_199), []);
    assert_eq!(home.tick(3_200), [Effect::ClearPopup]);

    // A longer press that is let go just ends.
    home.on(Button::ManualOverride, Edge::Press, 4_000, QUIET);
    assert_eq!(
        home.on(Button::ManualOverride, Edge::Release, 5_000, QUIET),
        [Effect::ClearPopup]
    );
    assert_eq!(home.tick(9_000), []);
}

#[test]
fn the_joystick_opens_the_list_and_another_button_closes_it() {
    let mut home = Home::new();

    assert_eq!(home.on(Button::Joystick, Edge::Press, 0, QUIET), []);
    assert_eq!(
        home.on(Button::Joystick, Edge::Release, 100, QUIET),
        [Effect::OpenActions]
    );
    // The press that closes the list does nothing else, and neither does its release.
    assert_eq!(
        home.on(Button::ShutUp, Edge::Press, 200, QUIET),
        [Effect::CloseActions]
    );
    assert_eq!(home.on(Button::ShutUp, Edge::Release, 300, QUIET), []);
    assert_eq!(
        home.on(Button::ShutUp, Edge::Press, 400, QUIET),
        [Effect::Send(Command::ShutUp)]
    );
}

#[test]
fn a_click_in_the_list_chooses() {
    let mut home = Home::new();

    home.on(Button::Joystick, Edge::Press, 0, QUIET);
    home.on(Button::Joystick, Edge::Release, 100, QUIET);

    // The release that opened the list chose nothing; the next click does.
    assert_eq!(home.on(Button::Joystick, Edge::Press, 200, QUIET), []);
    assert_eq!(
        home.on(Button::Joystick, Edge::Release, 300, QUIET),
        [Effect::ChooseAction]
    );

    // Once the list went, the joystick opens it again.
    home.actions_closed();
    home.on(Button::Joystick, Edge::Press, 400, QUIET);
    assert_eq!(
        home.on(Button::Joystick, Edge::Release, 500, QUIET),
        [Effect::OpenActions]
    );
}
