// SPDX-License-Identifier: AGPL-3.0-or-later
//! Scenario files on a terrain map: the map, the stats, the rules for
//! contact, the sides, the units with their types and grid references,
//! the weather, and a script of timed orders with standing instructions
//! for contact.
//!
//! `data/scenarios/sejny-contact.toml` is a commented example. Paths to
//! the map, the stats and the rules are relative to the scenario file. A
//! scenario on a terrain map names a `terrain` folder where a sector
//! scenario names a `map` file; that is how the command line tells them
//! apart.
//!
//! Units see and fight each other unless the file says `contact = false`,
//! as the movement test `data/scenarios/sejny-movement.toml` does. With
//! contact, the file names the sector rules' `judgment` and `timing`
//! files, whose response windows, dice, band (J3), consequences (J4) and
//! default responses (J5) the map keeps, and a `seed` for the dice.
//!
//! Each side may have **ways** on and off the map: places on the map's
//! edge, or stretches of it, such as the road to Lithuania. A unit with an
//! `arrives` time comes onto the map then, by one of its side's ways, and
//! a unit leaves the map by an order to `leave` by one (C3 in
//! `crates/README.md`).
//!
//! A scenario that gives the `date` of Day 1 and its clock's
//! `utc_offset` has day and night from the real sun ([`super::light`]).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use olive_drab_terrain::{Point, Terrain};
use serde::{Deserialize, Serialize};

use super::costmap::CostMap;
use super::light::{Calendar, Light, LightChange};
use super::route::Mover;
use super::stats::{Stats, Weather};
use crate::clock::{self, Time};
use crate::error::read_file;
use crate::judgment::Judgment;
use crate::orders::Response;
use crate::rules::{ConditionKind, Timing};
use crate::scenario::ConditionWindow;
use crate::units::{Side, Strength, UnitId};
use crate::{Error, Result};

/// A loaded, checked scenario on a terrain map.
pub struct Scenario {
    pub name: String,
    /// The terrain package's folder.
    pub terrain_dir: PathBuf,
    pub terrain: Terrain,
    pub stats: Stats,
    pub map: CostMap,
    pub start: Time,
    pub end: Time,
    /// The date of Day 1 and the clock's offset from UTC, for a scenario
    /// with day and night.
    pub calendar: Option<Calendar>,
    /// The light over the middle of the map: at the start, then each
    /// change until the end. Empty without a calendar: always day.
    pub light: Vec<LightChange>,
    /// Each side's name, such as `NATO battle group`.
    pub sides: BTreeMap<Side, String>,
    /// What each side is there to do, in words, for a scenario that says.
    /// Nothing in the engine reads it: it is for the side's players.
    pub missions: BTreeMap<Side, String>,
    /// Each side's ways on and off the map.
    pub ways: BTreeMap<Side, Vec<Way>>,
    pub units: Vec<UnitSetup>,
    pub conditions: Vec<ConditionWindow>,
    /// Orders in the order they arrive.
    pub orders: Vec<ScriptedOrder>,
    /// The rules for sight and contact, or `None` when units pass each
    /// other unseen, as in a movement test.
    pub contact: Option<ContactRules>,
    /// The dice's seed: the same seed always gives the same run.
    pub seed: u64,
}

/// The sector rules the map keeps for contact: response windows and dice
/// from `timing.toml`, and the band (J3), consequences (J4), default
/// responses (J5) and how fast reports go stale from `judgment.toml`.
#[derive(Clone, Debug)]
pub struct ContactRules {
    pub judgment: Judgment,
    pub timing: Timing,
}

/// A standing instruction for contact: one primary response from the
/// decision menu, with an optional limit and fallback, such as "hold, but
/// withdraw to FE 5300 9800 once depleted".
#[derive(Clone, Debug, PartialEq)]
pub struct OnContact {
    pub response: Response,
    /// Withdraw instead once the unit's strength falls to this level.
    pub withdraw_at: Option<Strength>,
    /// Where to withdraw to. Without it, or when the side knows of an
    /// enemy near it, the unit falls back away from the enemy (J6).
    pub withdraw_to: Option<Point>,
}

/// What a unit does with a move that a contact paused, once it is out of
/// the contact (S9). An order that doesn't say leaves it to the engine:
/// the move goes on unless the rest of its route passes near an enemy
/// unit, or the unit probed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AfterContact {
    /// The move goes on, whatever enemy its route passes, and after a
    /// probe too. A broken unit still stops.
    GoOn,
    /// The move closes, and the unit waits for its next order.
    Wait,
}

/// A unit as the scenario places it.
#[derive(Clone, Debug, PartialEq)]
pub struct UnitSetup {
    pub id: UnitId,
    pub name: String,
    pub side: Side,
    /// Its unit type in the stats, such as `infantry`.
    pub kind: String,
    pub at: Point,
    /// When it comes onto the map, by one of its side's ways, if it is
    /// not there from the start.
    pub arrives: Option<Time>,
}

/// How near a way a unit that arrives later must start, and how near the
/// map's edge a way must lie, in metres.
pub const ON_WAY_M: f64 = 100.0;

/// A way on or off the map for one side: a place on the map's edge, or a
/// straight stretch of it, where its units come onto the map and leave
/// it.
#[derive(Clone, Debug, PartialEq)]
pub struct Way {
    /// Such as `DK16 east, toward Lithuania`.
    pub name: String,
    /// One end of the stretch, and the other: the same point for a way
    /// that is one place.
    pub from: Point,
    pub to: Point,
}

