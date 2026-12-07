// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sides, units and the states the contact procedure tracks.
//!
//! In the first test each side's company commander gives orders to 1 to 4
//! echelons, and each echelon is one unit with one force marker. The states
//! come from "What this procedure tracks" in
//! `docs/reference/prototype/contact-and-combat.md`.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::contact::ContactId;
use crate::map::SectorId;
use crate::orders::{ActiveOrder, Response};

/// A unit's label, such as `N1`.
pub type UnitId = String;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    Nato,
    Russia,
}

impl Side {
    pub const BOTH: [Side; 2] = [Side::Nato, Side::Russia];

    pub fn other(self) -> Side {
        match self {
            Side::Nato => Side::Russia,
            Side::Russia => Side::Nato,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Side::Nato => "NATO",
            Side::Russia => "Russia",
        }
    }
}

impl fmt::Display for Side {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

/// Fresh, pressured, depleted or broken. Ordered from strongest to weakest.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Strength {
    Fresh,
    Pressured,
    Depleted,
    Broken,
}

impl Strength {
    /// One step weaker. Broken stays broken.
    pub fn weaker(self) -> Strength {
        match self {
            Strength::Fresh => Strength::Pressured,
            Strength::Pressured => Strength::Depleted,
            Strength::Depleted | Strength::Broken => Strength::Broken,
        }
    }

    /// One step stronger. Fresh stays fresh.
    pub fn stronger(self) -> Strength {
        match self {
            Strength::Fresh | Strength::Pressured => Strength::Fresh,
            Strength::Depleted => Strength::Pressured,
            Strength::Broken => Strength::Depleted,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Strength::Fresh => "fresh",
            Strength::Pressured => "pressured",
            Strength::Depleted => "depleted",
            Strength::Broken => "broken",
        }
    }
}

/// Steady, shaken, or recovering after a reorganization period.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Readiness {
    Steady,
    Recovering,
    Shaken,
}

impl Readiness {
    /// One step nearer steady: shaken to recovering, recovering to
    /// steady. Steady stays steady.
    pub fn recovered(self) -> Readiness {
        match self {
            Readiness::Shaken => Readiness::Recovering,
            Readiness::Recovering | Readiness::Steady => Readiness::Steady,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Readiness::Steady => "steady",
            Readiness::Recovering => "recovering",
            Readiness::Shaken => "shaken",
        }
    }
}

/// Time spent making a position usable. Lost when the unit moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Preparation {
    Unprepared,
    Ready,
    Fortified,
}

impl Preparation {
    /// One step better. Fortified stays fortified.
    pub fn improved(self) -> Preparation {
        match self {
            Preparation::Unprepared => Preparation::Ready,
            Preparation::Ready | Preparation::Fortified => Preparation::Fortified,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Preparation::Unprepared => "unprepared",
            Preparation::Ready => "ready",
            Preparation::Fortified => "fortified",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Posture {
    Holding,
    Moving,
    Probing,
    Attacking,
    Withdrawing,
    Reorganizing,
    /// Watching closely from where it stands, on a terrain map.
    Observing,
}

impl Posture {
    pub fn label(self) -> &'static str {
        match self {
            Posture::Holding => "holding",
            Posture::Moving => "moving",
            Posture::Probing => "probing",
            Posture::Attacking => "attacking",
            Posture::Withdrawing => "withdrawing",
            Posture::Reorganizing => "reorganizing",
            Posture::Observing => "observing",
        }
    }

    /// Whether the unit is on the move, which makes it easier to see.
    pub fn is_moving(self) -> bool {
        matches!(self, Posture::Moving | Posture::Withdrawing)
    }
}

/// One subordinate unit: in the first test, one echelon of a company.
#[derive(Clone, Debug, Serialize)]
pub struct Unit {
    pub id: UnitId,
    pub name: String,
    pub side: Side,
    /// The sector the unit occupies. A moving unit stays in its current
    /// sector until it enters the next one: there are no halfway positions.
    pub sector: SectorId,
    pub strength: Strength,
    pub readiness: Readiness,
    pub preparation: Preparation,
    pub posture: Posture,
    /// True once a Withdraw order has taken the unit off the map through an
    /// approach (a formal withdrawal). Not used by the first slice yet.
    pub withdrawn: bool,
    /// The unit's one active operational order.
    #[serde(skip)]
    pub order: Option<ActiveOrder>,
    /// The contact the unit is part of, if any.
    #[serde(skip)]
    pub contact: Option<ContactId>,
    /// The response the unit gave in its last exchange.
    #[serde(skip)]
    pub last_response: Option<Response>,
}

impl Unit {
    pub fn new(id: &str, name: &str, side: Side, sector: &str) -> Unit {
        Unit {
            id: id.to_string(),
            name: name.to_string(),
            side,
            sector: sector.to_string(),
            strength: Strength::Fresh,
            readiness: Readiness::Steady,
            preparation: Preparation::Unprepared,
            posture: Posture::Holding,
            withdrawn: false,
            order: None,
            contact: None,
            last_response: None,
        }
    }

    /// Still on the map.
    pub fn is_present(&self) -> bool {
        !self.withdrawn
    }

    /// A credible infantry presence for control and contest: on the map and
    /// not broken. Depleted and shaken units still count.
    pub fn is_eligible(&self) -> bool {
        !self.withdrawn && self.strength != Strength::Broken
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strength_steps_down_and_stops_at_broken() {
        assert_eq!(Strength::Fresh.weaker(), Strength::Pressured);
        assert_eq!(Strength::Depleted.weaker(), Strength::Broken);
        assert_eq!(Strength::Broken.weaker(), Strength::Broken);
    }

    #[test]
    fn eligibility_follows_the_control_rule() {
        let mut u = Unit::new("N1", "1st Echelon", Side::Nato, "C3");
        u.strength = Strength::Depleted;
        u.readiness = Readiness::Shaken;
        assert!(
            u.is_eligible(),
            "depleted or shaken units still count as present"
        );
        u.strength = Strength::Broken;
        assert!(!u.is_eligible());
    }
}
