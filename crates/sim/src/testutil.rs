// SPDX-License-Identifier: AGPL-3.0-or-later
//! Shared helpers for the unit tests.

use std::path::PathBuf;

use crate::judgment::Judgment;
use crate::map::Map;
use crate::rules::Timing;
use crate::scenario::Scenario;

pub(crate) fn data_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data")
}

pub(crate) fn scenarios_dir() -> PathBuf {
    data_dir().join("scenarios")
}

pub(crate) fn base_map() -> Map {
    Map::load(&data_dir().join("map/base.toml")).expect("data/map/base.toml loads")
}

pub(crate) fn timing() -> Timing {
    Timing::load(&data_dir().join("rules/timing.toml")).expect("data/rules/timing.toml loads")
}

pub(crate) fn judgment() -> Judgment {
    Judgment::load(&data_dir().join("rules/judgment.toml")).expect("data/rules/judgment.toml loads")
}

/// A Brackenford scenario with the standard zones and the given units,
/// conditions and orders.
pub(crate) fn scenario(body: &str) -> Scenario {
    let text = format!(
        r#"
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
{body}
"#
    );
    Scenario::parse(&text, &scenarios_dir()).expect("test scenario loads")
}

/// A two-unit scenario, N1 in B2 against R1 in E2, with the given orders
/// and conditions.
pub(crate) fn small_scenario(extra: &str) -> Scenario {
    scenario(&format!(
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
{extra}
"#
    ))
}
