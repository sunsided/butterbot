//! What the windows show, after `Components/HomeWindows` of the C++ firmware.

use butterbot_controller::windows::{Part, Window, describe, follows_updates};
use butterbot_phrases::Phrase;
use butterbot_protocol::{Action, Idle, Message, Scenario};

/// The window for an action with these details.
fn window(action: Action, payload: &[u8]) -> Option<Window> {
    describe(
        &Message {
            action,
            payload: payload.to_vec(),
        },
        0,
    )
}

#[test]
fn a_joke_shows_the_wording_the_robot_names() {
    let joke = window(Action::Scenario(Scenario::Joke), &[2]).unwrap();

    assert_eq!(joke.title, "Joke");
    assert_eq!(
        joke.parts,
        [Part::Text(Phrase::Joke.outputs()[2].shown().into())]
    );
}

#[test]
fn a_poke_takes_level_and_wording() {
    let poke = window(Action::Idle(Idle::Poke), &[1, 0]).unwrap();

    assert_eq!(
        poke.parts,
        [Part::Text(Phrase::PokeLvl2.outputs()[0].shown().into())]
    );
    // A level the controller does not know has no window.
    assert_eq!(window(Action::Idle(Idle::Poke), &[9, 0]), None);
}

#[test]
fn listening_shows_its_phase() {
    let phase = |phase| window(Action::Listen, &[phase]).unwrap().parts;

    assert_eq!(
        phase(0),
        [
            Part::Picture("listening.bin"),
            Part::Text("Listening... reluctantly".into())
        ]
    );
    assert_eq!(phase(1)[0], Part::Picture("listening-notunder.bin"));
    assert_eq!(phase(2)[0], Part::Picture("mute.bin"));
}

#[test]
fn a_missing_light_module_is_complained_about() {
    let on = window(Action::Scenario(Scenario::LedTurnOn), &[0, 0]).unwrap();
    let missing = window(Action::Scenario(Scenario::LedTurnOn), &[1, 1]).unwrap();

    assert_eq!(on.parts[0], Part::Picture("led-on.bin"));
    assert_eq!(
        missing.parts,
        [
            Part::Picture("module-unplugged.bin"),
            Part::Text(Phrase::LEDModuleMissingPhrases.outputs()[1].shown().into())
        ]
    );
}

#[test]
fn a_changed_setting_names_its_phrase() {
    let [low, high] = (Phrase::SettingsActivityChill as u16).to_le_bytes();
    let settings = window(Action::Idle(Idle::SettingsChange), &[low, high, 0]).unwrap();

    assert_eq!(settings.title, "Settings");
    assert_eq!(
        settings.parts,
        [Part::Text(
            Phrase::SettingsActivityChill.outputs()[0].shown().into()
        )]
    );
}

#[test]
fn the_battery_windows_show_what_the_robot_says() {
    let low = window(Action::Idle(Idle::BatteryLow), &[0, 1]).unwrap();

    assert_eq!(
        low.parts,
        [
            Part::Picture("battery-low.bin"),
            Part::Text(Phrase::BatteryLow.outputs()[0].spoken.into())
        ]
    );
}

#[test]
fn some_reports_have_no_window() {
    // The bar on top shows this one; a window for it would stay for good.
    assert_eq!(window(Action::Idle(Idle::ShutUp), &[1]), None);
    assert_eq!(window(Action::Idle(Idle::PhoneNotif), &[]), None);
    assert_eq!(window(Action::Idle(Idle::BatteryLevel), &[3, 0]), None);
    assert_eq!(window(Action::Scenario(Scenario::ReadNotifs), &[]), None);
}

#[test]
fn a_window_without_details_still_has_its_title() {
    let dice = window(Action::Scenario(Scenario::DiceRoll), &[]).unwrap();

    assert_eq!(dice.title, "Dice Roll");
    assert_eq!(dice.parts, []);
    // Too few details are no reason to fail.
    assert!(window(Action::Scenario(Scenario::Joke), &[]).is_some());
    assert!(window(Action::Scenario(Scenario::Joke), &[255]).is_some());
}

