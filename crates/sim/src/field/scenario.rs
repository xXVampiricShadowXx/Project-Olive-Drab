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

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use olive_drab_terrain::{Point, Terrain};
use serde::Deserialize;

use super::costmap::CostMap;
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
    /// Each side's name, such as `NATO battle group`.
    pub sides: BTreeMap<Side, String>,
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

/// A unit as the scenario places it.
#[derive(Clone, Debug, PartialEq)]
pub struct UnitSetup {
    pub id: UnitId,
    pub name: String,
    pub side: Side,
    /// Its unit type in the stats, such as `infantry`.
    pub kind: String,
    pub at: Point,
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
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OnContactFile {
    response: Response,
    #[serde(default)]
    withdraw_at: Option<Strength>,
    #[serde(default)]
    withdraw_to: Option<String>,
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
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ConditionFile {
    kind: ConditionKind,
    from: String,
    until: String,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
enum ActionKind {
    Move,
    Hold,
}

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
    via: Vec<String>,
    #[serde(default)]
    at_least_minutes: Option<u32>,
    #[serde(default)]
    purpose: String,
    #[serde(default)]
    on_contact: Option<OnContactFile>,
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

        let mut sides = BTreeMap::new();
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
                let nearest = match mover.nearest_footing(at) {
                    Some(p) => format!("; the nearest place it can is {}", short_ref(&terrain, p)),
                    None => String::new(),
                };
                return Err(Error::new(format!(
                    "{what}, a {}, starts at {}, where it cannot stand{nearest}",
                    kind.name, u.at
                )));
            }
            units.push(UnitSetup {
                id: u.id,
                name: u.name,
                side: u.side,
                kind: u.kind,
                at,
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

        let mut orders = Vec::new();
        let mut order_ids = BTreeSet::new();
        let mut per_unit: BTreeMap<String, u32> = BTreeMap::new();
        for o in file.orders {
            if !ids.contains(&o.unit) {
                return Err(Error::new(format!(
                    "an order names unit {}, which is not in the scenario",
                    o.unit
                )));
            }
            let at = clock::parse(&o.at)?;
            if at < start || at >= end {
                return Err(Error::new(format!(
                    "order for {} at {} is outside the scenario's time",
                    o.unit, o.at
                )));
            }
            let n = per_unit.entry(o.unit.clone()).or_insert(0);
            *n += 1;
            let id = o.id.unwrap_or_else(|| format!("{}-{n}", o.unit));
            if !order_ids.insert(id.clone()) {
                return Err(Error::new(format!("order id {id} is used twice")));
            }
            let what = format!("order {id}");
            let on_contact = match o.on_contact {
                None => None,
                Some(_) if contact.is_none() => {
                    return Err(Error::new(format!(
                        "{what} gives an on_contact instruction, but units do not see or fight each other in this scenario"
                    )));
                }
                Some(c) => Some(OnContact {
                    response: c.response,
                    withdraw_at: c.withdraw_at,
                    withdraw_to: c
                        .withdraw_to
                        .as_deref()
                        .map(|r| point(r, &what))
                        .transpose()?,
                }),
            };
            let action = match o.action {
                ActionKind::Move => {
                    let to =
                        o.to.ok_or_else(|| Error::new(format!("{what} moves but has no `to`")))?;
                    Action::Move {
                        to: point(&to, &what)?,
                        via: o
                            .via
                            .iter()
                            .map(|v| point(v, &what))
                            .collect::<Result<_>>()?,
                        at_least_minutes: o.at_least_minutes,
                    }
                }
                ActionKind::Hold => {
                    if o.to.is_some() || !o.via.is_empty() {
                        return Err(Error::new(format!(
                            "{what} holds, so it takes no `to` or `via`"
                        )));
                    }
                    Action::Hold
                }
            };
            orders.push(ScriptedOrder {
                at,
                order: Order {
                    id,
                    unit: o.unit,
                    action,
                    purpose: o.purpose,
                    on_contact,
                },
            });
        }
        // Earliest first; orders at the same moment keep their file order.
        orders.sort_by_key(|o| o.at);

        Ok(Scenario {
            name: file.name,
            terrain_dir,
            terrain,
            stats,
            map,
            start,
            end,
            sides,
            units,
            conditions,
            orders,
            contact,
            seed: file.seed.unwrap_or(0),
        })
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
