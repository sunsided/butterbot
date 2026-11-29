//! Checks reading of the lines of the app and writing of the lines for it.

use butterbot_phone::{Category, Framer, MediaInfo, MediaState, Message, Notification, Request};

#[test]
fn framer_hands_out_whole_lines_only() {
    let mut framer = Framer::new();

    framer.push(b"  hello;1 \r\nnotifAdd;7;5:Hel");
    assert_eq!(framer.next_line().as_deref(), Some(&b"hello;1"[..]));
    assert_eq!(framer.next_line(), None);

    framer.push(b"lo;11:line1\nline2;3:app;;1;2:OK;4:Nope\ntime");
    let line = framer.next_line().unwrap();
    assert_eq!(framer.next_line(), None);

    assert_eq!(
        Message::parse(&line),
        Some(Message::NotificationAdded(Notification {
            id: 7,
            title: "Hello".into(),
            message: "line1\nline2".into(),
            app: "app".into(),
            category: Category::Social,
        }))
    );

    framer.clear();
    framer.push(b"notifDel;12\n");
    assert_eq!(framer.next_line().as_deref(), Some(&b"notifDel;12"[..]));
}

#[test]
fn lines_of_the_app_are_read() {
    let cases: [(&[u8], Message); 9] = [
        (
            b"hello;1",
            Message::Hello {
                version: "1".into(),
            },
        ),
        (
            b"time;1700000000;-480",
            Message::Time {
                timestamp: 1_700_000_000,
                offset_minutes: -480,
            },
        ),
        (b"notifDel;12", Message::NotificationRemoved(12)),
        (
            b"callIncoming;3;4:Anna;+123",
            Message::NotificationAdded(Notification {
                id: 3,
                title: "Anna".into(),
                message: "+123".into(),
                app: String::new(),
                category: Category::IncomingCall,
            }),
        ),
        (b"callIncomingStop;3", Message::CallStopped(3)),
        (b"findPhoneStopAck", Message::FindPhoneStopped),
        (b"mediaState;1", Message::MediaState(MediaState::Playing)),
        (b"mediaState;9", Message::MediaState(MediaState::Stopped)),
        (
            b"mediaInfo;4:So;g;Artist;;player",
            Message::MediaInfo(MediaInfo {
                title: "So;g".into(),
                artist: "Artist".into(),
                album: String::new(),
                app: "player".into(),
            }),
        ),
    ];

    for (line, expected) in cases {
        assert_eq!(
            Message::parse(line),
            Some(expected),
            "{}",
            String::from_utf8_lossy(line)
        );
    }
}

#[test]
fn modified_notifications_need_fewer_fields_than_new_ones() {
    let modified = Message::parse(b"notifModify;7;Title;Text;app;;5").unwrap();

    assert!(matches!(
        modified,
        Message::NotificationModified(Notification {
            category: Category::News,
            ..
        })
    ));
    assert_eq!(Message::parse(b"notifAdd;7;Title;Text;app;;5"), None);
}

#[test]
fn broken_lines_are_dropped() {
    for line in [
        &b""[..],
        b"hello",
        b"time;1",
        b"time;x;0",
        b"notifDel;abc",
        b"notifDel",
        b"dance;1",
        b"mediaInfo;a;b;c",
    ] {
        assert_eq!(
            Message::parse(line),
            None,
            "{}",
            String::from_utf8_lossy(line)
        );
    }
}

#[test]
fn categories_follow_the_numbers_of_the_app() {
    let expected = [
        Category::Other,
        Category::Social,
        Category::Social,
        Category::Schedule,
        Category::MissedCall,
        Category::News,
        Category::Location,
        Category::Entertainment,
        Category::Other,
    ];

    for (number, category) in (0..).zip(expected) {
        assert_eq!(Category::from_app(number), category);
    }
}

#[test]
fn lines_for_the_app() {
    assert_eq!(Request::Version.line(), "version;1;v2.1\n");
    assert_eq!(Request::Time.line(), "time\n");
    assert_eq!(Request::NotificationList.line(), "notifList\n");
    assert_eq!(Request::AcceptNotification(4).line(), "notifPos;4\n");
    assert_eq!(Request::DismissNotification(4).line(), "notifNeg;4\n");
    assert_eq!(Request::RejectCall(9).line(), "callReject;9\n");
    assert_eq!(Request::FindPhoneStart.line(), "findPhoneStart\n");
    assert_eq!(Request::FindPhoneStop.line(), "findPhoneStop\n");
    assert_eq!(Request::MediaPlay.line(), "mediaPlay\n");
    assert_eq!(Request::MediaPause.line(), "mediaPause\n");
    assert_eq!(Request::MediaNext.line(), "mediaNext\n");
    assert_eq!(Request::MediaPrevious.line(), "mediaPrev\n");
}
