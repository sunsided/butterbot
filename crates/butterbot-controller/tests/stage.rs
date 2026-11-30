//! The window of the home screen, after `HomeScreen::handleDataEvent` and
//! `HomeScreen::processQueue` of the C++ firmware.

use butterbot_controller::stage::{Change, Stage};
use butterbot_protocol::{Action, Idle, Message, Scenario};

/// A report with details.
fn report(action: Action, payload: &[u8]) -> Message {
    Message {
        action,
        payload: payload.to_vec(),
    }
}

/// A stage that shows the window of a joke since the time 0.
fn with_joke() -> Stage {
    let mut stage = Stage::new();
    let joke = report(Action::Scenario(Scenario::Joke), &[3]);

    assert_eq!(stage.report(joke.clone(), 0), None);
    assert_eq!(stage.tick(0), Some(Change::Show(joke)));
    stage.shown(0);

    stage
}

#[test]
fn a_new_action_gets_a_window() {
    let stage = with_joke();

    assert!(stage.has_window());
    assert!(stage.is_busy());
}

#[test]
fn the_same_action_updates_the_window() {
    let mut stage = with_joke();
    let again = report(Action::Scenario(Scenario::Joke), &[4]);

    assert_eq!(stage.report(again, 100), Some(Change::Update(vec![4])));
    assert_eq!(stage.tick(2_000), None);
}

#[test]
fn a_window_stays_a_second_before_the_next_one() {
    let mut stage = with_joke();
    let fact = report(Action::Scenario(Scenario::Fact), &[1]);

    stage.report(fact.clone(), 100);

    assert_eq!(stage.tick(999), None);
    assert_eq!(stage.tick(1_000), Some(Change::Show(fact)));
}

#[test]
fn an_update_for_a_waiting_report_replaces_its_details() {
    let mut stage = with_joke();

    stage.report(report(Action::Scenario(Scenario::Fact), &[1]), 100);
    assert_eq!(
        stage.report(report(Action::Scenario(Scenario::Fact), &[2]), 200),
        None
    );

    let shown = report(Action::Scenario(Scenario::Fact), &[2]);
    assert_eq!(stage.tick(1_000), Some(Change::Show(shown)));
}

#[test]
fn an_idle_robot_clears_the_window_after_three_seconds() {
    let mut stage = with_joke();

    stage.report(Message::new(Action::Idle(Idle::None)), 500);

    // The report is taken once the window is a second old; then the window has to be
    // three seconds old too.
    assert_eq!(stage.tick(1_000), None);
    assert_eq!(stage.tick(2_999), None);
    assert_eq!(stage.tick(3_000), Some(Change::Clear));
    assert!(!stage.is_busy());
    assert_eq!(stage.tick(3_100), None);
}

#[test]
fn a_new_action_right_after_idle_replaces_the_window_without_clearing() {
    let mut stage = with_joke();
    let fact = report(Action::Scenario(Scenario::Fact), &[1]);

    stage.report(Message::new(Action::Idle(Idle::None)), 500);
    assert_eq!(stage.tick(1_000), None);
    stage.report(fact.clone(), 1_050);

    assert_eq!(stage.tick(1_100), Some(Change::Show(fact)));
}

#[test]
fn a_new_phase_of_listening_is_a_new_window() {
    let mut stage = Stage::new();
    let listening = report(Action::Listen, &[0]);
    let not_understood = report(Action::Listen, &[1]);

    stage.report(listening.clone(), 0);
    assert_eq!(stage.tick(0), Some(Change::Show(listening.clone())));
    stage.shown(0);

    assert_eq!(stage.report(listening, 100), Some(Change::Update(vec![0])));
    assert_eq!(stage.report(not_understood.clone(), 200), None);
    assert_eq!(stage.tick(1_000), Some(Change::Show(not_understood)));
}

#[test]
fn battery_and_settings_reports_make_no_window() {
    let mut stage = Stage::new();

    stage.report(report(Action::Idle(Idle::BatteryLevel), &[4, 0]), 0);
    stage.report(report(Action::Idle(Idle::SettingsSync), &[1, 1, 2]), 0);

    assert!(!stage.is_busy());
    assert_eq!(stage.tick(0), None);
}

#[test]
fn the_oldest_waiting_report_goes_when_seventeen_wait() {
    let mut stage = with_joke();

    // Seventeen changes of action while the window may not be replaced yet.
    for round in 0..17 {
        let scenario = if round % 2 == 0 {
            Scenario::Fact
        } else {
            Scenario::Joke
        };
        stage.report(report(Action::Scenario(scenario), &[round]), 10);
    }

    // The first one, with the details 0, is gone.
    let second = report(Action::Scenario(Scenario::Joke), &[1]);
    assert_eq!(stage.tick(1_000), Some(Change::Show(second)));
}

#[test]
fn some_actions_have_no_window() {
    use butterbot_controller::stage::makes_window;
    use butterbot_protocol::{Action, Idle, Scenario};

    assert!(makes_window(Action::Idle(Idle::Poke)));
    assert!(makes_window(Action::Listen));
    assert!(makes_window(Action::Scenario(Scenario::Joke)));
    // The bar on top shows this one; a window for it would stay for good.
    assert!(!makes_window(Action::Idle(Idle::ShutUp)));
    assert!(!makes_window(Action::Idle(Idle::PhoneNotif)));
    assert!(!makes_window(Action::Scenario(Scenario::ReadNotifs)));
}
