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
            Part::Picture("listening.bin".into()),
            Part::Text("Listening... reluctantly".into())
        ]
    );
    assert_eq!(phase(1)[0], Part::Picture("listening-notunder.bin".into()));
    assert_eq!(phase(2)[0], Part::Picture("mute.bin".into()));
}

#[test]
fn a_missing_light_module_is_complained_about() {
    let on = window(Action::Scenario(Scenario::LedTurnOn), &[0, 0]).unwrap();
    let missing = window(Action::Scenario(Scenario::LedTurnOn), &[1, 1]).unwrap();

    assert_eq!(on.parts[0], Part::Picture("led-on.bin".into()));
    assert_eq!(
        missing.parts,
        [
            Part::Picture("module-unplugged.bin".into()),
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
            Part::Picture("battery-low.bin".into()),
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
fn too_few_details_are_no_reason_to_fail() {
    for &scenario in Scenario::ALL {
        for length in 0..8 {
            let _ = window(Action::Scenario(scenario), &vec![255; length]);
            let _ = window(Action::Scenario(scenario), &vec![1; length]);
        }
    }

    for &idle in Idle::ALL {
        for length in 0..8 {
            let _ = window(Action::Idle(idle), &vec![255; length]);
        }
    }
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

        assert_eq!(
            picture(&[0, 1, 0]),
            Part::Picture("module-unplugged.bin".into())
        );
        assert_eq!(picture(&[0, 0, 1]), Part::Picture("air-good.bin".into()));
        assert_eq!(picture(&[0, 0, 0]), Part::Picture("air-bad.bin".into()));
    }
}

#[test]
fn the_alarm_tells_whether_it_is_armed() {
    let on = window(Action::Scenario(Scenario::IntruderDetectionOn), &[0, 0]).unwrap();
    let off = window(Action::Scenario(Scenario::IntruderDetectionOff), &[0, 0]).unwrap();
    let missing = window(Action::Scenario(Scenario::IntruderDetectionOn), &[0, 1]).unwrap();

    assert_eq!(on.parts[1], Part::Picture("intruder-yes.bin".into()));
    assert_eq!(off.parts[1], Part::Picture("intruder-no.bin".into()));
    assert_eq!(
        missing.parts[1],
        Part::Picture("module-unplugged.bin".into())
    );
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
            Part::Picture("module-led.bin".into()),
            Part::Text("Light powers gained!".into())
        ]
    );
    assert_eq!(parts(&[0, 2, 0])[1], Part::Text("Lost a limb".into()));
    assert_eq!(
        parts(&[0, 0, 1])[0],
        Part::Picture("module-unplugged.bin".into())
    );
}

#[test]
fn the_eight_ball_listens_thinks_and_answers() {
    let parts = |details: &[u8]| {
        window(Action::Scenario(Scenario::EightBall), details)
            .unwrap()
            .parts
    };

    assert_eq!(parts(&[0, 0]), [Part::Picture("listening.bin".into())]);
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
    assert_eq!(parts(&[3, 0, 0]), [Part::Picture("listening.bin".into())]);
    assert_eq!(parts(&[4, 0, 0])[0], Part::Picture("ir-saved.bin".into()));
    assert_eq!(
        parts(&[1, 0, 1])[0],
        Part::Picture("module-unplugged.bin".into())
    );
}

#[test]
fn looking_for_a_face_asks_to_come_closer() {
    let scanning = window(Action::Scenario(Scenario::FaceDetect), &[0]).unwrap();

    assert_eq!(scanning.parts.len(), 3);
    assert_eq!(scanning.parts[0], Part::Movie("face-scan"));
    assert!(follows_updates(Action::Scenario(Scenario::FaceDetect)));
}