#[test]
fn moving_pictures_are_told_apart() {
    let dance = window(Action::Scenario(Scenario::Dance), &[]).unwrap();
    let strobe = window(Action::Scenario(Scenario::LedStrobe), &[0, 0]).unwrap();

    assert_eq!(dance.parts[0], Part::Movie("dance"));
    assert_eq!(strobe.parts[0], Part::Movie("led-strobing"));
}

#[test]
fn the_air_is_judged_by_command_and_on_its_own() {
    for action in [
        Action::Idle(Idle::Gas),
        Action::Scenario(Scenario::GasModule),
    ] {
        let picture = |details: &[u8]| window(action, details).unwrap().parts[0].clone();

        assert_eq!(picture(&[0, 1, 0]), Part::Picture("module-unplugged.bin"));
        assert_eq!(picture(&[0, 0, 1]), Part::Picture("air-good.bin"));
        assert_eq!(picture(&[0, 0, 0]), Part::Picture("air-bad.bin"));
    }
}

#[test]
fn the_alarm_tells_whether_it_is_armed() {
    let on = window(Action::Scenario(Scenario::IntruderDetectionOn), &[0, 0]).unwrap();
    let off = window(Action::Scenario(Scenario::IntruderDetectionOff), &[0, 0]).unwrap();
    let missing = window(Action::Scenario(Scenario::IntruderDetectionOn), &[0, 1]).unwrap();

    assert_eq!(on.parts[1], Part::Picture("intruder-yes.bin"));
    assert_eq!(off.parts[1], Part::Picture("intruder-no.bin"));
    assert_eq!(missing.parts[1], Part::Picture("module-unplugged.bin"));
}

#[test]
fn only_some_windows_take_new_details() {
    assert!(follows_updates(Action::Idle(Idle::Intruder)));
    assert!(follows_updates(Action::Scenario(Scenario::VoiceControl)));
    // A new wording would replace the joke the owner is reading.
    assert!(!follows_updates(Action::Scenario(Scenario::Joke)));
    assert!(!follows_updates(Action::Idle(Idle::Wander)));
}

#[test]
fn a_module_is_named_when_it_comes_and_mourned_when_it_goes() {
    let parts = |details: &[u8]| {
        window(Action::Idle(Idle::ModuleChange), details)
            .unwrap()
            .parts
    };

    assert_eq!(
        parts(&[0, 2, 1]),
        [
            Part::Picture("module-led.bin"),
            Part::Text("Light powers gained!".into())
        ]
    );
    assert_eq!(parts(&[0, 2, 0])[1], Part::Text("Lost a limb".into()));
    assert_eq!(parts(&[0, 0, 1])[0], Part::Picture("module-unplugged.bin"));
}

#[test]
fn the_eight_ball_listens_thinks_and_answers() {
    let parts = |details: &[u8]| {
        window(Action::Scenario(Scenario::EightBall), details)
            .unwrap()
            .parts
    };

    assert_eq!(parts(&[0, 0]), [Part::Picture("listening.bin")]);
    assert_eq!(parts(&[1, 0])[0], Part::Movie("8-ball-thinking"));
    assert_eq!(
        parts(&[2, 3]),
        [Part::Text(Phrase::EightBall.outputs()[3].shown().into())]
    );
}

#[test]
fn learning_a_remote_control_shows_its_steps() {
    let parts = |details: &[u8]| {
        window(Action::Scenario(Scenario::IrTrain), details)
            .unwrap()
            .parts
    };

    assert_eq!(parts(&[1, 0, 0])[0], Part::Movie("ir-scan"));
    assert_eq!(parts(&[3, 0, 0]), [Part::Picture("listening.bin")]);
    assert_eq!(parts(&[4, 0, 0])[0], Part::Picture("ir-saved.bin"));
    assert_eq!(parts(&[1, 0, 1])[0], Part::Picture("module-unplugged.bin"));
}

#[test]
fn looking_for_a_face_asks_to_come_closer() {
    let scanning = window(Action::Scenario(Scenario::FaceDetect), &[0]).unwrap();

    assert_eq!(scanning.parts.len(), 3);
    assert_eq!(scanning.parts[0], Part::Movie("face-scan"));
    assert!(follows_updates(Action::Scenario(Scenario::FaceDetect)));
}
