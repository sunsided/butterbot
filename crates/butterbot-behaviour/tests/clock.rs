//! Telling the time, after `CurrentTimeRoutine` of the C++ firmware.

use butterbot_behaviour::clock::{Time, message};

/// A time on the given day, at 15:04:05.
fn on(year: u16, month: u8, day: u8) -> Time {
    Time {
        year,
        month,
        day,
        hour: 15,
        minute: 4,
        second: 5,
    }
}

/// The numbers of a message after the status: the fields of `struct tm`.
fn fields(message: &[u8]) -> Vec<i32> {
    message[4..]
        .chunks_exact(4)
        .map(|bytes| i32::from_le_bytes(bytes.try_into().expect("four bytes")))
        .collect()
}

#[test]
fn the_time_is_said_in_twelve_hours() {
    let at = |hour, minute| {
        Time {
            hour,
            minute,
            ..on(2026, 11, 29)
        }
        .spoken()
    };

    assert_eq!(at(0, 0), "12:00 AM");
    assert_eq!(at(9, 5), "9:05 AM");
    assert_eq!(at(12, 30), "12:30 PM");
    assert_eq!(at(23, 59), "11:59 PM");
}

#[test]
fn a_clock_before_2024_is_not_set() {
    assert!(!on(2023, 12, 31).is_set());
    assert!(on(2024, 1, 1).is_set());
}

#[test]
fn no_time_is_a_message_of_zeros() {
    assert_eq!(message(None), [0; 40]);
}

#[test]
fn the_message_carries_the_time_as_struct_tm() {
    // 2026-11-29 is a Sunday, day 333 of the year (counted from 1).
    let message = message(Some(on(2026, 11, 29)));

    assert_eq!(message[..4], [1, 0, 0, 0]);
    assert_eq!(fields(&message), [5, 4, 15, 29, 10, 126, 0, 332, 0]);
}

#[test]
fn weekday_and_day_of_year_follow_the_calendar() {
    let of = |year, month, day| {
        let fields = fields(&message(Some(on(year, month, day))));

        (fields[6], fields[7])
    };

    assert_eq!(of(2024, 1, 1), (1, 0)); // a Monday
    assert_eq!(of(2024, 2, 29), (4, 59)); // a Thursday, leap day
    assert_eq!(of(2024, 12, 31), (2, 365)); // a Tuesday
    assert_eq!(of(2025, 3, 1), (6, 59)); // a Saturday
    assert_eq!(of(2000, 3, 1), (3, 60)); // a Wednesday, leap century
}

#[test]
fn unix_time_becomes_a_date() {
    let at = |seconds| Time::from_unix(seconds).unwrap();

    assert_eq!(at(15 * 3_600 + 4 * 60 + 5), (on(1970, 1, 1), 4));
    // 29 February 2024, 23:59:59, a Thursday.
    let (leap, weekday) = at(1_709_251_199);
    assert_eq!((leap.year, leap.month, leap.day), (2024, 2, 29));
    assert_eq!(
        (leap.hour, leap.minute, leap.second, weekday),
        (23, 59, 59, 4)
    );
    // 1 March 2024, 00:00:00, a Friday.
    assert_eq!(at(1_709_251_200).0.day, 1);
    assert_eq!(at(1_709_251_200).1, 5);
    // 30 November 2026, a Monday.
    let (today, weekday) = at(1_796_040_000);
    assert_eq!(
        (today.year, today.month, today.day, weekday),
        (2026, 11, 30, 1)
    );
    assert_eq!(Time::from_unix(-1), None);
}
