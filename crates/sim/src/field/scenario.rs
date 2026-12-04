// SPDX-License-Identifier: AGPL-3.0-or-later
//! Scenario files on a terrain map: the map, the stats, the sides, the
//! units with their types and grid references, the weather, and a script
//! of timed orders.
//!
//! `data/scenarios/sejny-movement.toml` is a commented example. Paths to
//! the map and the stats are relative to the scenario file. A scenario on
//! a terrain map names a `terrain` folder where a sector scenario names a
//! `map` file; that is how the command line tells them apart.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use olive_drab_terrain::{Point, Terrain};
use serde::Deserialize;

use super::costmap::CostMap;
use super::route::Mover;
use super::stats::{Stats, Weather};
use crate::clock::{self, Time};
use crate::error::read_file;
use crate::rules::ConditionKind;
use crate::scenario::ConditionWindow;
use crate::units::{Side, UnitId};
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
    start: String,
    end: String,
    sides: BTreeMap<String, SideFile>,
    units: Vec<UnitFile>,
    #[serde(default)]
    conditions: Vec<ConditionFile>,
    #[serde(default)]
    orders: Vec<OrderFile>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SideFile {
    name: String,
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

    /// Parses and checks scenario text. `base` is the folder the map and
    /// stats paths are relative to.
    pub fn parse(text: &str, base: &Path) -> Result<Scenario> {
        let file: ScenarioFile = toml::from_str(text).map_err(|e| Error::new(e.to_string()))?;
        let terrain_dir = base.join(&file.terrain);
        let terrain = Terrain::load(&terrain_dir)?;
        let stats = Stats::load(&base.join(&file.stats))?;
        Scenario::build(file, terrain_dir, terrain, stats)
    }

    /// Parses scenario text on a map and stats already loaded, as tests
    /// do.
    pub fn parse_on(text: &str, terrain: Terrain, stats: Stats) -> Result<Scenario> {
        let file: ScenarioFile = toml::from_str(text).map_err(|e| Error::new(e.to_string()))?;
        Scenario::build(file, PathBuf::new(), terrain, stats)
    }

    fn build(
        file: ScenarioFile,
        terrain_dir: PathBuf,
        terrain: Terrain,
        stats: Stats,
    ) -> Result<Scenario> {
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
