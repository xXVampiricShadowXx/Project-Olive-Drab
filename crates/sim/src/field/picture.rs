// SPDX-License-Identifier: AGPL-3.0-or-later
//! What each side knows of the enemy on a terrain map: its picture, built
//! from its own units' sightings and from its contacts.
//!
//! As in the sector engine ([`crate::observe`]): reports use the
//! confidence labels confirmed, reported and suspected; a side learns of
//! the enemy only through its own units' sight and its contacts; a report
//! says when it may be stale, and loses one step of confidence for every
//! `stale_after_minutes` (in `judgment.toml`) since it was made.
//!
//! On the map a report gives the enemy's place as a grid reference whose
//! precision says how sure it is: to 10 m when confirmed (`FE 5378 9528`),
//! to 100 m when reported (`FE 537 952`) and to 1 km when suspected
//! (`FE 53 95`). The side's picture puts the enemy in the middle of that
//! square.
//!
//! A side gets a new report of an enemy when it first sees it, when it
//! sees it again after losing it, when it sees it more surely than its
//! last report says (allowing for age), when the enemy starts or stops
//! moving, and when the enemy has moved `report_moved_m` (S7) since the
//! last report. An enemy none of the side's units has seen for
//! [`LOST_AFTER_S`] seconds is out of view: the last report stays, and
//! ages.

use std::collections::BTreeMap;

use olive_drab_terrain::query::{bearing_deg, distance_m};
use olive_drab_terrain::{Point, Terrain};

use super::log::SeenBy;
use super::route::distance;
use super::sight::Glance;
use super::world::{Event, World};
use crate::clock::{self, Time};
use crate::events::Visibility;
use crate::judgment::Sight;
use crate::units::{Side, UnitId};

/// An enemy none of a side's units has seen for this many seconds is out
/// of view.
pub const LOST_AFTER_S: u32 = 60;

/// A side knows where an enemy unit is when its picture puts it within
/// this many metres of where it is, at suspected or better: the size of a
/// suspected report's square.
pub const KNOWN_NEAR_M: f64 = 1_000.0;

/// A side's latest report of one enemy unit.
#[derive(Clone, Debug, PartialEq)]
pub struct Sighting {
    /// The side's own name for the enemy unit, such as `enemy 1`.
    pub label: String,
    /// The middle of the reported square.
    pub at: Point,
    /// The reported square's side, in metres: 10, 100 or 1,000.
    pub square_m: u32,
    /// The report's grid reference, such as `FE 537 952`.
    pub grid: String,
    pub sight: Sight,
    /// Who saw it and how, such as `N1, 640 m to the south-east`, or
    /// `contact 3` for a report from a contact.
    pub source: String,
    /// When the report was made.
    pub reported_at: Time,
    pub moving: bool,
    /// When any of the side's units last saw it.
    pub last_seen: Time,
    /// Whether any of the side's units has seen it within the last
    /// minute.
    pub in_view: bool,
    /// Where it really was when the report was made. The engine uses it
    /// to judge news; it is never shown to the side.
    pub(super) seen_at: Point,
}

/// Everything a side knows about the enemy.
///
/// The engine keys the picture by the enemy's true unit id. That id must
/// never reach the side: reports use [`Sighting::label`].
#[derive(Clone, Debug, Default)]
pub struct Picture {
    labels: BTreeMap<UnitId, String>,
    entries: BTreeMap<UnitId, Sighting>,
    /// Every change, in order: each new report and each loss of sight.
    /// The replay plays them back.
    pub history: Vec<(Time, Sighting)>,
}

impl Picture {
    /// The side's label for an enemy unit, made on first use.
    pub fn label(&mut self, enemy: &str) -> String {
        let next = format!("enemy {}", self.labels.len() + 1);
        self.labels.entry(enemy.to_string()).or_insert(next).clone()
    }

    /// The side's latest report of each enemy unit it has seen, in label
    /// order.
    pub fn sightings(&self) -> Vec<&Sighting> {
        let mut list: Vec<&Sighting> = self.entries.values().collect();
        list.sort_by_key(|s| label_order(&s.label));
        list
    }

    pub(super) fn entry(&self, enemy: &str) -> Option<&Sighting> {
        self.entries.get(enemy)
    }

    pub(super) fn entries(&self) -> impl Iterator<Item = (&UnitId, &Sighting)> {
        self.entries.iter()
    }