impl Way {
    /// The point of the way nearest `p`.
    pub fn nearest(&self, p: Point) -> Point {
        let (a, b) = (self.from, self.to);
        let d = [f64::from(b[0] - a[0]), f64::from(b[1] - a[1])];
        let length2 = d[0] * d[0] + d[1] * d[1];
        if length2 == 0.0 {
            return a;
        }
        let f = ((f64::from(p[0] - a[0]) * d[0] + f64::from(p[1] - a[1]) * d[1]) / length2)
            .clamp(0.0, 1.0);
        [
            a[0] + (d[0] * f).round() as i32,
            a[1] + (d[1] * f).round() as i32,
        ]
    }

    /// How far `p` is from the way, in metres.
    pub fn distance_m(&self, p: Point) -> f64 {
        olive_drab_terrain::query::distance_m(p, self.nearest(p))
    }
}

/// An order a commander submits at a set time.
#[derive(Clone, Debug, PartialEq)]
pub struct ScriptedOrder {
    pub at: Time,
    pub order: Order,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Order {
    pub id: String,
    pub unit: UnitId,
    pub action: Action,
    /// The commander's intent, in words.
    pub purpose: String,
    /// The standing instruction for contact while this order is the
    /// unit's last.
    pub on_contact: Option<OnContact>,
    /// What becomes of the move if a contact pauses it.
    pub after_contact: Option<AfterContact>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    /// Move to a point, passing each `via` point in turn. A deliberate
    /// move takes at least `at_least_minutes`.
    Move {
        to: Point,
        via: Vec<Point>,
        at_least_minutes: Option<u32>,
    },
    /// Stop where it is, or stay.
    Hold,
    /// Stop where it is, or stay, and watch closely: it sees farther
    /// (S12).
    Observe,
    /// Stop where it is, or stay, and reorganize: out of contact it gets
    /// back readiness sooner than holding, then strength (S13), but sees
    /// less far meanwhile (S12).
    Reorganize,
    /// Leave the map by one of the side's ways, named `by`: move to the
    /// nearest point of it, passing each `via` point in turn, and leave
    /// there. Getting there is a formal withdrawal from the scenario.
    Leave {
        by: String,
        via: Vec<Point>,
        at_least_minutes: Option<u32>,
    },
    /// Go on with what it is doing, under new instructions: for contact,
    /// and for a move that a contact pauses.
    Instruct,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ScenarioFile {
    name: String,
    terrain: PathBuf,
    stats: PathBuf,
    #[serde(default = "yes")]
    contact: bool,
    #[serde(default)]
    judgment: Option<PathBuf>,
    #[serde(default)]
    timing: Option<PathBuf>,
    #[serde(default)]
    seed: Option<u64>,
    start: String,
    end: String,
    #[serde(default)]
    date: Option<String>,
    #[serde(default)]
    utc_offset: Option<String>,
    sides: BTreeMap<String, SideFile>,
    units: Vec<UnitFile>,
    #[serde(default)]
    conditions: Vec<ConditionFile>,
    #[serde(default)]
    orders: Vec<OrderFile>,
}

fn yes() -> bool {
    true
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SideFile {
    name: String,
    #[serde(default)]
    mission: Option<String>,
    #[serde(default)]
    ways: Vec<WayFile>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WayFile {
    name: String,
    #[serde(default)]
    at: Option<String>,
    #[serde(default)]
    from: Option<String>,
    #[serde(default)]
    to: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UnitFile {
    id: String,
    name: String,
    side: Side,
    #[serde(rename = "type")]
    kind: String,
    at: String,
    #[serde(default)]
    arrives: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ConditionFile {
    kind: ConditionKind,
    from: String,
    until: String,
}

/// What an order tells a unit to do, as written.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ActionKind {
    Move,
    Hold,
    Observe,
    Reorganize,
    Leave,
    /// Changes the unit's instructions, and nothing else.
    Instruct,
}

/// A standing instruction for contact, as written.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct OnContactText {
    pub response: Response,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub withdraw_at: Option<Strength>,
    /// A grid reference.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub withdraw_to: Option<String>,
}

/// An order as a commander writes it: in a scenario's script, where an
/// `at` time goes with it, or while the world runs, when it counts from
/// the moment it is given ([`super::World::give`]). Places are grid
/// references; [`Scenario::read_order`] checks them and the rest.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct OrderText {
    pub unit: String,
    /// The order's name. Without one, the engine names it after the
    /// unit: `N1-1`, `N1-2` and so on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub action: ActionKind,
    /// Where to move to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
    /// The way to leave the map by.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub via: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at_least_minutes: Option<u32>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub purpose: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on_contact: Option<OnContactText>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after_contact: Option<AfterContact>,
}

impl OrderText {
    /// An order with nothing but its unit and action.
    pub fn new(unit: &str, action: ActionKind) -> OrderText {
        OrderText {
            unit: unit.to_string(),
            id: None,
            action,
            to: None,
            by: None,
            via: Vec::new(),
            at_least_minutes: None,
            purpose: String::new(),
            on_contact: None,
            after_contact: None,
        }
    }
}

/// An order in a scenario's script: an [`OrderText`] with the time it
/// arrives. Its fields stay in step with [`OrderText`]'s.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OrderFile {
    at: String,
    unit: String,
    #[serde(default)]
    id: Option<String>,
    action: ActionKind,
    #[serde(default)]
    to: Option<String>,
    #[serde(default)]
    by: Option<String>,
    #[serde(default)]
    via: Vec<String>,
    #[serde(default)]
    at_least_minutes: Option<u32>,
    #[serde(default)]
    purpose: String,
    #[serde(default)]
    on_contact: Option<OnContactText>,
    #[serde(default)]
    after_contact: Option<AfterContact>,
}

impl OrderFile {
    fn split(self) -> (String, OrderText) {
        let text = OrderText {
            unit: self.unit,
            id: self.id,
            action: self.action,
            to: self.to,
            by: self.by,
            via: self.via,
            at_least_minutes: self.at_least_minutes,
            purpose: self.purpose,
            on_contact: self.on_contact,
            after_contact: self.after_contact,
        };
        (self.at, text)
    }
}

/// True when a scenario file's text names a terrain map, so it is a
/// scenario on a terrain map rather than on sectors.
pub fn is_terrain_scenario(text: &str) -> bool {
    toml::from_str::<toml::Table>(text).is_ok_and(|t| t.contains_key("terrain"))
}

impl Scenario {
    /// Loads and checks a scenario file.
    pub fn load(path: &Path) -> Result<Scenario> {
        let text = read_file(path)?;
        let base = path.parent().unwrap_or(Path::new("."));
        Scenario::parse(&text, base).map_err(|e| Error::new(format!("{}: {e}", path.display())))
    }

    /// Parses and checks scenario text. `base` is the folder the map,
    /// stats and rules paths are relative to.
    pub fn parse(text: &str, base: &Path) -> Result<Scenario> {
        let file: ScenarioFile = toml::from_str(text).map_err(|e| Error::new(e.to_string()))?;
        let terrain_dir = base.join(&file.terrain);
        let terrain = Terrain::load(&terrain_dir)?;
        let stats = Stats::load(&base.join(&file.stats))?;
        let rules = match (file.contact, &file.judgment, &file.timing) {
            (false, _, _) => None,
            (true, Some(judgment), Some(timing)) => Some(ContactRules {
                judgment: Judgment::load(&base.join(judgment))?,
                timing: Timing::load(&base.join(timing))?,
            }),
            (true, _, _) => {
                return Err(Error::new(
                    "units see and fight each other, so the scenario needs `judgment` and `timing` files; write `contact = false` for a test of movement alone",
                ));
            }
        };
        Scenario::build(file, terrain_dir, terrain, stats, rules)
    }

    /// Parses scenario text on a map, stats and rules already loaded, as
    /// tests do. The text's own paths are not read.
    pub fn parse_on(
        text: &str,
        terrain: Terrain,
        stats: Stats,
        rules: Option<ContactRules>,
    ) -> Result<Scenario> {
        let file: ScenarioFile = toml::from_str(text).map_err(|e| Error::new(e.to_string()))?;
        let rules = if file.contact { rules } else { None };
        if file.contact && rules.is_none() {
            return Err(Error::new("units see and fight each other: give the rules"));
        }
        Scenario::build(file, PathBuf::new(), terrain, stats, rules)
    }

    fn build(
        file: ScenarioFile,
        terrain_dir: PathBuf,
        terrain: Terrain,
        stats: Stats,
        contact: Option<ContactRules>,
    ) -> Result<Scenario> {
        if contact.is_some() && file.seed.is_none() {
            return Err(Error::new(
                "units see and fight each other, so the scenario needs a `seed` for the dice",
            ));
        }
        let start = clock::parse(&file.start)?;
        let end = clock::parse(&file.end)?;
        if end <= start {
            return Err(Error::new("the scenario must end after it starts"));
        }
        let frame = *terrain.frame();
        let calendar = match (&file.date, &file.utc_offset) {
            (None, None) => None,
            (Some(date), Some(offset)) => Some(Calendar::parse(date, offset)?),
            (Some(_), None) => {
                return Err(Error::new(
                    "the scenario gives a `date`, so it needs a `utc_offset` too: how far its clock runs ahead of UTC, such as \"+01:00\"",
                ));
            }
            (None, Some(_)) => {
                return Err(Error::new(
                    "the scenario gives a `utc_offset`, so it needs a `date` too: the date of Day 1, such as \"2026-12-01\"",
                ));
            }
        };
        let light = calendar.map_or_else(Vec::new, |c| {
            let (lat, lon) = frame.utm().inverse(
                f64::from(frame.west_m) + f64::from(frame.width_m) / 2.0,
                f64::from(frame.south_m) + f64::from(frame.height_m) / 2.0,
            );
            c.light(lat, lon, start, end)
        });
        let point = |reference: &str, what: &str| -> Result<Point> {
            let p = frame
                .point_of(reference)
                .map_err(|e| Error::new(format!("{what}: {e}")))?;
            if frame.contains(p) {
                Ok(p)
            } else {
                Err(Error::new(format!(
                    "{what}: {reference} is off the {} map",
                    terrain.manifest.name
                )))
            }
        };

        let (width, height) = frame.size_dm();
        // How far a point lies from each of the map's edges, west, south,
        // east and north, in metres, and from the nearest.
        let edges_m = |p: Point| {
            [p[0], p[1], width - 1 - p[0], height - 1 - p[1]].map(|dm| f64::from(dm) / 10.0)
        };
        let from_edge_m = |p: Point| edges_m(p).into_iter().fold(f64::INFINITY, f64::min);
        let mut sides = BTreeMap::new();
        let mut missions = BTreeMap::new();
        let mut ways: BTreeMap<Side, Vec<Way>> = BTreeMap::new();
        for (key, s) in file.sides {
            let side = match key.as_str() {
                "nato" => Side::Nato,
                "russia" => Side::Russia,
                other => {
                    return Err(Error::new(format!(
                        "unknown side \"{other}\"; use nato or russia"
                    )));
                }
            };
            sides.insert(side, s.name);
            if let Some(mission) = s.mission {
                // One paragraph, however the file breaks its lines.
                let words: Vec<&str> = mission.split_whitespace().collect();
                missions.insert(side, words.join(" "));
            }
            let mut list: Vec<Way> = Vec::new();
            for w in s.ways {
                let what = format!("{side}'s way \"{}\"", w.name);
                if list.iter().any(|o| o.name == w.name) {
                    return Err(Error::new(format!("{what} is listed twice")));
                }
                let (from, to) = match (&w.at, &w.from, &w.to) {
                    (Some(at), None, None) => {
                        let p = point(at, &what)?;
                        (p, p)
                    }
                    (None, Some(from), Some(to)) => (point(from, &what)?, point(to, &what)?),
                    _ => {
                        return Err(Error::new(format!(
                            "{what} needs either `at`, for one place, or `from` and `to`, for a stretch of the map's edge"
                        )));
                    }
                };
                for p in [from, to] {
                    if from_edge_m(p) > ON_WAY_M {
                        return Err(Error::new(format!(
                            "{what}: {} is {} from the map's edge; a way on and off the map must lie within {}",
                            short_ref(&terrain, p),
                            super::route::distance(from_edge_m(p)),
                            super::route::distance(ON_WAY_M)
                        )));
                    }
                }
                // A stretch runs along one edge: with both ends near the
                // same edge, all of it is, and it does not cut across the
                // map.
                let (a, b) = (edges_m(from), edges_m(to));
                if !(0..4).any(|e| a[e] <= ON_WAY_M && b[e] <= ON_WAY_M) {
                    return Err(Error::new(format!(
                        "{what}: {} and {} are not near the same edge of the map; a stretch must run along one edge, within {} of it",
                        short_ref(&terrain, from),
                        short_ref(&terrain, to),
                        super::route::distance(ON_WAY_M)
                    )));
                }
                list.push(Way {
                    name: w.name,
                    from,
                    to,
                });
            }
            ways.insert(side, list);
        }
        for side in Side::BOTH {
            if !sides.contains_key(&side) {
                return Err(Error::new(format!(
                    "the scenario needs a [sides.{}] table",
                    side.label().to_lowercase()
                )));
            }
        }

        let map = CostMap::new(&terrain, &stats);
        let mut units = Vec::new();
        let mut ids = BTreeSet::new();
        for u in file.units {
            if !ids.insert(u.id.clone()) {
                return Err(Error::new(format!("unit {} is listed twice", u.id)));
            }
            let what = format!("unit {}", u.id);
            let kind = stats.unit_type(&u.kind).ok_or_else(|| {
                Error::new(format!(
                    "{what} is a \"{}\", which is not a unit type in the stats",
                    u.kind
                ))
            })?;
            let at = point(&u.at, &what)?;
            let mover = Mover::new(&map, &stats, kind, Weather::CLEAR);
            if !mover.can_stand(at) {
                // Name the place to 10 m when the middle of that square is
                // somewhere it can stand, and to 1 m when it is not, so the
                // reference given works when copied into the file.
                let nearest = match mover.nearest_footing(at) {
                    Some(p) => {
                        let ten = short_ref(&terrain, p);
                        let works = frame.point_of(&ten).is_ok_and(|q| mover.can_stand(q));
                        let named = if works {
                            ten
                        } else {
                            let full = frame.grid_ref(p, 5);
                            full.split_once(' ')
                                .map_or(full.clone(), |(_, r)| r.to_string())
                        };
                        format!("; the nearest place it can is {named}")
                    }
                    None => String::new(),
                };
                return Err(Error::new(format!(
                    "{what}, a {}, starts at {}, where it cannot stand{nearest}",
                    kind.name, u.at
                )));
            }
            let arrives = match &u.arrives {
                None => None,
                Some(text) => {
                    let t = clock::parse(text)?;
                    if t < start || t >= end {
                        return Err(Error::new(format!(
                            "{what} arrives at {text}, outside the scenario's time"
                        )));
                    }
                    let side_ways = &ways[&u.side];
                    let nearest = side_ways
                        .iter()
                        .map(|w| w.distance_m(at))
                        .fold(f64::INFINITY, f64::min);
                    if side_ways.is_empty() {
                        return Err(Error::new(format!(
                            "{what} arrives at {text}, but {} has no way onto the map: give it [[sides.{}.ways]]",
                            u.side,
                            u.side.label().to_lowercase()
                        )));
                    }
                    if nearest > ON_WAY_M {
                        return Err(Error::new(format!(
                            "{what} arrives at {text}, so it comes on by one of {}'s ways, but {} is {} from the nearest; it must be within {}",
                            u.side,
                            u.at,
                            super::route::distance(nearest),
                            super::route::distance(ON_WAY_M)
                        )));
                    }
                    Some(t)
                }
            };
            units.push(UnitSetup {
                id: u.id,
                name: u.name,
                side: u.side,
                kind: u.kind,
                at,
                arrives,
            });
        }

        let mut conditions = Vec::new();
        for c in file.conditions {
            let window = ConditionWindow {
                kind: c.kind,
                from: clock::parse(&c.from)?,
                until: clock::parse(&c.until)?,
            };
            if window.until <= window.from {
                return Err(Error::new(format!(
                    "{} must end after it starts",
                    c.kind.label()
                )));
            }
            conditions.push(window);
        }

        let mut scenario = Scenario {
            name: file.name,
            terrain_dir,
            terrain,
            stats,
            map,
            start,
            end,
            calendar,
            light,
            sides,
            missions,
            ways,
            units,
            conditions,
            orders: Vec::new(),
            contact,
            seed: file.seed.unwrap_or(0),
        };
        let mut order_ids = BTreeSet::new();
        let mut per_unit: BTreeMap<String, u32> = BTreeMap::new();
        for o in file.orders {
            let (at_text, text) = o.split();
            let arrives = scenario.unit_setup(&text.unit)?.arrives;
            let at = clock::parse(&at_text)?;
            if at < start || at >= end {
                return Err(Error::new(format!(
                    "order for {} at {at_text} is outside the scenario's time",
                    text.unit
                )));
            }
            let n = per_unit.entry(text.unit.clone()).or_insert(0);
            *n += 1;
            let id = text
                .id
                .clone()
                .unwrap_or_else(|| format!("{}-{n}", text.unit));
            if !order_ids.insert(id.clone()) {
                return Err(Error::new(format!("order id {id} is used twice")));
            }
            if let Some(arrives) = arrives
                && at < arrives
            {
                return Err(Error::new(format!(
                    "order {id} comes at {at_text}, before {} arrives at {}",
                    text.unit,
                    clock::format(arrives)
                )));
            }
            let order = scenario.read_order(text, id)?;
            scenario.orders.push(ScriptedOrder { at, order });
        }
        // Earliest first; orders at the same moment keep their file order.
        scenario.orders.sort_by_key(|o| o.at);
        Ok(scenario)
    }

    /// The light at a moment: always day in a scenario without a
    /// calendar.
    pub fn light_at(&self, t: Time) -> Light {
        match self.light.partition_point(|c| c.at <= t) {
            0 => Light::Day,
            i => self.light[i - 1].light,
        }
    }

    /// The unit an order names.
    fn unit_setup(&self, unit: &str) -> Result<&UnitSetup> {
        self.units.iter().find(|u| u.id == unit).ok_or_else(|| {
            Error::new(format!(
                "an order names unit {unit}, which is not in the scenario"
            ))
        })
    }

    /// A grid reference as a point on the map. `what` names the thing it
    /// places, for the error.
    fn point(&self, reference: &str, what: &str) -> Result<Point> {
        let frame = self.terrain.frame();
        let p = frame
            .point_of(reference)
            .map_err(|e| Error::new(format!("{what}: {e}")))?;
        if frame.contains(p) {
            Ok(p)
        } else {
            Err(Error::new(format!(
                "{what}: {reference} is off the {} map",
                self.terrain.manifest.name
            )))
        }
    }

    /// Checks an order as written and reads its places, for the order
    /// named `id`: in a scenario's script or while the world runs. When
    /// it arrives is for the caller to check.
    pub fn read_order(&self, text: OrderText, id: String) -> Result<Order> {
        let unit_side = self.unit_setup(&text.unit)?.side;
        let OrderText {
            unit,
            action,
            to,
            by,
            via,
            at_least_minutes,
            purpose,
            on_contact,
            after_contact,
            ..
        } = text;
        let what = format!("order {id}");
        if by.is_some() && action != ActionKind::Leave {
            return Err(Error::new(format!(
                "{what} names a way with `by`, which only an order to leave takes"
            )));
        }
        let unfought = "but units do not see or fight each other in this scenario";
        if self.contact.is_none() {
            if action == ActionKind::Instruct {
                return Err(Error::new(format!(
                    "{what} gives instructions for contact, {unfought}"
                )));
            }
            if after_contact.is_some() {
                return Err(Error::new(format!(
                    "{what} says what the unit does after a contact, {unfought}"
                )));
            }
        }
        let on_contact = match on_contact {
            None => None,
            Some(_) if self.contact.is_none() => {
                return Err(Error::new(format!(
                    "{what} gives an on_contact instruction, {unfought}"
                )));
            }
            Some(c) => Some(OnContact {
                response: c.response,
                withdraw_at: c.withdraw_at,
                withdraw_to: c
                    .withdraw_to
                    .as_deref()
                    .map(|r| self.point(r, &what))
                    .transpose()?,
            }),
        };
        let read_via =
            || -> Result<Vec<Point>> { via.iter().map(|v| self.point(v, &what)).collect() };
        let action = match action {
            ActionKind::Leave => {
                if to.is_some() {
                    return Err(Error::new(format!(
                        "{what} leaves the map, so it takes no `to`: name one of {unit_side}'s ways with `by`"
                    )));
                }
                let names: Vec<&str> = self.ways[&unit_side]
                    .iter()
                    .map(|w| w.name.as_str())
                    .collect();
                let by = by.ok_or_else(|| {
                    Error::new(format!(
                        "{what} leaves the map but names no way: give `by`, one of {unit_side}'s ways"
                    ))
                })?;
                if !names.contains(&by.as_str()) {
                    let known = if names.is_empty() {
                        format!("{unit_side} has no ways off the map")
                    } else {
                        format!("{unit_side}'s ways are \"{}\"", names.join("\", \""))
                    };
                    return Err(Error::new(format!(
                        "{what} leaves by \"{by}\", which is not one of its side's ways: {known}"
                    )));
                }
                Action::Leave {
                    by,
                    via: read_via()?,
                    at_least_minutes,
                }
            }
            ActionKind::Move => {
                let to = to.ok_or_else(|| Error::new(format!("{what} moves but has no `to`")))?;
                Action::Move {
                    to: self.point(&to, &what)?,
                    via: read_via()?,
                    at_least_minutes,
                }
            }
            ActionKind::Hold | ActionKind::Observe | ActionKind::Reorganize => {
                let verb = match action {
                    ActionKind::Hold => "holds",
                    ActionKind::Observe => "observes",
                    _ => "reorganizes",
                };
                if to.is_some() || !via.is_empty() {
                    return Err(Error::new(format!(
                        "{what} {verb} where the unit stands, so it takes no `to` or `via`"
                    )));
                }
                if at_least_minutes.is_some() {
                    return Err(Error::new(format!(
                        "{what} {verb} where the unit stands, so it takes no `at_least_minutes`"
                    )));
                }
                if after_contact.is_some() {
                    return Err(Error::new(format!(
                        "{what} {verb} where the unit stands, so it takes no `after_contact`: a contact has no move of its to pause"
                    )));
                }
                match action {
                    ActionKind::Hold => Action::Hold,
                    ActionKind::Observe => Action::Observe,
                    _ => Action::Reorganize,
                }
            }
            ActionKind::Instruct => {
                if to.is_some() || !via.is_empty() || at_least_minutes.is_some() {
                    return Err(Error::new(format!(
                        "{what} only changes the unit's instructions, so it takes no `to`, `via` or `at_least_minutes`"
                    )));
                }
                Action::Instruct
            }
        };
        Ok(Order {
            id,
            unit,
            action,
            purpose,
            on_contact,
            after_contact,
        })
    }
}

impl Scenario {
    /// The side's way nearest a point: the one a unit starting there
    /// comes onto the map by.
    pub fn nearest_way(&self, side: Side, p: Point) -> Option<&Way> {
        self.ways
            .get(&side)?
            .iter()
            .min_by(|a, b| a.distance_m(p).total_cmp(&b.distance_m(p)))
    }
}

/// A point's grid reference to 10 m, without the zone and band, as
/// people give them inside one map: `FE 5374 9773`.
pub fn short_ref(terrain: &Terrain, p: Point) -> String {
    let full = terrain.frame().grid_ref(p, 4);
    match full.split_once(' ') {
        Some((_, rest)) => rest.to_string(),
        None => full,
    }
}

#[cfg(test)]
mod tests {
    use olive_drab_terrain::query::distance_m;

    use super::*;
    use crate::field::testmap::{
        grid, m, nato_ways, scenario_from, scenario_on, stats, unit, valley, valley_scenario,
        with_pond,
    };

    fn error(rest: &str) -> String {
        match valley_scenario(rest, false, stats()) {
            Ok(_) => panic!("the scenario loads:\n{rest}"),
            Err(e) => e.to_string(),
        }
    }

    fn order(at: &str, unit: &str, action: &str, rest: &str) -> String {
        format!("\n[[orders]]\nat = \"{at}\"\nunit = \"{unit}\"\naction = \"{action}\"\n{rest}\n")
    }

    #[test]
    fn an_order_as_written_reads_back_from_json() {
        let text = OrderText {
            unit: "N1".into(),
            id: Some("out".into()),
            action: ActionKind::Leave,
            to: None,
            by: Some("Polna east".into()),
            via: vec!["FE 4810 9310".into()],
            at_least_minutes: Some(5),
            purpose: "Get out over the bridge.".into(),
            on_contact: Some(OnContactText {
                response: Response::Withdraw,
                withdraw_at: Some(Strength::Depleted),
                withdraw_to: Some("FE 4838 9356".into()),
            }),
            after_contact: Some(AfterContact::GoOn),
        };
        let json = serde_json::to_string(&text).expect("it writes");
        assert_eq!(
            json,
            r#"{"unit":"N1","id":"out","action":"leave","by":"Polna east","via":["FE 4810 9310"],"at_least_minutes":5,"purpose":"Get out over the bridge.","on_contact":{"response":"withdraw","withdraw_at":"depleted","withdraw_to":"FE 4838 9356"},"after_contact":"go_on"}"#
        );
        assert_eq!(serde_json::from_str::<OrderText>(&json).ok(), Some(text));
        // A short order writes only what it says.
        let hold = OrderText::new("N1", ActionKind::Hold);
        assert_eq!(
            serde_json::to_string(&hold).ok().as_deref(),
            Some(r#"{"unit":"N1","action":"hold"}"#)
        );
        // An unknown field is a mistake, not something to skip.
        assert!(
            serde_json::from_str::<OrderText>(r#"{"unit":"N1","action":"hold","too":"x"}"#)
                .is_err()
        );
    }

    #[test]
    fn a_scenario_with_a_date_has_day_and_night() {
        let truck = unit("N1", "nato", "truck", m(150.0, 20.0));
        let dated = |top: &str| {
            scenario_from(
                valley(),
                ("D1 14:00", "D2 09:00"),
                top,
                &truck,
                false,
                stats(),
            )
        };
        let s = dated("date = \"2026-12-01\"\nutc_offset = \"+01:00\"").expect("it loads");
        assert_eq!(
            s.calendar,
            Some(Calendar {
                day_one: 20_788,
                utc_offset_s: 3600
            })
        );
        // The valley lies at the south-west corner of the Sejny map.
        let changes: Vec<(String, Light)> = s
            .light
            .iter()
            .map(|c| (clock::format(c.at), c.light))
            .collect();
        let expected = [
            ("D1 14:00", Light::Day),
            ("D1 15:09", Light::Twilight),
            ("D1 15:52", Light::Night),
            ("D2 06:42", Light::Twilight),
            ("D2 07:25", Light::Day),
        ]
        .map(|(t, l)| (t.to_string(), l));
        assert_eq!(changes, expected);
        assert_eq!(s.light_at(clock::parse("D1 14:00").unwrap()), Light::Day);
        assert_eq!(s.light_at(clock::parse("D1 15:08:59").unwrap()), Light::Day);
        assert_eq!(
            s.light_at(clock::parse("D1 15:09").unwrap()),
            Light::Twilight
        );
        assert_eq!(s.light_at(clock::parse("D2 03:00").unwrap()), Light::Night);

        // Without a date, it is always day.
        let s = dated("").expect("it loads");
        assert_eq!(s.calendar, None);
        assert!(s.light.is_empty());
        assert_eq!(s.light_at(clock::parse("D2 03:00").unwrap()), Light::Day);

        let error = |top: &str| dated(top).err().expect("refused").to_string();
        assert!(
            error("date = \"2026-12-01\"").contains("so it needs a `utc_offset` too"),
            "{}",
            error("date = \"2026-12-01\"")
        );
        assert!(error("utc_offset = \"+01:00\"").contains("so it needs a `date` too"));
        assert!(
            error("date = \"2026-11-31\"\nutc_offset = \"+01:00\"")
                .contains("\"2026-11-31\" is not a date like 2026-12-01")
        );
        assert!(
            error("date = \"2026-12-01\"\nutc_offset = \"CET\"")
                .contains("\"CET\" is not an offset from UTC")
        );
    }

    #[test]
    fn a_way_is_a_place_or_a_stretch_on_the_maps_edge() {
        let s = valley_scenario(
            &format!(
                "{}{}",
                nato_ways(),
                unit("N1", "nato", "truck", m(150.0, 20.0))
            ),
            false,
            stats(),
        )
        .expect("the scenario loads");
        let nato = &s.ways[&Side::Nato];
        assert_eq!(nato.len(), 2);
        assert_eq!(nato[0].name, "Polna east");
        assert_eq!(nato[0].from, nato[0].to);
        assert_ne!(nato[1].from, nato[1].to);
        assert!(s.ways[&Side::Russia].is_empty());
        // The point of the stretch nearest a place, and how far it is.
        let p = nato[1].nearest(m(300.0, 500.0));
        assert!(distance_m(p, m(300.0, 599.5)) < 0.01, "{p:?}");
        assert!((nato[1].distance_m(m(300.0, 500.0)) - 99.5).abs() < 0.01);
        assert_eq!(
            s.nearest_way(Side::Nato, m(390.0, 60.0))
                .map(|w| w.name.as_str()),
            Some("Polna east")
        );
        assert_eq!(s.nearest_way(Side::Russia, m(390.0, 60.0)), None);

        let way = |side: &str, name: &str, place: &str| {
            format!(
                "\n[[sides.{side}.ways]]\nname = \"{name}\"\n{place}\n{}",
                unit("N1", "nato", "truck", m(150.0, 20.0))
            )
        };
        let e = error(&way(
            "russia",
            "the middle",
            &format!("at = \"{}\"", grid(m(200.0, 300.0))),
        ));
        assert_eq!(
            e,
            "Russia's way \"the middle\": FE 4820 9330 is 200 m from the map's edge; a way on and off the map must lie within 100 m"
        );
        let e = error(&way(
            "russia",
            "both",
            &format!(
                "at = \"{0}\"\nfrom = \"{0}\"\nto = \"{1}\"",
                grid(m(230.0, 0.5)),
                grid(m(399.0, 0.5))
            ),
        ));
        assert_eq!(
            e,
            "Russia's way \"both\" needs either `at`, for one place, or `from` and `to`, for a stretch of the map's edge"
        );
        // Both ends lie on the map's edge, but not the same edge: the
        // stretch would cut across the map.
        let e = error(&way(
            "russia",
            "across",
            &format!(
                "from = \"{}\"\nto = \"{}\"",
                grid(m(0.5, 300.0)),
                grid(m(399.0, 300.0))
            ),
        ));
        assert_eq!(
            e,
            "Russia's way \"across\": FE 4800 9330 and FE 4839 9330 are not near the same edge of the map; a stretch must run along one edge, within 100 m of it"
        );
        // Around a corner, both ends are near the same edge.
        let s = valley_scenario(
            &way(
                "russia",
                "the corner",
                &format!(
                    "from = \"{}\"\nto = \"{}\"",
                    grid(m(330.0, 0.5)),
                    grid(m(399.0, 60.0))
                ),
            ),
            false,
            stats(),
        )
        .expect("the scenario loads");
        assert_eq!(s.ways[&Side::Russia].len(), 1);
        let e = error(&format!(
            "{}{}",
            nato_ways(),
            way(
                "nato",
                "Polna east",
                &format!("at = \"{}\"", grid(m(0.5, 50.0)))
            )
        ));
        assert_eq!(e, "NATO's way \"Polna east\" is listed twice");
    }

    #[test]
    fn a_unit_that_comes_later_starts_on_one_of_its_sides_ways() {
        let arriving = |id: &str, side: &str, at: Point, time: &str| {
            format!("{}arrives = \"{time}\"\n", unit(id, side, "truck", at))
        };
        let s = valley_scenario(
            &format!(
                "{}{}",
                nato_ways(),
                arriving("N2", "nato", m(399.0, 50.0), "08:10")
            ),
            false,
            stats(),
        )
        .expect("the scenario loads");
        assert_eq!(s.units[0].arrives, clock::parse("08:10").ok());

        let e = error(&format!(
            "{}{}",
            nato_ways(),
            arriving("N2", "nato", m(399.0, 50.0), "09:00")
        ));
        assert_eq!(e, "unit N2 arrives at 09:00, outside the scenario's time");
        let e = error(&arriving("R1", "russia", m(399.0, 50.0), "08:10"));
        assert_eq!(
            e,
            "unit R1 arrives at 08:10, but Russia has no way onto the map: give it [[sides.russia.ways]]"
        );
        let e = error(&format!(
            "{}{}",
            nato_ways(),
            arriving("N2", "nato", m(250.0, 50.0), "08:10")
        ));
        assert_eq!(
            e,
            "unit N2 arrives at 08:10, so it comes on by one of NATO's ways, but 34U FE 48250 93050 is 150 m from the nearest; it must be within 100 m"
        );
        let e = error(&format!(
            "{}{}{}",
            nato_ways(),
            arriving("N2", "nato", m(399.0, 50.0), "08:10"),
            order("08:05", "N2", "hold", "")
        ));
        assert_eq!(
            e,
            "order N2-1 comes at 08:05, before N2 arrives at D1 08:10"
        );
    }

    #[test]
    fn an_order_to_leave_names_one_of_its_sides_ways() {
        let units = format!(
            "{}{}{}",
            nato_ways(),
            unit("N1", "nato", "truck", m(150.0, 20.0)),
            unit("R1", "russia", "truck", m(350.0, 400.0))
        );
        let s = valley_scenario(
            &format!(
                "{units}{}",
                order("08:05", "N1", "leave", "by = \"Polna east\"")
            ),
            false,
            stats(),
        )
        .expect("the scenario loads");
        assert_eq!(
            s.orders[0].order.action,
            Action::Leave {
                by: "Polna east".into(),
                via: vec![],
                at_least_minutes: None
            }
        );

        let wrong = |rest: &str| error(&format!("{units}{rest}"));
        assert_eq!(
            wrong(&order("08:05", "N1", "leave", "by = \"Polna west\"")),
            "order N1-1 leaves by \"Polna west\", which is not one of its side's ways: NATO's ways are \"Polna east\", \"the north edge\""
        );
        assert_eq!(
            wrong(&order("08:05", "N1", "leave", "")),
            "order N1-1 leaves the map but names no way: give `by`, one of NATO's ways"
        );
        assert_eq!(
            wrong(&order(
                "08:05",
                "N1",
                "leave",
                &format!("by = \"Polna east\"\nto = \"{}\"", grid(m(399.0, 50.0)))
            )),
            "order N1-1 leaves the map, so it takes no `to`: name one of NATO's ways with `by`"
        );
        assert_eq!(
            wrong(&order(
                "08:05",
                "N1",
                "move",
                &format!("by = \"Polna east\"\nto = \"{}\"", grid(m(399.0, 50.0)))
            )),
            "order N1-1 names a way with `by`, which only an order to leave takes"
        );
        assert_eq!(
            wrong(&order("08:05", "R1", "leave", "by = \"the south edge\"")),
            "order R1-1 leaves by \"the south edge\", which is not one of its side's ways: Russia has no ways off the map"
        );
    }

    #[test]
    fn a_unit_where_it_cannot_stand_is_told_where_it_can_to_the_metre() {
        // The truck stands in the pond, 7 m from its west shore. The middle
        // of the 10 m square on that shore is water, so the place it can
        // stand is given to the metre.
        let Err(e) = scenario_on(
            with_pond(),
            &unit("N1", "nato", "truck", m(262.0, 415.0)),
            false,
            stats(),
        ) else {
            panic!("a truck in a pond");
        };
        let e = e.to_string();
        let (_, named) = e
            .split_once("; the nearest place it can is ")
            .unwrap_or_else(|| panic!("no place given: {e}"));
        assert_eq!(named, "FE 48254 93415");
        // That reference works when copied into the file.
        let there = format!(
            "[[units]]\nid = \"N1\"\nname = \"N1 of the test\"\nside = \"nato\"\ntype = \"truck\"\nat = \"{named}\"\n"
        );
        scenario_on(with_pond(), &there, false, stats()).expect("the truck can stand there");
    }
}
