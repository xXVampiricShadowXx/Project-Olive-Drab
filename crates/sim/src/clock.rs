// SPDX-License-Identifier: AGPL-3.0-or-later
//! Scenario time.
//!
//! One real minute is one scenario minute, and every duration in the rules
//! is a whole number of minutes, so the engine counts time in minutes.
//! A [`Minute`] is the number of minutes since 00:00 on Day 1.

use crate::{Error, Result};

/// Minutes since 00:00 on Day 1 of the scenario.
pub type Minute = u32;

pub const MINUTES_PER_DAY: Minute = 24 * 60;

/// Formats a time as `D1 08:30`.
pub fn format(t: Minute) -> String {
    format!("D{} {}", t / MINUTES_PER_DAY + 1, hhmm(t))
}

/// Formats only the time of day, as `08:30`.
pub fn hhmm(t: Minute) -> String {
    let m = t % MINUTES_PER_DAY;
    format!("{:02}:{:02}", m / 60, m % 60)
}

/// Parses `08:30` (on Day 1) or `D2 08:30`.
pub fn parse(text: &str) -> Result<Minute> {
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
    let (h, m) = time.split_once(':').ok_or_else(bad)?;
    let h: u32 = h.parse().map_err(|_| bad())?;
    let m: u32 = m.parse().map_err(|_| bad())?;
    if h > 23 || m > 59 {
        return Err(bad());
    }
    Ok((day - 1) * MINUTES_PER_DAY + h * 60 + m)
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
    fn formats_and_parses_times() {
        assert_eq!(parse("08:00").unwrap(), 480);
        assert_eq!(parse("D2 08:30").unwrap(), MINUTES_PER_DAY + 510);
        assert_eq!(format(480), "D1 08:00");
        assert_eq!(format(MINUTES_PER_DAY + 510), "D2 08:30");
        assert!(parse("24:00").is_err());
        assert!(parse("8").is_err());
        assert!(parse("D0 08:00").is_err());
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
