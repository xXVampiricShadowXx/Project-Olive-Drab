// SPDX-License-Identifier: AGPL-3.0-or-later
//! Control pairs and town control.
//!
//! From "Control state" in `docs/reference/prototype/control-and-victory.md`:
//!
//! - A side controls a pair only with a credible infantry presence in both
//!   sectors: an eligible unit that is not broken, has not formally
//!   withdrawn, and actually occupies the sector. Depleted or shaken units
//!   still count.
//! - If both sides have eligible units in the pair, it is contested.
//! - An empty sector does not contest a pair; it only prevents control.
//! - A side controls the town only when it controls both central pairs,
//!   which also means no opposing eligible unit is in any of the four
//!   sectors.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

use crate::map::{Map, SectorId};
use crate::units::{Side, Unit, UnitId};

/// Controlled, contested or uncontrolled.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "state", content = "side", rename_all = "lowercase")]
pub enum ControlState {
    Controlled(Side),
    Contested,
    Uncontrolled,
}

impl ControlState {
    pub fn label(self) -> String {
        match self {
            ControlState::Controlled(side) => format!("controlled by {side}"),
            ControlState::Contested => "contested".to_string(),
            ControlState::Uncontrolled => "uncontrolled".to_string(),
        }
    }
}

/// The state of one control pair.
pub fn pair_state(sectors: &[SectorId], units: &BTreeMap<UnitId, Unit>) -> ControlState {
    let mut present: BTreeMap<Side, BTreeSet<&str>> = BTreeMap::new();
    for unit in units
        .values()
        .filter(|u| u.is_eligible() && sectors.contains(&u.sector))
    {
        present
            .entry(unit.side)
            .or_default()
            .insert(unit.sector.as_str());
    }
    match present.len() {
        2 => ControlState::Contested,
        1 => {
            let (side, held) = present.iter().next().expect("one side");
            if held.len() == sectors.len() {
                ControlState::Controlled(*side)
            } else {
                ControlState::Uncontrolled
            }
        }
        _ => ControlState::Uncontrolled,
    }
}

/// Every pair's state and the town's.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct TownControl {
    /// Each control pair's name and state, in map order.
    pub pairs: Vec<(String, ControlState)>,
    pub town: ControlState,
}

pub fn town_control(map: &Map, units: &BTreeMap<UnitId, Unit>) -> TownControl {
    let pairs: Vec<(String, ControlState)> = map
        .control_pairs
        .iter()
        .map(|p| (p.name.clone(), pair_state(&p.sectors, units)))
        .collect();
    let states: Vec<ControlState> = pairs.iter().map(|(_, s)| *s).collect();
    let town = if states.contains(&ControlState::Contested) {
        ControlState::Contested
    } else {
        match states.first() {
            Some(ControlState::Controlled(side))
                if states.iter().all(|s| *s == ControlState::Controlled(*side)) =>
            {
                ControlState::Controlled(*side)
            }
            _ => ControlState::Uncontrolled,
        }
    };
    TownControl { pairs, town }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::base_map;
    use crate::units::Strength;

    fn place(list: &[(&str, Side, &str)]) -> BTreeMap<UnitId, Unit> {
        list.iter()
            .map(|(id, side, sector)| (id.to_string(), Unit::new(id, id, *side, sector)))
            .collect()
    }

    fn pair() -> Vec<SectorId> {
        vec!["C3".into(), "D3".into()]
    }

    #[test]
    fn a_pair_needs_both_sectors() {
        let units = place(&[("N1", Side::Nato, "C3")]);
        assert_eq!(pair_state(&pair(), &units), ControlState::Uncontrolled);
        let units = place(&[("N1", Side::Nato, "C3"), ("N2", Side::Nato, "D3")]);
        assert_eq!(
            pair_state(&pair(), &units),
            ControlState::Controlled(Side::Nato)
        );
    }

    #[test]
    fn opposing_eligible_units_contest_a_pair() {
        let mut units = place(&[("N1", Side::Nato, "C3"), ("R1", Side::Russia, "D3")]);
        assert_eq!(pair_state(&pair(), &units), ControlState::Contested);
        // A broken unit is not a credible presence.
        units.get_mut("R1").unwrap().strength = Strength::Broken;
        assert_eq!(pair_state(&pair(), &units), ControlState::Uncontrolled);
    }

    #[test]
    fn the_town_needs_both_central_pairs() {
        let map = base_map();
        let mut list = vec![
            ("N1", Side::Nato, "C3"),
            ("N2", Side::Nato, "D3"),
            ("N3", Side::Nato, "C4"),
        ];
        assert_eq!(
            town_control(&map, &place(&list)).town,
            ControlState::Uncontrolled
        );
        list.push(("N4", Side::Nato, "D4"));
        assert_eq!(
            town_control(&map, &place(&list)).town,
            ControlState::Controlled(Side::Nato)
        );
        list.push(("R1", Side::Russia, "D4"));
        assert_eq!(
            town_control(&map, &place(&list)).town,
            ControlState::Contested
        );
    }
}
