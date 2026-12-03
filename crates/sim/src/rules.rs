// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rule tables the docs already state, loaded from
//! `data/rules/timing.toml`.
//!
//! Nothing in this module is a judgment call. Placeholder formulas for the
//! calls a GM makes by judgment live in [`crate::judgment`].

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::Result;
use crate::error::{parse_toml, read_file};
use crate::map::Terrain;

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Timing {
    pub movement: MovementTimes,
    pub actions: ActionTimes,
    pub conditions: ConditionTable,
    pub contact: ContactTimes,
    pub dice: DiceBands,
}

impl Timing {
    pub fn load(path: &Path) -> Result<Timing> {
        parse_toml(&read_file(path)?, path)
    }
}

/// The movement aid: base time to move into one sector.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MovementTimes {
    pub open: u32,
    pub road: u32,
    pub broken: u32,
    pub woods: u32,
    pub built: u32,
    pub difficult_crossing: u32,
    pub unknown_route: u32,
    pub round_to: u32,
}

impl MovementTimes {
    pub fn for_terrain(&self, terrain: Terrain) -> u32 {
        match terrain {
            Terrain::Open => self.open,
            Terrain::Road => self.road,
            Terrain::Broken => self.broken,
            Terrain::Woods => self.woods,
            Terrain::Built => self.built,
        }
    }
}

/// The routine action aid.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActionTimes {
    pub change_formation: u32,
    pub establish_position: u32,
    pub observe_adjacent: u32,
    pub search_town_sector: u32,
    pub resupply: u32,
}

/// A weather or visibility condition a scenario can switch on and off.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConditionKind {
    PoorVisibility,
    HeavyRain,
}

impl ConditionKind {
    pub const ALL: [ConditionKind; 2] = [ConditionKind::PoorVisibility, ConditionKind::HeavyRain];

    pub fn label(self) -> &'static str {
        match self {
            ConditionKind::PoorVisibility => "poor visibility",
            ConditionKind::HeavyRain => "heavy rain",
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConditionTable {
    pub poor_visibility: Adjustment,
    pub heavy_rain: Adjustment,
}

impl ConditionTable {
    pub fn get(&self, kind: ConditionKind) -> &Adjustment {
        match kind {
            ConditionKind::PoorVisibility => &self.poor_visibility,
            ConditionKind::HeavyRain => &self.heavy_rain,
        }
    }
}

/// Minutes a condition adds to each kind of action.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Adjustment {
    #[serde(default)]
    pub movement: u32,
    #[serde(default)]
    pub observation: u32,
    #[serde(default)]
    pub preparation: u32,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContactTimes {
    pub routine_window: u32,
    pub close_contact_window: u32,
    pub pressured_withdrawal: u32,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DiceBands {
    pub poor_max: u8,
    pub mixed_max: u8,
}