    fn set(&mut self, enemy: &str, sighting: Sighting, now: Time) {
        self.history.push((now, sighting.clone()));
        self.entries.insert(enemy.to_string(), sighting);
    }
}

/// Sorts labels such as `enemy 2` and `enemy 10` by their number.
pub(super) fn label_order(label: &str) -> (usize, String) {
    let n = label
        .rsplit(' ')
        .next()
        .and_then(|n| n.parse().ok())
        .unwrap_or(usize::MAX);
    (n, label.to_string())
}

/// The square a report gives an enemy's place in, by how sure it is: its
/// grid reference without the zone, its middle, and its side in metres.
pub fn square(terrain: &Terrain, p: Point, sight: Sight) -> (String, Point, u32) {
    let (digits, side_m) = match sight {
        Sight::Confirmed => (4, 10),
        Sight::Reported => (3, 100),
        Sight::Suspected | Sight::Nothing => (2, 1_000),
    };
    let frame = terrain.frame();
    let (e, n) = frame.to_utm(p);
    let s = f64::from(side_m);
    let middle = frame.from_utm((e / s).floor() * s + s / 2.0, (n / s).floor() * s + s / 2.0);
    let full = frame.grid_ref(p, digits);
    let grid = match full.split_once(' ') {
        Some((_, rest)) => rest.to_string(),
        None => full,
    };
    (grid, middle, side_m)
}

/// A compass point in words, such as `south-east`.
pub fn direction(degrees: f64) -> &'static str {
    const WORDS: [&str; 8] = [
        "north",
        "north-east",
        "east",
        "south-east",
        "south",
        "south-west",
        "west",
        "north-west",
    ];
    WORDS[((degrees.rem_euclid(360.0) / 45.0).round() as usize) % 8]
}

/// How a side's unit saw an enemy unit.
pub(super) struct Seen {
    /// The unit that saw it, by its place in the scenario.
    watcher: usize,
    /// How far from the watcher and which way, such as `640 m to the
    /// south-east`.
    away: String,
    /// Why it saw it, for the master record.
    why: String,
}

impl World {
    /// How sure a side's report still is, allowing for its age.
    pub(super) fn aged(&self, s: &Sighting) -> Sight {
        match &self.scenario.contact {
            Some(rules) => rules
                .judgment
                .aged(s.sight, self.now.minutes_since(s.reported_at)),
            None => s.sight,
        }
    }

    /// Takes in what a side sees of one enemy unit at this look: the best
    /// glance any of its units has, with the watcher, or none.
    pub(super) fn note_sighting(
        &mut self,
        side: Side,
        enemy: usize,
        seen: Option<(usize, Glance)>,
    ) {
        let now = self.now;
        let id = self.units[enemy].id.clone();
        let existing = self.sides[&side].entry(&id).cloned();
        let Some((watcher, glance)) = seen.filter(|(_, g)| g.sees()) else {
            if let Some(e) = existing
                && e.in_view
                && now.seconds_since(e.last_seen) >= LOST_AFTER_S
            {
                let lost = Sighting {
                    in_view: false,
                    ..e.clone()
                };
                self.sides
                    .get_mut(&side)
                    .expect("both sides")
                    .set(&id, lost, now);
                let event = Event::OutOfView {
                    label: e.label,
                    last_at: e.grid,
                    last_seen: clock::format(e.last_seen),
                };
                self.log(Visibility::Side(side), event);
            }
            return;
        };
        let truth = self.units[enemy].position(now);
        let moving = self.units[enemy].is_moving_at(now);
        let moved = self.scenario.stats.sight.report_moved_m;
        let news = match &existing {
            None => true,
            Some(e) => {
                !e.in_view
                    || glance.sight > self.aged(e)
                    || e.moving != moving
                    || distance_m(e.seen_at, truth) >= moved
            }
        };
        if !news {
            if let Some(e) = self
                .sides
                .get_mut(&side)
                .expect("both sides")
                .entries
                .get_mut(&id)
            {
                e.last_seen = now;
            }
            return;
        }
        let from = self.units[watcher].position(now);
        let away = format!(
            "{} to the {}",
            distance(glance.distance_m),
            direction(bearing_deg(from, truth))
        );
        let source = format!("{}, {away}", self.units[watcher].id);
        let seen = Seen {
            watcher,
            away,
            why: glance.why(|p| self.grid(p)),
        };
        self.report(side, enemy, glance.sight, &source, true, Some(seen));
    }

