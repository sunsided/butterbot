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
    /// The date and time for seconds since 1970, with the day of the week (0 is Sunday).
    /// `None` for a time before 1970 or after the year 9999.
    #[must_use]
    pub fn from_unix(seconds: i64) -> Option<(Self, u8)> {
        let days = u32::try_from(seconds.div_euclid(86_400)).ok()?;
        let of_day = u32::try_from(seconds.rem_euclid(86_400)).ok()?;

        // Days to a date after Howard Hinnant's `civil_from_days`, with years that
        // start in March so the leap day is the last one.
        let shifted = days + 719_468;
        let era = shifted / 146_097;
        let day_of_era = shifted % 146_097;
        let year_of_era =
            (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
        let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
        let shifted_month = (5 * day_of_year + 2) / 153;
        let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
        let month = if shifted_month < 10 {
            shifted_month + 3
        } else {
            shifted_month - 9
        };
        let year = year_of_era + era * 400 + u32::from(month <= 2);

        if year > 9_999 {
            return None;
        }

        let small = |number: u32| u8::try_from(number).ok();
        let time = Self {
            year: u16::try_from(year).ok()?,
            month: small(month)?,
            day: small(day)?,
            hour: small(of_day / 3_600)?,
            minute: small(of_day / 60 % 60)?,
            second: small(of_day % 60)?,
        };

        // 1 January 1970 was a Thursday.
        Some((time, small((days + 4) % 7)?))
    }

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
