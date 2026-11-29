//! Telling the time: how the robot says it, and how it tells the controller.

/// A date and time of day, as the clock of the robot keeps it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Time {
    /// The year, for example 2026.
    pub year: u16,
    /// The month, 1 to 12.
    pub month: u8,
    /// The day of the month, 1 to 31.
    pub day: u8,
    /// The hour, 0 to 23.
    pub hour: u8,
    /// The minute, 0 to 59.
    pub minute: u8,
    /// The second, 0 to 59.
    pub second: u8,
}

/// The first year the robot takes as a set clock; a clock that was never set shows an
/// earlier one.
const FIRST_SET_YEAR: u16 = 2024;

/// Length of the message to the controller: a status byte, padding to four bytes, and nine
/// numbers of four bytes (`struct tm`).
pub const MESSAGE_LEN: usize = 40;

impl Time {
    /// Whether the clock was set.
    #[must_use]
    pub fn is_set(self) -> bool {
        self.year >= FIRST_SET_YEAR
    }

    /// The time as the robot says it: twelve hours with AM or PM, like "9:05 AM".
    #[must_use]
    pub fn spoken(self) -> String {
        let half = if self.hour >= 12 { "PM" } else { "AM" };
        let hour = match self.hour % 12 {
            0 => 12,
            hour => hour,
        };

        format!("{hour}:{:02} {half}", self.minute)
    }

    /// Days since Sunday, 0 to 6.
    fn weekday(self) -> i32 {
        // Zeller-like count of days since a known Sunday, by Tomohiko Sakamoto's method.
        const OFFSETS: [i32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];

        let year = i32::from(self.year) - i32::from(self.month < 3);
        let month = OFFSETS[usize::from(self.month.clamp(1, 12)) - 1];

        (year + year / 4 - year / 100 + year / 400 + month + i32::from(self.day)).rem_euclid(7)
    }

    /// Days since the first of January, 0 to 365.
    fn day_of_year(self) -> i32 {
        const BEFORE: [i32; 12] = [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334];

        let year = self.year;
        let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
        let month = usize::from(self.month.clamp(1, 12));

        BEFORE[month - 1] + i32::from(self.day) - 1 + i32::from(leap && month > 2)
    }
}

/// The payload of the message to the controller (`CurrentTimeData` of the C++ firmware):
/// whether there is a time, and the time as a `struct tm` of the robot's processor.
/// `None` says that the clock is not set.
#[must_use]
pub fn message(time: Option<Time>) -> [u8; MESSAGE_LEN] {
    let mut message = [0; MESSAGE_LEN];

    let Some(time) = time else {
        return message;
    };

    let fields = [
        i32::from(time.second),
        i32::from(time.minute),
        i32::from(time.hour),
        i32::from(time.day),
        i32::from(time.month) - 1,
        i32::from(time.year) - 1900,
        time.weekday(),
        time.day_of_year(),
        0,
    ];

    message[0] = 1;

    for (bytes, field) in message[4..].chunks_exact_mut(4).zip(fields) {
        bytes.copy_from_slice(&field.to_le_bytes());
    }

    message
}
