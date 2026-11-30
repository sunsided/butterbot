//! Checks what the robot keeps of the phone and how it reads it aloud.

use butterbot_phone::reading::{Step, count, playing_message, spoken, worth_reading};
use butterbot_phone::{Effect, MAX_NOTIFICATIONS, MediaState, Phone, Request};

/// A phone whose app introduced itself.
fn connected() -> Phone {
    let mut phone = Phone::default();

    phone.receive(b"hello;1\n");
    phone
}

#[test]
fn the_hello_connects_once() {
    let mut phone = Phone::default();

    assert_eq!(phone.receive(b"notifAdd;1;a;b;app;;1;;\n"), []);
    assert_eq!(phone.notifications().count(), 0);

    assert_eq!(phone.receive(b"hel"), [], "half a line does nothing yet");
    assert_eq!(
        phone.receive(b"lo;1\n"),
        [
            Effect::Send(Request::Version),
            Effect::Connected,
            Effect::Send(Request::Time),
            Effect::Send(Request::NotificationList),
        ]
    );
    assert!(phone.is_connected());
    assert_eq!(
        phone.receive(b"hello;1\n"),
        [Effect::Send(Request::Version)]
    );
}

#[test]
fn another_version_does_not_connect() {
    let mut phone = Phone::default();

    assert_eq!(
        phone.receive(b"hello;2\n"),
        [Effect::Send(Request::Version)]
    );
    assert!(!phone.is_connected());
}

#[test]
fn notifications_come_change_and_go() {
    let mut phone = connected();

    phone.receive(b"notifAdd;1;Ann;hi;WhatsApp;;1;;\nnotifAdd;2;;;app;;0;;\n");
    assert_eq!(
        phone.notifications().count(),
        1,
        "one without texts is dropped"
    );

    phone.receive(b"notifAdd;1;Ann;hello;WhatsApp;;1;;\n");
    assert_eq!(phone.notifications().count(), 1);
    assert_eq!(phone.notifications().next().unwrap().message, "hello");

    phone.receive(b"notifModify;3;Bob;yo;app;;0\n");
    assert_eq!(
        phone.notifications().count(),
        2,
        "a change of an unknown one adds it"
    );

    phone.receive(b"notifDel;1\n");
    assert_eq!(phone.notifications().next().unwrap().id, 3);

    assert!(phone.disconnect());
    assert_eq!(phone.notifications().count(), 0);
    assert!(!phone.disconnect());
}

#[test]
fn the_oldest_notification_goes_first() {
    let mut phone = connected();

    for id in 0..=MAX_NOTIFICATIONS {
        phone.receive(format!("notifAdd;{id};t;m{id};app;;0;;\n").as_bytes());
    }

    assert_eq!(phone.notifications().count(), MAX_NOTIFICATIONS);
    assert_eq!(phone.notifications().next().unwrap().id, 1);
}

#[test]
fn time_and_media_are_passed_on() {
    let mut phone = connected();

    assert_eq!(
        phone.receive(b"time;1700000000;-480\n"),
        [Effect::Time {
            timestamp: 1_700_000_000,
            offset_minutes: -480
        }]
    );

    phone.receive(b"mediaState;1\nmediaInfo;Song;Band;Album;app\n");
    assert_eq!(phone.media_state(), MediaState::Playing);
    assert_eq!(phone.media().artist, "Band");
}

#[test]
fn only_notifications_with_something_to_say_are_read() {
    let mut phone = connected();

    phone.receive(
        b"notifAdd;1;Ann;hi;WhatsApp;;1;;\n\
          notifAdd;2;Ann;hi;WhatsApp;;1;;\n\
          notifAdd;3;Group;;WhatsApp;;1;;\n\
          notifAdd;4;Missed call;;dialer;;4;;\n\
          callIncoming;5;Bob;123\n\
          notifAdd;6;Paper;storm;News;;5;;\n\
          notifAdd;7;Dentist;at 9;Calendar;;3;;\n\
          notifAdd;8;Tom;yo;Mail;;2;;\n\
          notifAdd;9;x;done;Bank;;0;;\n",
    );

    let read: Vec<_> = worth_reading(phone.notifications())
        .into_iter()
        .map(spoken)
        .collect();

    assert_eq!(
        read,
        [
            "Ann on WhatsApp says: hi",
            "Missed call from an unknown number",
            "News from News: storm",
            "Reminder: at 9",
            "Tom says: yo",
            "App Bank says: done",
        ]
    );
}

#[test]
fn the_controller_gets_the_step_and_what_plays() {
    assert_eq!(count(1), "You have 1 notification.");
    assert_eq!(count(3), "You have 3 notifications.");
    assert_eq!(Step::AskContinue.message(2, 7, 300), [4, 2, 7, 255]);

    let mut phone = connected();
    let long = "x".repeat(70);

    phone.receive(format!("mediaInfo;{long};Band;;app\n").as_bytes());

    let message = playing_message(9, phone.media());

    assert_eq!(message.len(), 1 + 65 + 5 + 1);
    assert_eq!(&message[..2], [9, 64]);
    assert_eq!(&message[66..], [4, b'B', b'a', b'n', b'd', 0]);
}
