// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the server's tests share: scenarios, a seed to look for, and
//! renaming a side so that anything of it that reaches the other side
//! stands out.

#![allow(dead_code)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use olive_drab_sim::field::Scenario;
use olive_drab_sim::field::scenario::Action;
use olive_drab_sim::units::Side;

/// A seed no other number in a run is likely to match, so that finding
/// it in a seat's messages means the seed leaked.
pub const SEED: u64 = 4_815_162_342;

/// A scenario from `data/scenarios`, with [`SEED`].
pub fn scenario(name: &str) -> Scenario {
    let mut scenario = Scenario::load(&scenario_path(name)).expect("the scenario loads");
    scenario.seed = SEED;
    scenario
}

pub fn scenario_path(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../data/scenarios")
        .join(name)
}

/// A clean folder for one test, under the build's own folder.
pub fn scratch(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/test-scratch/server")
        .join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch folder");
    dir
}

/// Gives everything of `side` the other side cannot know new names, each
/// with `tag` in it: callsigns, unit names, order names and purposes,
/// ways, and the side's own name and mission. The new callsigns run in the
/// opposite order to the old, so that nothing may depend on how they sort
/// either. Returns the callsigns, old to new.
pub fn rename(scenario: &mut Scenario, side: Side, tag: &str) -> BTreeMap<String, String> {
    let ours: Vec<usize> = (0..scenario.units.len())
        .filter(|&i| scenario.units[i].side == side)
        .collect();
    let mut calls = BTreeMap::new();
    for (k, &i) in ours.iter().enumerate() {
        let u = &mut scenario.units[i];
        let new = format!("{tag}{}", 90 - k);
        calls.insert(u.id.clone(), new.clone());
        u.id = new;
        u.name = format!("{tag} formation {}", 90 - k);
    }
    let mut ways = BTreeMap::new();
    if let Some(list) = scenario.ways.get_mut(&side) {
        for (k, w) in list.iter_mut().enumerate() {
            let new = format!("{tag} way {k}");
            ways.insert(w.name.clone(), new.clone());
            w.name = new;
        }
    }
    for (k, o) in scenario.orders.iter_mut().enumerate() {
        let Some(new) = calls.get(&o.order.unit) else {
            continue;
        };
        o.order.unit = new.clone();
        o.order.id = format!("{tag}-{k}");
        o.order.purpose = format!("{tag} intent {k}");
        if let Action::Leave { by, .. } = &mut o.order.action {
            *by = ways[by.as_str()].clone();
        }
    }
    scenario.sides.insert(side, format!("The {tag} formation"));
    scenario
        .missions
        .insert(side, format!("What the {tag} formation is there to do"));
    calls
}
