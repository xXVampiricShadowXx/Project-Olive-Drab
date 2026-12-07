// SPDX-License-Identifier: AGPL-3.0-or-later
//! Day and night on a terrain map, from the real sun.
//!
//! A scenario that gives the `date` of Day 1 and its clock's
//! `utc_offset` has day and night as they fall over the middle of its
//! map. The sun's height above the horizon there, from NOAA's solar
//! calculator, gives the light (L1 in `crates/README.md`):
//!
//! - **day** while the top of the sun stands above the horizon: its
//!   middle higher than 0.833° below it, which allows for the sun's
//!   radius and for the air bending its light, as tables of sunrise and
//!   sunset do;
//! - **twilight** from sunset until the middle of the sun is 6° below the
//!   horizon, and from then until sunrise in the morning: civil
//!   twilight;
//! - **night** in between.
//!
//! The light changes on the first whole minute of the scenario's clock
//! that has the new light. Twilight and night slow movement and shorten
//! sight as weather does, by the `[light.twilight]` and `[light.night]`
//! tables in the stats (S11), and where weather and the dark come
//! together, the worse of the two counts. A scenario without a `date`
//! has daylight all the time.
//!
//! **Interpretations**, listed for review in `crates/README.md`:
//!
//! - The scenario's clock keeps one offset from UTC for its whole run,
//!   even across a change to or from summer time.
//! - Only the sun gives light: a night is as dark at full moon as at new
//!   moon, and clouds do not darken the day.

use serde::{Deserialize, Serialize};

use crate::Result;
use crate::clock::{self, SECONDS_PER_DAY, SECONDS_PER_MINUTE, Time};

/// How high the middle of the sun stands at sunrise and sunset, in
/// degrees above the horizon: below it by the sun's radius and by how
/// much the air bends its light.
pub const SUNRISE_DEG: f64 = -0.833;

/// How high the middle of the sun stands when civil twilight ends in the
/// evening and begins in the morning, in degrees above the horizon.
pub const TWILIGHT_DEG: f64 = -6.0;

/// How light it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Light {
    Day,
    Twilight,
    Night,
}

impl Light {
    /// The light while the middle of the sun stands `elevation` degrees
    /// above the horizon.
    pub fn of(elevation: f64) -> Light {
        if elevation > SUNRISE_DEG {
            Light::Day
        } else if elevation > TWILIGHT_DEG {
            Light::Twilight
        } else {
            Light::Night
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Light::Day => "day",
            Light::Twilight => "twilight",
            Light::Night => "night",
        }
    }
}

/// The light from a moment on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LightChange {
    pub at: Time,
    pub light: Light,
}

/// A scenario's calendar: the date of Day 1, and how far its clock runs
/// ahead of UTC.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Calendar {
    /// Day 1, in days from 1 January 1970.
    pub day_one: i64,
    /// How far the clock runs ahead of UTC, in seconds: 3600 for a clock
    /// at UTC+01:00, such as Poland's in winter.
    pub utc_offset_s: i32,
}

impl Calendar {
    /// Reads a scenario's `date`, such as `2026-12-01`, and its clock's
    /// `utc_offset`, such as `+01:00`.
    pub fn parse(date: &str, utc_offset: &str) -> Result<Calendar> {
        Ok(Calendar {
            day_one: clock::parse_date(date)?,
            utc_offset_s: clock::parse_utc_offset(utc_offset)?,
        })
    }

    /// The date of Day 1 in words, such as `1 December 2026`.
    pub fn date_text(&self) -> String {
        clock::date_text(self.day_one)
    }

    /// The clock's offset from UTC in words, such as `UTC+01:00`.
    pub fn offset_text(&self) -> String {
        clock::utc_offset_text(self.utc_offset_s)
    }

    /// A moment of the scenario as a day in UTC, in days from 1 January
    /// 1970, and the second of that day.
    fn utc(&self, t: Time) -> (i64, u32) {
        let s = i64::from(t.seconds()) - i64::from(self.utc_offset_s);
        let day = i64::from(SECONDS_PER_DAY);
        (self.day_one + s.div_euclid(day), s.rem_euclid(day) as u32)
    }