    /// Puts a report of an enemy unit, where it is now, in a side's
    /// picture, and, with `announce`, in the side's log. A report without
    /// `seen` comes from a contact.
    pub(super) fn report(
        &mut self,
        side: Side,
        enemy: usize,
        sight: Sight,
        source: &str,
        announce: bool,
        seen: Option<Seen>,
    ) {
        let now = self.now;
        let truth = self.units[enemy].position(now);
        let moving = self.units[enemy].is_moving_at(now);
        let (grid, at, square_m) = square(&self.scenario.terrain, truth, sight);
        let id = self.units[enemy].id.clone();
        let picture = self.sides.get_mut(&side).expect("both sides");
        let label = picture.label(&id);
        // A report from a contact keeps what the side's own units see.
        let before = picture.entry(&id);
        let in_view = seen.is_some() || before.is_some_and(|b| b.in_view);
        let last_seen = match before {
            Some(b) if seen.is_none() => b.last_seen,
            _ => now,
        };
        let sighting = Sighting {
            label: label.clone(),
            at,
            square_m,
            grid: grid.clone(),
            sight,
            source: source.to_string(),
            reported_at: now,
            moving,
            last_seen,
            in_view,
            seen_at: truth,
        };
        picture.set(&id, sighting, now);
        let seen_by = seen.map(|seen| {
            let unit = self.units[seen.watcher].id.clone();
            let event = Event::Seen {
                watcher: unit.clone(),
                target: id,
                label: label.clone(),
                at: self.grid(truth),
                sight,
                why: seen.why,
            };
            self.log(Visibility::Master, event);
            SeenBy {
                unit,
                away: seen.away,
            }
        });
        if announce {
            let stale = self
                .scenario
                .contact
                .as_ref()
                .map_or(30, |r| r.judgment.observation.stale_after_minutes);
            let event = Event::Report {
                label,
                at: grid,
                confidence: sight,
                moving,
                source: source.to_string(),
                seen_by,
                stale_after: clock::format(now.plus_minutes(stale)),
            };
            self.log(Visibility::Side(side), event);
        }
    }

    /// The enemy units a side knows of at `at_least` or better, allowing
    /// for age: their labels and where its picture puts them.
    pub(super) fn known_enemies(&self, side: Side, at_least: Sight) -> Vec<(String, Point)> {
        let mut known: Vec<(String, Point)> = self.sides[&side]
            .entries()
            .filter(|(_, s)| self.aged(s) >= at_least)
            .map(|(_, s)| (s.label.clone(), s.at))
            .collect();
        known.sort_by_key(|(label, _)| label_order(label));
        known
    }

    /// Whether a side's picture puts an enemy unit within
    /// [`KNOWN_NEAR_M`] of where it is, at suspected or better.
    pub(super) fn side_knows_unit(&self, side: Side, enemy: usize) -> bool {
        let truth = self.units[enemy].position(self.now);
        self.sides[&side]
            .entry(&self.units[enemy].id)
            .is_some_and(|s| {
                self.aged(s) >= Sight::Suspected && distance_m(s.at, truth) <= KNOWN_NEAR_M
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::field::testmap::{m, valley};

    #[test]
    fn a_report_is_as_precise_as_it_is_sure() {
        let t = valley();
        let p = m(123.0, 456.0);
        let (grid, at, side) = square(&t, p, Sight::Confirmed);
        assert_eq!((grid.as_str(), side), ("FE 4812 9345", 10));
        assert!(distance_m(at, m(125.0, 455.0)) < 0.2, "{at:?}");
        let (grid, at, side) = square(&t, p, Sight::Reported);
        assert_eq!((grid.as_str(), side), ("FE 481 934", 100));
        assert!(distance_m(at, m(150.0, 450.0)) < 0.2, "{at:?}");
        let (grid, at, side) = square(&t, p, Sight::Suspected);
        assert_eq!((grid.as_str(), side), ("FE 48 93", 1_000));
        assert!(distance_m(at, m(500.0, 500.0)) < 0.2, "{at:?}");
    }

    #[test]
    fn directions_in_words() {
        assert_eq!(direction(0.0), "north");
        assert_eq!(direction(130.0), "south-east");
        assert_eq!(direction(350.0), "north");
        assert_eq!(direction(-90.0), "west");
    }
}
