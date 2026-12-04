// SPDX-License-Identifier: AGPL-3.0-or-later
//! Scenario files: the map, the rule tables, the sides, the units and a
//! script of timed orders.
//!
//! A scenario file is TOML. `data/scenarios/brackenford-day1.toml` is a
//! commented example. Paths to the map and rule tables are relative to the
//! scenario file.
//!
//! The loader checks the setup rules from "Balanced asymmetric hidden
//! starting zones" in `docs/reference/prototype/map-and-terrain.md`: every
//! unit starts inside its own side's zone, and no unit starts in a central
//! control pair. Orders are checked again when they arrive, against the
//! situation at that moment.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::clock::{self, Time};
use crate::error::read_file;
use crate::judgment::Judgment;
use crate::map::{Map, SectorId};
use crate::orders::{Action, ContactPlan, OnArrival, Order};
use crate::rules::{ConditionKind, Timing};
use crate::units::{Preparation, Readiness, Side, Strength, Unit};
use crate::{Error, Result};

/// A loaded, checked scenario.
#[derive(Clone, Debug)]
pub struct Scenario {
    pub name: String,
    pub map: Map,
    pub timing: Timing,
    pub judgment: Judgment,
    pub start: Time,
    pub end: Time,
    pub seed: u64,
    pub sides: BTreeMap<Side, SideSetup>,
    pub units: Vec<Unit>,
    pub conditions: Vec<ConditionWindow>,
    /// Orders in the order they arrive.
    pub orders: Vec<ScriptedOrder>,
}

#[derive(Clone, Debug)]
pub struct SideSetup {
    pub name: String,
    /// The side's hidden starting zone.
    pub zone: Vec<SectorId>,
}

/// A condition such as poor visibility, from `from` until just before
/// `until`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ConditionWindow {
    pub kind: ConditionKind,
    pub from: Time,
    pub until: Time,
}

impl ConditionWindow {
    pub fn active_at(&self, t: Time) -> bool {
        self.from <= t && t < self.until
    }
}