    /// How high the middle of the sun stands at a moment of the scenario,
    /// seen from `lat` degrees north and `lon` degrees east, in degrees
    /// above the horizon.
    pub fn sun_at(&self, t: Time, lat: f64, lon: f64) -> f64 {
        let (day, second) = self.utc(t);
        sun_elevation(day, second, lat, lon)
    }

    /// The light from `start` until `end`, seen from `lat` degrees north
    /// and `lon` degrees east: the light at the start, then each change,
    /// on the first whole minute of the clock with the new light.
    pub fn light(&self, lat: f64, lon: f64, start: Time, end: Time) -> Vec<LightChange> {
        let light = |t: Time| Light::of(self.sun_at(t, lat, lon));
        let mut changes = vec![LightChange {
            at: start,
            light: light(start),
        }];
        let mut minute = (start.seconds() / SECONDS_PER_MINUTE + 1) * SECONDS_PER_MINUTE;
        while minute < end.seconds() {
            let at = Time::from_seconds(minute);
            let now = light(at);
            if now != changes.last().expect("the light at the start").light {
                changes.push(LightChange { at, light: now });
            }
            minute += SECONDS_PER_MINUTE;
        }
        changes
    }
}

/// How high the middle of the sun stands above the horizon, in degrees,
/// at `second` of the day `day` in UTC, in days from 1 January 1970,
/// seen from `lat` degrees north and `lon` degrees east. NOAA's solar
/// calculator: its times of sunrise and sunset are good to about a
/// minute. The air's bending of the light is left out here: it is in
/// [`SUNRISE_DEG`].
pub fn sun_elevation(day: i64, second: u32, lat: f64, lon: f64) -> f64 {
    // The Julian day, and the Julian century from noon on 1 January 2000.
    let julian = day as f64 + 2_440_587.5 + f64::from(second) / f64::from(SECONDS_PER_DAY);
    let c = (julian - 2_451_545.0) / 36_525.0;
    // The sun's mean longitude and mean anomaly, in degrees, and the
    // eccentricity of the earth's orbit.
    let mean_long = (280.466_46 + c * (36_000.769_83 + c * 0.000_303_2)).rem_euclid(360.0);
    let anomaly = (357.529_11 + c * (35_999.050_29 - 0.000_153_7 * c)).to_radians();
    let eccentricity = 0.016_708_634 - c * (0.000_042_037 + 0.000_000_126_7 * c);
    // The equation of the centre, and the sun's apparent longitude.
    let centre = anomaly.sin() * (1.914_602 - c * (0.004_817 + 0.000_014 * c))
        + (2.0 * anomaly).sin() * (0.019_993 - 0.000_101 * c)
        + (3.0 * anomaly).sin() * 0.000_289;
    let node = (125.04 - 1_934.136 * c).to_radians();
    let apparent = (mean_long + centre - 0.005_69 - 0.004_78 * node.sin()).to_radians();
    // The tilt of the earth's axis, and the sun's declination.
    let mean_tilt =
        23.0 + (26.0 + (21.448 - c * (46.815 + c * (0.000_59 - c * 0.001_813))) / 60.0) / 60.0;
    let tilt = (mean_tilt + 0.002_56 * node.cos()).to_radians();
    let declination = (tilt.sin() * apparent.sin()).asin();
    // The equation of time, in minutes: how far the sun runs ahead of a
    // clock that keeps mean solar time.
    let y = (tilt / 2.0).tan().powi(2);
    let long = mean_long.to_radians();
    let equation_of_time = 4.0
        * (y * (2.0 * long).sin() - 2.0 * eccentricity * anomaly.sin()
            + 4.0 * eccentricity * y * anomaly.sin() * (2.0 * long).cos()
            - 0.5 * y * y * (4.0 * long).sin()
            - 1.25 * eccentricity * eccentricity * (2.0 * anomaly).sin())
        .to_degrees();
    // The true solar time at the place, in minutes, and the sun's hour
    // angle: 0 at noon there.
    let solar_minutes =
        (f64::from(second) / 60.0 + equation_of_time + 4.0 * lon).rem_euclid(1_440.0);
    let hour_angle = (solar_minutes / 4.0 - 180.0).to_radians();
    let lat = lat.to_radians();
    let cos_zenith = (lat.sin() * declination.sin()
        + lat.cos() * declination.cos() * hour_angle.cos())
    .clamp(-1.0, 1.0);
    90.0 - cos_zenith.acos().to_degrees()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The middle of Sejny.
    const SEJNY: (f64, f64) = (54.109, 23.346);

    fn at(text: &str) -> Time {
        clock::parse(text).unwrap()
    }

    #[test]
    fn the_sun_stands_where_the_tables_put_it() {
        let winter = Calendar::parse("2026-12-01", "+01:00").unwrap();
        let (lat, lon) = SEJNY;
        // At noon in early December the sun stands about 14° up over
        // Sejny: 90° less the latitude and less the sun's 21.8° south of
        // the equator.
        let noon = (0..240)
            .map(|m| winter.sun_at(at("10:00").plus_minutes(m), lat, lon))
            .fold(f64::MIN, f64::max);
        assert!((noon - 14.06).abs() < 0.05, "{noon}");
        // At the summer solstice, about 59.3°.
        let summer = Calendar::parse("2026-06-21", "+02:00").unwrap();
        let noon = (0..240)
            .map(|m| summer.sun_at(at("11:00").plus_minutes(m), lat, lon))
            .fold(f64::MIN, f64::max);
        assert!((noon - 59.33).abs() < 0.05, "{noon}");
        // At midnight in winter it is far below the horizon.
        assert!(winter.sun_at(at("D2 00:00"), lat, lon) < -50.0);
    }

    #[test]
    fn day_and_night_fall_at_sejny_as_the_tables_give_them() {
        // Two days from 1 December 2026, on Polish winter time. The
        // published times for Sejny agree to the minute.
        let calendar = Calendar::parse("2026-12-01", "+01:00").unwrap();
        let (lat, lon) = SEJNY;
        let changes: Vec<(String, Light)> = calendar
            .light(lat, lon, at("00:00"), at("D3 00:00"))
            .into_iter()
            .map(|c| (clock::format(c.at), c.light))
            .collect();
        let expected = [
            ("D1 00:00", Light::Night),
            ("D1 06:41", Light::Twilight),
            ("D1 07:23", Light::Day),
            ("D1 15:09", Light::Twilight),
            ("D1 15:51", Light::Night),
            ("D2 06:42", Light::Twilight),
            ("D2 07:25", Light::Day),
            ("D2 15:08", Light::Twilight),
            ("D2 15:51", Light::Night),
        ]
        .map(|(t, l)| (t.to_string(), l));
        assert_eq!(changes, expected);
    }

    #[test]
    fn a_change_falls_on_the_first_minute_with_the_new_light() {
        let calendar = Calendar::parse("2026-12-01", "+01:00").unwrap();
        let (lat, lon) = SEJNY;
        // Started between whole minutes, in daylight.
        let changes = calendar.light(lat, lon, at("15:00:30"), at("15:30"));
        assert_eq!(
            changes,
            vec![
                LightChange {
                    at: at("15:00:30"),
                    light: Light::Day
                },
                LightChange {
                    at: at("15:09"),
                    light: Light::Twilight
                },
            ]
        );
        assert!(calendar.sun_at(at("15:08"), lat, lon) > SUNRISE_DEG);
        assert!(calendar.sun_at(at("15:09"), lat, lon) <= SUNRISE_DEG);
        // A run that ends at the change does not see it.
        let changes = calendar.light(lat, lon, at("15:00"), at("15:09"));
        assert_eq!(changes.len(), 1);
    }

    #[test]
    fn the_light_follows_the_clock_s_offset_from_utc() {
        let (lat, lon) = SEJNY;
        // The same day on a clock at UTC: everything an hour earlier.
        let utc = Calendar::parse("2026-12-01", "+00:00").unwrap();
        let changes = utc.light(lat, lon, at("06:00"), at("07:00"));
        assert_eq!(changes[1].at, at("06:23"));
        assert_eq!(changes[1].light, Light::Day);
        // 15° farther west, the sun comes an hour later.
        let west = utc.light(lat, lon - 15.0, at("06:00"), at("08:00"));
        let west: Vec<(Time, Light)> = west.iter().map(|c| (c.at, c.light)).collect();
        assert_eq!(
            west,
            [
                (at("06:00"), Light::Night),
                (at("06:41"), Light::Twilight),
                (at("07:23"), Light::Day)
            ]
        );
        assert_eq!(utc.date_text(), "1 December 2026");
        assert_eq!(utc.offset_text(), "UTC+00:00");
    }
}
