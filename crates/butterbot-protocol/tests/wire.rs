//! Checks the wire format against the compiler of the robot and against itself.
//!
//! `fixtures/layout.txt` holds sizes, offsets and enumerator values of the C++ structs as the
//! Xtensa compiler lays them out; `fixtures/layout.cpp` produces it.

use butterbot_protocol::{
    Action, ActivityMode, BottomSensorMode, Command, Drive, FrontSensorMode, HEADER_LEN, Idle,
    Message, Network, Rc, Scenario, Settings, State, TooLong,
};

/// The layout facts from the Xtensa compiler.
const LAYOUT: &str = include_str!("fixtures/layout.txt");

/// Looks up a number of the layout fixture.
fn layout(name: &str) -> usize {
    LAYOUT
        .lines()
        .filter_map(|line| line.split_once(' '))
        .find(|(key, _)| *key == name)
        .unwrap_or_else(|| panic!("no {name} in the layout"))
        .1
        .parse()
        .unwrap()
}

/// The numbers of the commands, in order.
fn commands() -> Vec<Command> {
    let network = Network {
        ssid: *b"ButterBot-12\0\0\0\0",
        password: *b"0123456789abcdef",
    };
    let settings = Settings {
        front_sensor: FrontSensorMode::On,
        bottom_sensor: BottomSensorMode::Reduced,
        activity: ActivityMode::Hyper,
    };

    vec![
        Command::EnterRc(network),
        Command::ExitRc,
        Command::Listen,
        Command::Summon,
        Command::ShutUp,
        Command::Poke,
        Command::Drive(Drive { x: -100, y: 37 }),
        Command::RcSound,
        Command::Scenario(Scenario::DiceRoll, 3),
        Command::Settings(settings),
    ]
}

#[test]
fn header_has_the_layout_of_the_robot() {
    assert_eq!(HEADER_LEN, layout("bb_size"));
    assert_eq!(layout("bb_state_offset"), 0);
    assert_eq!(layout("bb_action_offset"), 4);
    assert_eq!(layout("bb_data_size_offset"), 8);
    assert_eq!(layout("bb_state_size"), 4);
    assert_eq!(layout("bb_action_size"), 4);
    assert_eq!(layout("bb_data_size_size"), 4);
}

#[test]
fn enums_have_the_numbers_of_the_robot() {
    assert_eq!(State::Rc as usize, layout("state_rc"));
    assert_eq!(Idle::SettingsSync as usize, layout("idle_settings_sync"));
    assert_eq!(
        Scenario::SettingsActivity as usize,
        layout("scenario_settings_activity")
    );
    assert_eq!(Rc::FeedStatus as usize, layout("rc_feed_status"));
    assert_eq!(commands().len() - 1, layout("command_settings"));
}

#[test]
fn commands_have_the_layout_of_the_robot() {
    let command = layout("command_size");
    let lengths: Vec<usize> = commands()
        .iter()
        .map(|command| command.encode().len())
        .collect();

    assert_eq!(layout("ctrl_size"), command);
    assert_eq!(lengths[0], command + layout("rc_size"));
    assert_eq!(lengths[1], command);
    assert_eq!(lengths[6], command + layout("drive_size"));
    assert_eq!(
        lengths[8],
        command + layout("scenario_size") + layout("scenario_data_size")
    );
    assert_eq!(lengths[9], command + layout("settings_size"));

    assert_eq!(layout("rc_ssid_offset"), 0);
    assert_eq!(layout("rc_password_offset"), Network::FIELD_LEN);
    assert_eq!((layout("drive_x_offset"), layout("drive_y_offset")), (0, 1));
    assert_eq!(layout("settings_front_offset"), 0);
    assert_eq!(layout("settings_bottom_offset"), 1);
    assert_eq!(layout("settings_activity_offset"), 2);
    assert_eq!(Settings::LEN, layout("settings_sync_size"));
}

#[test]
fn commands_have_their_numbers_and_survive_a_round_trip() {
    for (number, command) in commands().iter().enumerate() {
        let bytes = command.encode();

        assert_eq!(bytes[..4], u32::try_from(number).unwrap().to_le_bytes());
        assert_eq!(Command::decode(&bytes), Some(*command));
    }
}

#[test]
fn drive_command_bytes() {
    let bytes = [6, 0, 0, 0, 0x9c, 37];

    assert_eq!(
        Command::decode(&bytes),
        Some(Command::Drive(Drive { x: -100, y: 37 }))
    );
}

#[test]
fn short_and_unknown_commands_are_rejected() {
    for command in commands() {
        let bytes = command.encode();

        for len in 0..bytes.len() {
            // A command without details is complete after its number.
            if len == 4 && Command::decode(&bytes[..4]).is_some() {
                assert_eq!(bytes.len(), 4);
                continue;
            }

            assert_eq!(
                Command::decode(&bytes[..len]),
                None,
                "{command:?} cut to {len}"
            );
        }
    }

    assert_eq!(Command::decode(&[10, 0, 0, 0]), None);
    assert_eq!(
        Command::decode(&[8, 0, 0, 0, 42, 0, 0, 0, 0]),
        None,
        "unknown scenario"
    );
    assert_eq!(
        Command::decode(&[9, 0, 0, 0, 2, 0, 0]),
        None,
        "unknown sensor mode"
    );
}

#[test]
fn network_fields_end_at_the_first_zero() {
    let network = Network {
        ssid: *b"ButterBot-12\0\0\0\0",
        password: *b"0123456789abcdef",
    };

    assert_eq!(network.ssid(), b"ButterBot-12");
    assert_eq!(network.password(), b"0123456789abcdef");
}

#[test]
fn network_password_stays_out_of_debug_output() {
    let network = Network {
        ssid: *b"ButterBot-12\0\0\0\0",
        password: *b"0123456789abcdef",
    };

    assert_eq!(
        format!("{network:?}"),
        "Network { ssid: \"ButterBot-12\", .. }"
    );
}

#[test]
fn message_bytes() {
    let message = Message {
        action: Action::Idle(Idle::BatteryLevel),
        payload: vec![6, 1],
    };

    assert_eq!(
        message.encode().unwrap(),
        [0, 0, 0, 0, 21, 0, 0, 0, 2, 0, 0, 0, 6, 1]
    );
    assert_eq!(
        Message::new(Action::Listen).encode().unwrap(),
        [1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]
    );
}

#[test]
fn messages_survive_a_round_trip() {
    let actions = Idle::ALL
        .iter()
        .map(|&idle| Action::Idle(idle))
        .chain(
            Scenario::ALL
                .iter()
                .map(|&scenario| Action::Scenario(scenario)),
        )
        .chain([Action::Listen, Action::Rc(Rc::FeedStatus)]);

    for action in actions {
        let message = Message {
            action,
            payload: vec![1, 2, 3],
        };

        assert_eq!(Message::decode(&message.encode().unwrap()), Some(message));
    }
}

#[test]
fn too_long_messages_are_refused_as_in_the_cpp_firmware() {
    let fits = Message {
        action: Action::Listen,
        payload: vec![0; 243],
    };
    let too_long = Message {
        action: Action::Listen,
        payload: vec![0; 244],
    };

    assert_eq!(fits.encode().unwrap().len(), 255);
    assert_eq!(too_long.encode(), Err(TooLong));
}