#[test]
fn one_die_shows_its_face_and_more_show_the_sum() {
    let parts = |details: &[u8]| {
        window(Action::Scenario(Scenario::DiceRoll), details)
            .unwrap()
            .parts
    };

    // Phase 3 is the result; kind 1 is the die with six sides, 5 the one with twenty.
    assert_eq!(
        parts(&[3, 1, 1, 0, 4, 0])[1],
        Part::Picture("d6-4.bin".into())
    );
    assert_eq!(
        parts(&[3, 5, 1, 0, 7, 0])[1],
        Part::Picture("d20-07.bin".into())
    );
    assert_eq!(
        parts(&[3, 5, 3, 0, 41, 0])[1..],
        [Part::Text("3 x d20".into()), Part::Text("41".into())]
    );
    // The die with a hundred sides has no pictures.
    assert_eq!(
        parts(&[3, 6, 1, 0, 0x2c, 0x01])[1],
        Part::Text("1 x d100".into())
    );
    assert_eq!(parts(&[2, 7, 0, 0, 0, 0])[1], Part::Movie("roll"));
}

#[test]
fn the_time_is_read_from_the_clock_of_the_robot() {
    let mut details = [0; 40];

    assert_eq!(
        window(Action::Scenario(Scenario::CurrentTime), &details)
            .unwrap()
            .parts[0],
        Part::Picture("time-no.bin".into())
    );

    details[0] = 1;
    details[8] = 5;
    details[12] = 9;
    assert_eq!(
        window(Action::Scenario(Scenario::CurrentTime), &details)
            .unwrap()
            .parts[0],
        Part::Clock("9:05".into())
    );
}

#[test]
fn the_climate_shows_humidity_and_temperature() {
    let [low, high] = (-4_i16).to_le_bytes();
    let parts = window(
        Action::Scenario(Scenario::TempHumModule),
        &[0, 0, low, high, 40, 0],
    )
    .unwrap()
    .parts;

    assert_eq!(
        parts,
        [
            Part::Row(vec![
                Part::Picture("humidity.bin".into()),
                Part::Text("40%".into())
            ]),
            Part::Row(vec![
                Part::Picture("temperature.bin".into()),
                Part::Text("-4C".into())
            ]),
        ]
    );
    assert_eq!(
        window(
            Action::Scenario(Scenario::TempHumModule),
            &[0, 1, 0, 0, 0, 0]
        )
        .unwrap()
        .parts,
        [Part::Text("Temp module missing!".into())]
    );
}

#[test]
fn the_song_shows_what_the_phone_tells() {
    let mut details = vec![0, 4];

    details.extend_from_slice(b"Song");
    details.extend_from_slice(&[0, 5]);
    details.extend_from_slice(b"Album");

    let parts = window(Action::Scenario(Scenario::PhoneWhatsPlaying), &details)
        .unwrap()
        .parts;

    // No artist, no row for one.
    assert_eq!(
        parts[1..],
        [
            Part::Row(vec![
                Part::Picture("music-song.bin".into()),
                Part::Marquee("Song".into())
            ]),
            Part::Row(vec![
                Part::Picture("music-album.bin".into()),
                Part::Marquee("Album".into())
            ]),
        ]
    );
    assert_eq!(
        window(Action::Scenario(Scenario::PhoneWhatsPlaying), &[0, 0, 0, 0])
            .unwrap()
            .parts[0],
        Part::Picture("music-no.bin".into())
    );
}

#[test]
fn seen_objects_are_named() {
    let Part::Text(two) = window(Action::Scenario(Scenario::WhatsThis), &[0, 0, 0, 2, 6, 99])
        .unwrap()
        .parts
        .remove(0)
    else {
        panic!("no sentence");
    };

    assert!(two.contains("mug") && two.contains("something"), "{two}");
    assert!(!two.contains("%s"), "{two}");
}

#[test]
fn notifications_are_counted_never_shown() {
    let parts = |details: &[u8]| {
        window(Action::Scenario(Scenario::PhoneListNotifs), details)
            .unwrap()
            .parts
    };

    assert_eq!(
        parts(&[1, 0, 7, 7])[0],
        Part::Row(vec![
            Part::Picture("notif-general.bin".into()),
            Part::Text("7".into())
        ])
    );
    assert_eq!(
        parts(&[3, 0, 7, 2])[0],
        Part::Row(vec![
            Part::Picture("notif-general.bin".into()),
            Part::Text("2".into())
        ])
    );
}