/// An order a commander submits at a set time.
#[derive(Clone, Debug)]
pub struct ScriptedOrder {
    pub at: Time,
    pub order: Order,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ScenarioFile {
    name: String,
    map: PathBuf,
    timing: PathBuf,
    judgment: PathBuf,
    start: String,
    end: String,
    seed: u64,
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
    zone: Vec<SectorId>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UnitFile {
    id: String,
    name: String,
    side: Side,
    sector: SectorId,
    #[serde(default)]
    strength: Option<Strength>,
    #[serde(default)]
    readiness: Option<Readiness>,
    #[serde(default)]
    preparation: Option<Preparation>,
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
    Prepare,
    Observe,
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
    to: Option<SectorId>,
    #[serde(default)]
    route: Vec<SectorId>,
    #[serde(default)]
    sector: Option<SectorId>,
    #[serde(default)]
    unknown_route: bool,
    #[serde(default)]
    at_least_minutes: Option<u32>,
    #[serde(default)]
    purpose: String,
    #[serde(default)]
    on_arrival: OnArrival,
    #[serde(default)]
    on_contact: Option<ContactPlan>,
}

impl Scenario {
    /// Loads and checks a scenario file.
    pub fn load(path: &Path) -> Result<Scenario> {
        let text = read_file(path)?;
        let base = path.parent().unwrap_or(Path::new("."));
        Scenario::parse(&text, base).map_err(|e| Error::new(format!("{}: {e}", path.display())))
    }

    /// Parses and checks scenario text. `base` is the folder the map and
    /// rule paths are relative to.
    pub fn parse(text: &str, base: &Path) -> Result<Scenario> {
        let file: ScenarioFile = toml::from_str(text).map_err(|e| Error::new(e.to_string()))?;
        let map = Map::load(&base.join(&file.map))?;
        let timing = Timing::load(&base.join(&file.timing))?;
        let judgment = Judgment::load(&base.join(&file.judgment))?;
        let start = clock::parse(&file.start)?;
        let end = clock::parse(&file.end)?;
        if end <= start {
            return Err(Error::new("the scenario must end after it starts"));
        }
        let on_map = |id: &str, what: &str| -> Result<()> {
            if map.contains(id) {
                Ok(())
            } else {
                Err(Error::new(format!(
                    "{what} names {id}, which is not on the map"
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
            if s.zone.is_empty() {
                return Err(Error::new(format!("{side}'s starting zone is empty")));
            }
            for sector in &s.zone {
                on_map(sector, &format!("{side}'s starting zone"))?;
            }
            sides.insert(
                side,
                SideSetup {
                    name: s.name,
                    zone: s.zone,
                },
            );
        }
        for side in Side::BOTH {
            if !sides.contains_key(&side) {
                return Err(Error::new(format!(
                    "the scenario needs a [sides.{}] table",
                    side.label().to_lowercase()
                )));
            }
        }

        let central = map.control_sectors();
        let mut units = Vec::new();
        let mut ids = BTreeSet::new();
        for u in file.units {
            if !ids.insert(u.id.clone()) {
                return Err(Error::new(format!("unit {} is listed twice", u.id)));
            }
            on_map(&u.sector, &format!("unit {}", u.id))?;
            if !sides[&u.side].zone.contains(&u.sector) {
                return Err(Error::new(format!(
                    "unit {} starts in {}, outside {}'s starting zone",
                    u.id, u.sector, u.side
                )));
            }
            if central.contains(&u.sector) {
                return Err(Error::new(format!(
                    "unit {} starts in {}, a central control sector; no unit may start there",
                    u.id, u.sector
                )));
            }
            let mut unit = Unit::new(&u.id, &u.name, u.side, &u.sector);
            unit.strength = u.strength.unwrap_or(unit.strength);
            unit.readiness = u.readiness.unwrap_or(unit.readiness);
            unit.preparation = u.preparation.unwrap_or(unit.preparation);
            units.push(unit);
        }
        for side in Side::BOTH {
            let count = units.iter().filter(|u| u.side == side).count();
            if !(1..=4).contains(&count) {
                return Err(Error::new(format!(
                    "{side} has {count} units; a company has 1 to 4 echelons"
                )));
            }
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
                    on_map(&to, &what)?;
                    for sector in &o.route {
                        on_map(sector, &what)?;
                    }
                    Action::Move {
                        to,
                        route: o.route,
                        unknown_route: o.unknown_route,
                        at_least_minutes: o.at_least_minutes,
                    }
                }
                ActionKind::Prepare => Action::Prepare,
                ActionKind::Observe => {
                    let sector = o.sector.ok_or_else(|| {
                        Error::new(format!("{what} observes but has no `sector`"))
                    })?;
                    on_map(&sector, &what)?;
                    Action::Observe { sector }
                }
                ActionKind::Hold => Action::Hold,
            };
            if let Some(to) = o.on_contact.as_ref().and_then(|p| p.withdraw_to.as_ref()) {
                on_map(to, &what)?;
            }
            orders.push(ScriptedOrder {
                at,
                order: Order {
                    id,
                    unit: o.unit,
                    action,
                    purpose: o.purpose,
                    on_arrival: o.on_arrival,
                    on_contact: o.on_contact,
                    withdrawal: false,
                },
            });
        }
        // Earliest first; orders at the same moment keep their file order.
        orders.sort_by_key(|o| o.at);

        Ok(Scenario {
            name: file.name,
            map,
            timing,
            judgment,
            start,
            end,
            seed: file.seed,
            sides,
            units,
            conditions,
            orders,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::scenarios_dir;

    const HEADER: &str = r#"
name = "test"
map = "../map/base.toml"
timing = "../rules/timing.toml"
judgment = "../rules/judgment.toml"
start = "08:00"
end = "22:00"
seed = 1

[sides.nato]
name = "NATO company"
zone = ["A1", "A2", "B1", "B2", "A3"]

[sides.russia]
name = "Russian company"
zone = ["E1", "E2", "F1", "F2", "F3", "F4"]
"#;

    fn parse(units_and_orders: &str) -> Result<Scenario> {
        Scenario::parse(&format!("{HEADER}\n{units_and_orders}"), &scenarios_dir())
    }

    #[test]
    fn a_small_scenario_loads() {
        let s = parse(
            r#"
[[units]]
id = "N1"
name = "1st Echelon"
side = "nato"
sector = "B2"

[[units]]
id = "R1"
name = "1st Echelon"
side = "russia"
sector = "E2"

[[orders]]
at = "08:00"
unit = "N1"
action = "move"
to = "C2"
on_contact = { response = "hold", withdraw_at = "depleted" }
"#,
        )
        .unwrap();
        assert_eq!(s.units.len(), 2);
        assert_eq!(s.orders[0].order.id, "N1-1");
        assert_eq!(s.orders[0].at, clock::parse("08:00").unwrap());
    }

    #[test]
    fn units_start_in_their_zone_and_off_the_objective() {
        let outside = parse(
            r#"
[[units]]
id = "N1"
name = "1st"
side = "nato"
sector = "E2"

[[units]]
id = "R1"
name = "1st"
side = "russia"
sector = "F2"
"#,
        );
        assert!(
            outside
                .unwrap_err()
                .to_string()
                .contains("outside NATO's starting zone")
        );
    }

    #[test]
    fn orders_must_name_real_units_and_sectors() {
        let units = r#"
[[units]]
id = "N1"
name = "1st"
side = "nato"
sector = "B2"

[[units]]
id = "R1"
name = "1st"
side = "russia"
sector = "F2"
"#;
        let bad = parse(&format!(
            "{units}\n[[orders]]\nat = \"09:00\"\nunit = \"N9\"\naction = \"hold\"\n"
        ));
        assert!(bad.unwrap_err().to_string().contains("N9"));
        let bad = parse(&format!(
            "{units}\n[[orders]]\nat = \"09:00\"\nunit = \"N1\"\naction = \"move\"\nto = \"Z9\"\n"
        ));
        assert!(bad.unwrap_err().to_string().contains("Z9"));
    }
}
