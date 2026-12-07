// SPDX-License-Identifier: AGPL-3.0-or-later
//! Scenario time.
//!
//! The world moves in seconds: a [`Time`] is the number of seconds since
//! 00:00 on Day 1 of the scenario, and one real second is one scenario
//! second. The rules' own timers, such as a response window or the
//! movement aid's times, are whole minutes, and the engine adds them to
//! the clock with [`Time::plus_minutes`].

use std::fmt;

use serde::Serialize;

use crate::{Error, Result};

pub const SECONDS_PER_MINUTE: u32 = 60;
pub const SECONDS_PER_DAY: u32 = 24 * 60 * SECONDS_PER_MINUTE;

/// A moment in the scenario: seconds since 00:00 on Day 1.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(transparent)]
pub struct Time(u32);

impl Time {
    /// The moment `seconds` after 00:00 on Day 1.
    pub const fn from_seconds(seconds: u32) -> Time {
        Time(seconds)
    }

    /// Seconds since 00:00 on Day 1.
    pub const fn seconds(self) -> u32 {
        self.0
    }

    /// The moment a number of whole minutes later.
    pub fn plus_minutes(self, minutes: u32) -> Time {
        Time(self.0 + minutes * SECONDS_PER_MINUTE)
    }

    /// The moment a number of seconds later.
    pub fn plus_seconds(self, seconds: u32) -> Time {
        Time(self.0 + seconds)
    }

    /// Seconds from `earlier` until this moment, or 0 if `earlier` is not
    /// earlier.
    pub fn seconds_since(self, earlier: Time) -> u32 {
        self.0.saturating_sub(earlier.0)
    }

    /// Whole minutes that have passed since `earlier`.
    pub fn minutes_since(self, earlier: Time) -> u32 {
        self.seconds_since(earlier) / SECONDS_PER_MINUTE
    }
}

impl fmt::Display for Time {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = self.0 % SECONDS_PER_DAY;
        let (h, m, sec) = (s / 3600, s / 60 % 60, s % 60);
        write!(f, "D{} {h:02}:{m:02}", self.0 / SECONDS_PER_DAY + 1)?;
        if sec > 0 {
            write!(f, ":{sec:02}")?;
        }
        Ok(())
    }
}

/// Formats a moment as `D1 08:30`, or `D1 08:30:15` when it falls between
/// whole minutes.
pub fn format(t: Time) -> String {
    t.to_string()
}

/// Parses `08:30` or `08:30:15` (on Day 1), or `D2 08:30` or
/// `D2 08:30:15`.
pub fn parse(text: &str) -> Result<Time> {
    let text = text.trim();
    let bad = || Error::new(format!("\"{text}\" is not a time like 08:30 or D2 08:30"));
    let (day, time) = match text.split_once(' ') {
        Some((day, time)) => {
            let day: u32 = day
                .strip_prefix('D')
                .ok_or_else(bad)?
                .parse()
                .map_err(|_| bad())?;
            if day == 0 {
                return Err(bad());
            }
            (day, time)
        }
        None => (1, text),
    };
    let parts: Vec<&str> = time.split(':').collect();
    if !(2..=3).contains(&parts.len()) {
        return Err(bad());
    }
    let mut numbers = [0u32; 3];
    for (n, part) in numbers.iter_mut().zip(&parts) {
        *n = part.parse().map_err(|_| bad())?;
    }
    let [h, m, s] = numbers;
    if h > 23 || m > 59 || s > 59 {
        return Err(bad());
    }
    Ok(Time((day - 1) * SECONDS_PER_DAY + h * 3600 + m * 60 + s))
}

/// The number of days from 1 January 1970 to a date in the Gregorian
/// calendar: negative before it. From Howard Hinnant's
/// `days_from_civil`.
pub fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let year_of_era = y - era * 400;
    // Months from March, so that February's leap day comes last.
    let from_march = i64::from((month + 9) % 12);
    let day_of_year = (153 * from_march + 2) / 5 + i64::from(day) - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// The date in the Gregorian calendar a number of days from 1 January
/// 1970: year, month (1 to 12) and day. The inverse of
/// [`days_from_civil`].
pub fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let day_of_era = z - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let from_march = (5 * day_of_year + 2) / 153;
    let day = (day_of_year - (153 * from_march + 2) / 5 + 1) as u32;
    let month = if from_march < 10 {
        from_march + 3
    } else {
        from_march - 9
    } as u32;
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

/// Rounds a number of minutes up to the next multiple of `step`. A total
/// already on a multiple stays the same.
pub fn round_up(minutes: u32, step: u32) -> u32 {
    if step == 0 {
        minutes
    } else {
        minutes.div_ceil(step) * step
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_count_from_1970_in_the_gregorian_calendar() {
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(days_from_civil(1969, 12, 31), -1);
        assert_eq!(days_from_civil(2000, 3, 1), 11_017);
        assert_eq!(days_from_civil(2026, 12, 7), 20_794);
        // 2028 is a leap year, 2100 is not, 2000 was.
        assert_eq!(
            days_from_civil(2028, 3, 1) - days_from_civil(2028, 2, 28),
            2
        );
        assert_eq!(
            days_from_civil(2100, 3, 1) - days_from_civil(2100, 2, 28),
            1
        );
        for days in -800_000..800_000 {
            let (y, m, d) = civil_from_days(days);
            assert!((1..=12).contains(&m) && (1..=31).contains(&d));
            assert_eq!(days_from_civil(y, m, d), days, "{y}-{m}-{d}");
        }
        assert_eq!(civil_from_days(20_794), (2026, 12, 7));
    }

    #[test]
    fn formats_and_parses_times() {
        assert_eq!(parse("08:00").unwrap(), Time::from_seconds(8 * 3600));
        assert_eq!(
            parse("D2 08:30").unwrap(),
            Time::from_seconds(SECONDS_PER_DAY + 8 * 3600 + 30 * 60)
        );
        assert_eq!(
            parse("08:30:15").unwrap().seconds(),
            8 * 3600 + 30 * 60 + 15
        );
        assert_eq!(format(parse("08:00").unwrap()), "D1 08:00");
        assert_eq!(format(parse("D2 08:30").unwrap()), "D2 08:30");
        assert_eq!(format(parse("D2 08:30:05").unwrap()), "D2 08:30:05");
        assert!(parse("24:00").is_err());
        assert!(parse("08:60").is_err());
        assert!(parse("08:30:60").is_err());
        assert!(parse("8").is_err());
        assert!(parse("08:30:15:01").is_err());
        assert!(parse("D0 08:00").is_err());
    }

    #[test]
    fn minutes_of_the_rules_move_the_clock_in_seconds() {
        let t = parse("10:15").unwrap();
        assert_eq!(t.plus_minutes(15), parse("10:30").unwrap());
        assert_eq!(t.plus_seconds(90), parse("10:16:30").unwrap());
        let later = parse("10:31:59").unwrap();
        assert_eq!(later.seconds_since(t), 16 * 60 + 59);
        assert_eq!(later.minutes_since(t), 16);
        assert_eq!(t.seconds_since(later), 0, "never negative");
    }

    #[test]
    fn rounding_matches_the_movement_aid() {
        // "If the total is not already a multiple of 15 minutes, round it up
        // to the next 15-minute multiple; a total already on a 15-minute
        // multiple remains unchanged."
        assert_eq!(round_up(75, 15), 75);
        assert_eq!(round_up(76, 15), 90);
        assert_eq!(round_up(1, 15), 15);
        assert_eq!(round_up(0, 15), 0);
    }
}
