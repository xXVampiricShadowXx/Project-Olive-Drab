// SPDX-License-Identifier: AGPL-3.0-or-later
//! Objectives on a terrain map: who holds each one as the day goes on,
//! a side that can no longer field a force, the day's result, and fire on
//! protected sites.
//!
//! On the map, the rules' control pairs and town control
//! (`docs/reference/prototype/control-and-victory.md`) are replaced by the
//! tiered objectives in the map's `sites.toml`. Every rule here is a
//! placeholder, C1 to C5 in `crates/README.md`, with its numbers (S10) in
//! `data/rules/stats.toml`:
//!
//! - **C1, holding an objective.** NATO holds every objective at the
//!   start: the rule owner's decision. A unit that can hold ground
//!   (infantry, and the carriers that bring their own) stands on an
//!   objective when it is within `hold_m` of it, not moving and not
//!   broken. A side takes an objective when one of its units stands on
//!   it, not in a contact, and no enemy unit does: a unit still fighting
//!   has not won the ground yet. While units of both sides stand on it,
//!   it is contested, and the side that held it still holds it. With
//!   nobody there, the last side to hold it keeps it. Every change is
//!   public, as control changes are in the rules.
//! - **C2, the day's result.** At the end, checked as the rules check the
//!   town, with the primary objectives in the place of the town's control
//!   pairs: a side that holds every primary objective, none of them
//!   contested, wins. If any primary objective is contested, the day is a
//!   draw, and the side holding more primary objectives, then more
//!   secondary, then more tertiary ones, has the stronger position: a
//!   narrative result, not a win. Otherwise neither side wins.
//! - **C3, a side that can no longer field a force.** A unit leaves the map
//!   only by an order to leave by one of its side's ways, once it gets
//!   there: a formal withdrawal (see [`super::world`]). When every unit of
//!   a side that can hold ground is broken or has left the map, while the
//!   other side holds every primary objective, none contested, the other
//!   side wins at once and the day ends there. Units still to come onto
//!   the map count as able.
//! - **C4, secondary conditions.** Preservation: the side that wins kept a
//!   larger share of its strength points than the other side did. A unit
//!   that left the map counts at its strength when it left. Evacuation: a
//!   side that does not win has at least one unit that is not broken, and
//!   every such unit has left the map.
//! - **C5, fire on protected sites.** An exchange in which a unit stands
//!   within `protected_m` of a protected site counts as fire on that site.
//!   The master record notes it for a later laws-of-war layer. Protected
//!   sites are never objectives.

use olive_drab_terrain::query::distance_m;
use olive_drab_terrain::{Point, Terrain, Tier};
use serde::{Deserialize, Serialize};

use super::log::{ContactId, Event};
use super::route::distance;
use super::world::World;
use crate::clock::Time;
use crate::events::Visibility;
use crate::units::{Side, Strength, UnitId};

/// The side that holds every objective at the start: the rule owner's
/// decision.
pub const HOLDS_AT_START: Side = Side::Nato;

/// The tiers an objective can have, most important first.
pub const TIERS: [Tier; 3] = [Tier::Primary, Tier::Secondary, Tier::Tertiary];

/// An objective on the map, from the map's `sites.toml`.
#[derive(Clone, Debug, PartialEq)]
pub struct Objective {
    pub name: String,
    /// What kind of site it is, such as `county police headquarters`.
    pub kind: String,
    pub tier: Tier,
    pub at: Point,
}

/// A protected site, such as a church or a school: marked on every map,
/// never an objective.
#[derive(Clone, Debug, PartialEq)]
pub struct Protected {
    pub name: String,
    pub kind: String,
    pub at: Point,
}

/// Who holds an objective.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Hold {
    /// The last side to hold it alone.
    pub holder: Side,
    /// Units of both sides that can hold ground stand there.
    pub contested: bool,
}

/// A unit standing on an objective: within `hold_m` of it, and not moving.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Standing {
    pub unit: UnitId,
    /// Why it can't take the objective as it is, if it can't.
    pub cannot_take: Option<CannotTake>,
}

/// Why a unit that stands on an objective can't take it (C1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CannotTake {
    /// Its type holds no ground, as tanks, trucks and boats don't.
    HoldsNoGround,
    /// It is broken.
    Broken,
    /// It is in a contact: it contests the objective, but has not won the
    /// ground yet.
    Fighting,
}

impl CannotTake {
    /// Whether the unit still counts as standing there, for whether the
    /// objective is contested.
    fn contests(self) -> bool {
        self == CannotTake::Fighting
    }
}

/// A change in who holds an objective, or whether it is contested. For
/// the replay.
#[derive(Clone, Debug, PartialEq)]
pub struct ControlChange {
    pub at: Time,
    /// The objective's place in [`Control::objectives`].
    pub objective: usize,
    pub hold: Hold,
}

/// How many objectives of each tier, primary first.
pub type ByTier = [u32; 3];

/// Who holds how many objectives, by tier.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Tally {
    pub nato: ByTier,
    pub russia: ByTier,
    /// Of those, how many are contested.
    pub contested: ByTier,
    pub total: ByTier,
}

impl Tally {
    pub fn of(&self, side: Side) -> ByTier {
        match side {
            Side::Nato => self.nato,
            Side::Russia => self.russia,
        }
    }
}

/// The day's result on the primary objectives (C2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "result", content = "side", rename_all = "snake_case")]
pub enum Outcome {
    /// The side holds every primary objective, none contested.
    Win(Side),
    /// A primary objective is contested. The side with the stronger
    /// position, if either, gets a narrative result, not a win.
    Draw(Option<Side>),
    /// Neither side holds every primary objective, and none is contested.
    NoWin,
}

/// What a side kept of its strength (C4): its units' strength points
/// now, out of a fresh unit's for every unit of it in the scenario.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Kept {
    pub points: u32,
    pub of: u32,
}

impl Kept {
    /// The share in whole per cent, for showing. Shares are compared
    /// unrounded, with [`Kept::more_than`].
    pub fn pct(self) -> u32 {
        if self.of == 0 {
            return 0;
        }
        (f64::from(self.points) * 100.0 / f64::from(self.of)).round() as u32
    }

    /// Whether this is a larger share than `other`, compared exactly, by
    /// cross-multiplying. A side with no units kept none.
    pub fn more_than(self, other: Kept) -> bool {
        let share = |k: Kept| {
            if k.of == 0 {
                (0, 1)
            } else {
                (u64::from(k.points), u64::from(k.of))
            }
        };
        let ((a, of_a), (b, of_b)) = (share(self), share(other));
        a * of_b > b * of_a
    }
}

/// Preservation for the side that wins (C4): what both sides kept of
/// their strength.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Preservation {
    pub side: Side,
    pub kept: Kept,
    pub other_kept: Kept,
    pub achieved: bool,
}

/// The result of the day, with the secondary conditions.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct DayResult {
    pub outcome: Outcome,
    /// The side that could no longer field a force, when the result came
    /// at once because of it (C3).
    pub unable: Option<Side>,
    pub tally: Tally,
    /// For a draw with a stronger side: the tier that decided it.
    pub decided_by: Option<Tier>,
    pub preservation: Option<Preservation>,
    /// Each side that got every unit that is not broken off the map, and
    /// those units.
    pub evacuation: Vec<(Side, Vec<UnitId>)>,
}

/// Objectives and protected sites, and who holds what.
#[derive(Clone, Debug, Default)]
pub struct Control {
    pub objectives: Vec<Objective>,
    pub protected: Vec<Protected>,
    /// Who holds each objective now, in the order of `objectives`.
    pub holds: Vec<Hold>,
    /// Every change, in order.
    pub changes: Vec<ControlChange>,
    /// The result, once the day is over.
    pub result: Option<DayResult>,
}

impl Control {
    /// The map's objectives and protected sites. NATO holds every
    /// objective.
    pub fn new(terrain: &Terrain) -> Control {
        let frame = terrain.frame();
        let mut control = Control::default();
        for site in &terrain.sites {
            // The map checked that every site lies on it.
            let Ok(at) = frame.point_of(&site.grid_ref) else {
                continue;
            };
            if site.tier == Tier::Protected {
                control.protected.push(Protected {
                    name: site.name.clone(),
                    kind: site.kind.clone(),
                    at,
                });
            } else {
                control.objectives.push(Objective {
                    name: site.name.clone(),
                    kind: site.kind.clone(),
                    tier: site.tier,
                    at,
                });
                control.holds.push(Hold {
                    holder: HOLDS_AT_START,
                    contested: false,
                });
            }
        }
        control
    }

    /// Who holds how many objectives now.
    pub fn tally(&self) -> Tally {
        let mut tally = Tally::default();
        for (o, hold) in self.objectives.iter().zip(&self.holds) {
            let Some(t) = TIERS.iter().position(|t| *t == o.tier) else {
                continue;
            };
            tally.total[t] += 1;
            match hold.holder {
                Side::Nato => tally.nato[t] += 1,
                Side::Russia => tally.russia[t] += 1,
            }
            if hold.contested {
                tally.contested[t] += 1;
            }
        }
        tally
    }

    /// Whether a side holds every primary objective, none contested. A
    /// map with no primary objectives gives nobody the town.
    pub fn holds_every_primary(&self, side: Side) -> bool {
        let mut primaries = self
            .objectives
            .iter()
            .zip(&self.holds)
            .filter(|(o, _)| o.tier == Tier::Primary)
            .peekable();
        primaries.peek().is_some() && primaries.all(|(_, h)| h.holder == side && !h.contested)
    }

    /// The side with the stronger position: more primary objectives held,
    /// then more secondary, then more tertiary. `None` when level, and
    /// the tier that decided it.
    pub fn stronger(&self) -> Option<(Side, Tier)> {
        let tally = self.tally();
        TIERS
            .iter()
            .enumerate()
            .find_map(|(t, tier)| match tally.nato[t].cmp(&tally.russia[t]) {
                std::cmp::Ordering::Greater => Some((Side::Nato, *tier)),
                std::cmp::Ordering::Less => Some((Side::Russia, *tier)),
                std::cmp::Ordering::Equal => None,
            })
    }
}

impl World {
    /// Whether objectives are in play: units see and fight each other,
    /// and the map has objectives.
    pub fn objectives_in_play(&self) -> bool {
        self.scenario.contact.is_some() && !self.control.objectives.is_empty()
    }

    /// The objectives, who holds them, and the result once there is one.
    pub fn control(&self) -> &Control {
        &self.control
    }

    /// At the start: who holds the objectives.
    pub(super) fn brief_objectives(&mut self) {
        if !self.objectives_in_play() {
            return;
        }
        let tally = self.control.tally();
        let event = Event::ObjectivesHeld {
            side: HOLDS_AT_START,
            total: tally.total,
        };
        self.log(Visibility::Public, event);
    }

    /// C1: who holds each objective now. Then C3: a side that can no
    /// longer field a force loses at once to a side that holds every
    /// primary objective.
    pub(super) fn check_control(&mut self) {
        if !self.objectives_in_play() {
            return;
        }
        self.update_holds();
        for side in Side::BOTH {
            if !self.can_field(side) && self.control.holds_every_primary(side.other()) {
                self.finish_early(side);
                return;
            }
        }
    }

    /// C1: a side's units standing on an objective, in the scenario's
    /// order, and why each can't take it, if it can't. `objective` is its
    /// place in [`Control::objectives`].
    pub fn standing_on(&self, objective: usize, side: Side) -> Vec<Standing> {
        let hold_m = self.scenario.stats.control.hold_m;
        let at = self.control.objectives[objective].at;
        self.units
            .iter()
            .enumerate()
            .filter(|(_, unit)| {
                unit.side == side
                    && unit.on_map()
                    && !unit.is_moving()
                    && distance_m(unit.at, at) <= hold_m
            })
            .map(|(u, unit)| Standing {
                unit: unit.id.clone(),
                cannot_take: if !self.unit_type(u).holds_ground {
                    Some(CannotTake::HoldsNoGround)
                } else if unit.strength == Strength::Broken {
                    Some(CannotTake::Broken)
                } else if unit.contact.is_some() {
                    Some(CannotTake::Fighting)
                } else {
                    None
                },
            })
            .collect()
    }

    /// C1: who holds each objective now, from the units standing on them.
    pub(super) fn update_holds(&mut self) {
        if !self.objectives_in_play() {
            return;
        }
        let now = self.now;
        for i in 0..self.control.objectives.len() {
            // Whether units of a side stand on the objective, and whether
            // one of them could take it.
            let on = |side: Side| {
                let standing: Vec<Option<CannotTake>> = self
                    .standing_on(i, side)
                    .into_iter()
                    .map(|s| s.cannot_take)
                    .filter(|why| why.is_none_or(CannotTake::contests))
                    .collect();
                (!standing.is_empty(), standing.contains(&None))
            };
            let old = self.control.holds[i];
            let (nato, russia) = (on(Side::Nato), on(Side::Russia));
            let hold = match (nato.0, russia.0) {
                (true, true) => Hold {
                    holder: old.holder,
                    contested: true,
                },
                (true, false) | (false, true) => {
                    let (side, free) = if nato.0 {
                        (Side::Nato, nato.1)
                    } else {
                        (Side::Russia, russia.1)
                    };
                    Hold {
                        holder: if free { side } else { old.holder },
                        contested: false,
                    }
                }
                (false, false) => Hold {
                    holder: old.holder,
                    contested: false,
                },
            };
            if hold == old {
                continue;
            }
            self.control.holds[i] = hold;
            self.control.changes.push(ControlChange {
                at: now,
                objective: i,
                hold,
            });
            let o = &self.control.objectives[i];
            let event = Event::ObjectiveChanged {
                objective: o.name.clone(),
                kind: o.kind.clone(),
                tier: o.tier,
                at: self.grid(o.at),
                holder: hold.holder,
                contested: hold.contested,
                taken_from: (hold.holder != old.holder).then_some(old.holder),
            };
            self.log(Visibility::Public, event);
        }
    }

    /// Whether a side can still field a force (C3): at least one of its
    /// units that can hold ground is not broken and has not left the map,
    /// or has yet to come onto it. A side that never had such a unit is
    /// not counted out.
    fn can_field(&self, side: Side) -> bool {
        let mut ground = (0..self.units.len())
            .filter(|&u| self.units[u].side == side && self.unit_type(u).holds_ground)
            .peekable();
        if ground.peek().is_none() {
            return true;
        }
        ground.any(|u| {
            let unit = &self.units[u];
            unit.arrives.is_some() || (unit.left.is_none() && unit.strength != Strength::Broken)
        })
    }

    /// The result of the day (C2), with the secondary conditions (C4).
    /// `unable` is the side that could no longer field a force, when the
    /// result comes at once.
    pub(super) fn day_result(&self, unable: Option<Side>) -> DayResult {
        let control = &self.control;
        let outcome = if let Some(side) = Side::BOTH
            .into_iter()
            .find(|s| control.holds_every_primary(*s))
        {
            Outcome::Win(side)
        } else if control
            .objectives
            .iter()
            .zip(&control.holds)
            .any(|(o, h)| o.tier == Tier::Primary && h.contested)
        {
            Outcome::Draw(control.stronger().map(|(side, _)| side))
        } else {
            Outcome::NoWin
        };

        let preservation = match outcome {
            Outcome::Win(side) => {
                let (kept, other) = (self.kept(side), self.kept(side.other()));
                Some(Preservation {
                    side,
                    kept,
                    other_kept: other,
                    achieved: kept.more_than(other),
                })
            }
            _ => None,
        };
        let evacuation = Side::BOTH
            .into_iter()
            .filter(|s| outcome != Outcome::Win(*s))
            .filter_map(|side| {
                let standing: Vec<&super::world::Unit> = self
                    .units
                    .iter()
                    .filter(|u| u.side == side && u.strength != Strength::Broken)
                    .collect();
                (!standing.is_empty() && standing.iter().all(|u| u.left.is_some()))
                    .then(|| (side, standing.iter().map(|u| u.id.clone()).collect()))
            })
            .collect();
        let decided_by = match outcome {
            Outcome::Draw(Some(_)) => control.stronger().map(|(_, tier)| tier),
            _ => None,
        };
        DayResult {
            outcome,
            unable,
            tally: control.tally(),
            decided_by,
            preservation,
            evacuation,
        }
    }

    /// What a side kept of its strength points: each unit's points now,
    /// out of a fresh unit's, for every unit in the scenario.
    pub(super) fn kept(&self, side: Side) -> Kept {
        let Some(rules) = self.scenario.contact.as_ref() else {
            return Kept { points: 0, of: 0 };
        };
        let judgment = &rules.judgment;
        let units: Vec<&super::world::Unit> =
            self.units.iter().filter(|u| u.side == side).collect();
        Kept {
            points: units
                .iter()
                .map(|u| judgment.strength_points(u.strength))
                .sum(),
            of: units.len() as u32 * judgment.strength_points(Strength::Fresh),
        }
    }

    /// Logs the day's result and the secondary conditions, and keeps the
    /// result.
    pub(super) fn declare_result(&mut self, unable: Option<Side>) {
        if !self.objectives_in_play() {
            return;
        }
        let result = self.day_result(unable);
        self.log(
            Visibility::Public,
            Event::DayResult {
                outcome: result.outcome,
                unable: result.unable,
                tally: result.tally,
                decided_by: result.decided_by,
            },
        );
        self.log(
            Visibility::Public,
            Event::SecondaryConditions {
                preservation: result.preservation,
                evacuation: result
                    .evacuation
                    .iter()
                    .map(|(side, units)| (*side, units.len()))
                    .collect(),
            },
        );
        self.control.result = Some(result);
    }

    /// C5: an exchange fought within reach of a protected site counts as
    /// fire on it, for the master record.
    pub(super) fn note_fire_on_protected_sites(
        &mut self,
        contact: ContactId,
        number: u32,
        members: &[usize],
        places: &[Point],
    ) {
        let reach = self.scenario.stats.control.protected_m;
        let mut near = Vec::new();
        for &u in members {
            for site in &self.control.protected {
                let d = distance_m(places[u], site.at);
                if d <= reach {
                    near.push(format!(
                        "{} {} from {} ({})",
                        self.units[u].id,
                        distance(d),
                        site.name,
                        site.kind
                    ));
                }
            }
        }
        if !near.is_empty() {
            self.log(
                Visibility::Master,
                Event::ProtectedSiteFire {
                    contact,
                    number,
                    near,
                },
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock;
    use crate::field::log::outcome_text;
    use crate::field::scenario::{ActionKind, OrderText};
    use crate::field::testmap::{grid, m, scenario_on, stats, unit, with_sites};
    use crate::field::world::Departure;

    /// Two objectives of each tier on the valley, and a chapel.
    fn sites() -> Terrain {
        with_sites(&[
            (
                "Polna bridge",
                "road bridge over the Marycha",
                Tier::Primary,
                m(207.5, 50.0),
            ),
            (
                "Footbridge",
                "footbridge over the Marycha",
                Tier::Primary,
                m(207.5, 150.0),
            ),
            ("Farm", "farm", Tier::Secondary, m(300.0, 450.0)),
            ("Mill", "mill", Tier::Secondary, m(60.0, 450.0)),
            ("Crossroads", "crossroads", Tier::Tertiary, m(100.0, 50.0)),
            ("Hilltop", "hilltop", Tier::Tertiary, m(140.0, 500.0)),
            ("Chapel", "chapel", Tier::Protected, m(250.0, 300.0)),
        ])
    }

    /// The valley with the sites, where units see and fight, at its
    /// start. The tests move units by hand and check control at once.
    fn world(rest: &str) -> World {
        World::from_scenario(scenario_on(sites(), rest, true, stats()).expect("the scenario loads"))
    }

    fn index(world: &World, id: &str) -> usize {
        world
            .units
            .iter()
            .position(|u| u.id == id)
            .expect("the unit")
    }

    fn last_text(world: &World) -> String {
        world.events().last().expect("an event").text.clone()
    }

    fn sentence(result: &DayResult) -> String {
        outcome_text(
            result.outcome,
            result.unable,
            &result.tally,
            result.decided_by,
        )
    }

    #[test]
    fn a_side_takes_an_objective_when_its_units_stand_on_it_out_of_a_fight() {
        // R3, far from every objective, keeps Russia in the field.
        let mut world = world(&format!(
            "{}{}{}{}",
            unit("N1", "nato", "infantry", m(30.0, 580.0)),
            unit("R1", "russia", "infantry", m(240.0, 40.0)),
            unit("R2", "russia", "tank", m(300.0, 450.0)),
            unit("R3", "russia", "infantry", m(380.0, 580.0)),
        ));
        // NATO holds every objective at the start. The chapel is never
        // one.
        let control = world.control();
        assert_eq!(control.objectives.len(), 6);
        assert_eq!(control.protected.len(), 1);
        let tally = control.tally();
        assert_eq!(tally.total, [2, 2, 2]);
        assert_eq!(tally.nato, [2, 2, 2]);
        assert_eq!(tally.russia, [0, 0, 0]);
        assert!(world.events().iter().any(|e| e.text
            == "NATO holds all 6 objectives at the start: 2 primary, 2 secondary and 2 tertiary."),);

        // R1 stands 34 m from the bridge, but it is fighting: it has not
        // won the ground yet. R2's tanks on the farm hold no ground.
        let (n1, r1) = (index(&world, "N1"), index(&world, "R1"));
        world.units[r1].contact = Some(1);
        world.check_control();
        assert!(world.control().changes.is_empty());

        // Out of the fight, it takes the bridge.
        world.units[r1].contact = None;
        world.check_control();
        let bridge =
            "Polna bridge (road bridge over the Marycha, a primary objective at FE 4820 9305)";
        assert_eq!(
            last_text(&world),
            format!("Russia takes {bridge} from NATO.")
        );

        // N1 comes too: the bridge is contested, and Russia still holds
        // it. When N1 goes, Russia holds it alone again.
        world.units[n1].at = m(220.0, 60.0);
        world.check_control();
        assert_eq!(
            last_text(&world),
            "Polna bridge (road bridge over the Marycha, a primary objective at FE 4820 9305) is contested: units of both sides stand there. Russia still holds it."
        );
        world.units[n1].at = m(30.0, 580.0);
        world.check_control();
        assert_eq!(
            last_text(&world),
            "Polna bridge (road bridge over the Marycha, a primary objective at FE 4820 9305) is no longer contested: Russia holds it."
        );

        // Broken, R1 no longer holds it, so N1 takes it back.
        world.units[n1].at = m(220.0, 60.0);
        world.check_control();
        world.units[r1].strength = Strength::Broken;
        world.check_control();
        assert_eq!(
            last_text(&world),
            format!("NATO takes {bridge} from Russia.")
        );

        // With nobody standing there, NATO keeps it.
        world.units[n1].at = m(30.0, 580.0);
        world.check_control();
        let control = world.control();
        assert_eq!(control.changes.len(), 5);
        assert_eq!(
            control.holds[0],
            Hold {
                holder: Side::Nato,
                contested: false
            }
        );
        assert!(
            control.changes.iter().all(|c| c.objective == 0),
            "{:?}",
            control.changes
        );
        assert!(!world.has_ended());
    }

    #[test]
    fn a_side_can_ask_which_of_its_units_stand_on_an_objective() {
        let mut world = world(&format!(
            "{}{}{}{}{}",
            unit("R1", "russia", "infantry", m(240.0, 40.0)),
            unit("R2", "russia", "tank", m(300.0, 450.0)),
            unit("R3", "russia", "infantry", m(320.0, 440.0)),
            unit("R4", "russia", "infantry", m(390.0, 590.0)),
            unit("N1", "nato", "infantry", m(20.0, 590.0)),
        ));
        let on = |world: &World, objective: usize, side: Side| -> Vec<(String, _)> {
            world
                .standing_on(objective, side)
                .into_iter()
                .map(|s| (s.unit, s.cannot_take))
                .collect()
        };
        let (bridge, farm) = (0, 2);
        assert_eq!(on(&world, bridge, Side::Russia), [("R1".into(), None)]);
        assert_eq!(
            on(&world, farm, Side::Russia),
            [
                ("R2".into(), Some(CannotTake::HoldsNoGround)),
                ("R3".into(), None)
            ]
        );
        // Each side is told of its own units alone.
        assert!(on(&world, bridge, Side::Nato).is_empty());

        // In a fight a unit has not won the ground yet, and broken it
        // can't hold it.
        let (r1, r3) = (index(&world, "R1"), index(&world, "R3"));
        world.units[r1].contact = Some(1);
        world.units[r3].strength = Strength::Broken;
        assert_eq!(
            on(&world, bridge, Side::Russia),
            [("R1".into(), Some(CannotTake::Fighting))]
        );
        assert_eq!(
            on(&world, farm, Side::Russia)[1],
            ("R3".into(), Some(CannotTake::Broken))
        );

        // Passing over it is not standing on it.
        world.units[r1].contact = None;
        world
            .give(Side::Russia, {
                let mut order = OrderText::new("R1", ActionKind::Move);
                order.to = Some(grid(m(60.0, 50.0)));
                order
            })
            .expect("taken");
        assert!(on(&world, bridge, Side::Russia).is_empty());
    }

    #[test]
    fn the_day_goes_to_the_side_holding_every_primary_objective() {
        let mut world = world(&format!(
            "{}{}",
            unit("N1", "nato", "infantry", m(30.0, 580.0)),
            unit("R1", "russia", "infantry", m(380.0, 400.0)),
        ));
        let result = world.day_result(None);
        assert_eq!(result.outcome, Outcome::Win(Side::Nato));
        assert_eq!(
            sentence(&result),
            "Result: NATO holds every primary objective, none of them contested, and wins."
        );
        // Preservation: the side that wins kept a larger share of its
        // strength than the other side did.
        assert_eq!(
            result
                .preservation
                .map(|p| (p.kept.pct(), p.other_kept.pct(), p.achieved)),
            Some((100, 100, false))
        );
        let r1 = index(&world, "R1");
        world.units[r1].strength = Strength::Depleted;
        let result = world.day_result(None);
        let preservation = result.preservation.expect("NATO won");
        assert!(preservation.achieved);
        assert!(preservation.other_kept.pct() < 100);

        // Russia holds one bridge: neither side wins.
        world.control.holds[0].holder = Side::Russia;
        let result = world.day_result(None);
        assert_eq!(result.outcome, Outcome::NoWin);
        assert_eq!(result.preservation, None);
        assert_eq!(
            sentence(&result),
            "Result: neither side wins. NATO holds 1 of the 2 primary objectives and Russia 1, and none is contested."
        );

        // The other bridge is contested: a draw. Level on the primary
        // objectives, NATO holds more secondary ones.
        world.control.holds[1].contested = true;
        let result = world.day_result(None);
        assert_eq!(result.outcome, Outcome::Draw(Some(Side::Nato)));
        assert_eq!(result.decided_by, Some(Tier::Secondary));
        assert_eq!(
            sentence(&result),
            "Result: a draw. 1 of the 2 primary objectives is contested. NATO has the stronger position, holding as many primary objectives and more secondary ones: a narrative result, not a win."
        );

        // Level on every tier: neither side has the stronger position.
        world.control.holds[2].holder = Side::Russia;
        world.control.holds[4].holder = Side::Russia;
        let result = world.day_result(None);
        assert_eq!(result.outcome, Outcome::Draw(None));
        assert_eq!(result.decided_by, None);
        assert_eq!(
            sentence(&result),
            "Result: a draw. 1 of the 2 primary objectives is contested. Neither side has the stronger position: both hold as many objectives of every tier."
        );
    }

    #[test]
    fn a_unit_that_gets_there_as_the_day_ends_takes_the_objective() {
        // R1 walks to Polna bridge slowly enough to get there at 09:00,
        // the moment the day ends. It still takes the bridge, so NATO
        // does not hold every primary objective.
        let mut world = world(&format!(
            "{}\n[[orders]]\nat = \"08:29:59\"\nunit = \"R1\"\naction = \"move\"\nto = \"{}\"\nat_least_minutes = 30\n",
            unit("R1", "russia", "infantry", m(330.0, 50.0)),
            grid(m(225.0, 50.0)),
        ));
        world.run();
        let texts: Vec<&str> = world.events().iter().map(|e| e.text.as_str()).collect();
        let n = texts.len();
        assert!(texts[n - 5].starts_with("R1 arrived at FE "), "{texts:#?}");
        assert_eq!(
            texts[n - 4..n - 1],
            [
                "Russia takes Polna bridge (road bridge over the Marycha, a primary objective at FE 4820 9305) from NATO.",
                "The scenario ends.",
                "Result: neither side wins. NATO holds 1 of the 2 primary objectives and Russia 1, and none is contested. Objectives held: NATO 1 primary, 2 secondary and 2 tertiary; Russia 1 primary, 0 secondary and 0 tertiary.",
            ]
        );
        let arrived = &world.events()[n - 5];
        assert_eq!(clock::format(arrived.at), "D1 09:00");
        let result = world.control().result.as_ref().expect("a result");
        assert_eq!(result.outcome, Outcome::NoWin);
        assert_eq!(result.tally.russia, [1, 0, 0]);
    }

    #[test]
    fn preservation_compares_the_shares_kept_unrounded() {
        // NATO's seven platoons keep 19 of their 21 strength points and
        // Russia's ten 27 of 30: 90% each to the whole per cent, but NATO
        // kept the larger share.
        let mut rest = String::new();
        for i in 0..7 {
            let x = 10.0 + 10.0 * f64::from(i);
            rest += &unit(&format!("N{}", i + 1), "nato", "infantry", m(x, 580.0));
        }
        for i in 0..10 {
            let x = 250.0 + 10.0 * f64::from(i);
            rest += &unit(&format!("R{}", i + 1), "russia", "infantry", m(x, 580.0));
        }
        let mut world = world(&rest);
        let (n7, r10) = (index(&world, "N7"), index(&world, "R10"));
        world.units[n7].strength = Strength::Depleted;
        world.units[r10].strength = Strength::Broken;
        let result = world.day_result(None);
        assert_eq!(result.outcome, Outcome::Win(Side::Nato));
        let p = result.preservation.expect("NATO won");
        assert_eq!(p.kept, Kept { points: 19, of: 21 });
        assert_eq!(p.other_kept, Kept { points: 27, of: 30 });
        assert_eq!((p.kept.pct(), p.other_kept.pct()), (90, 90));
        assert!(p.achieved);
        world.declare_result(None);
        assert_eq!(
            last_text(&world),
            "Secondary conditions. Preservation achieved: NATO won keeping 19 of its 21 strength points (90%) to Russia's 27 of 30 (90%). No evacuation: no side that did not win got all its unbroken units off the map."
        );

        // The other way round, the share is smaller. Equal shares are not
        // larger, and a side with no units kept none.
        let kept = |points, of| Kept { points, of };
        assert!(!kept(27, 30).more_than(kept(19, 21)));
        assert!(!kept(9, 10).more_than(kept(27, 30)));
        assert!(kept(1, 3).more_than(kept(0, 0)));
        assert!(!kept(0, 0).more_than(kept(0, 3)));
    }

    #[test]
    fn a_side_that_can_no_longer_field_a_force_loses_at_once() {
        // R3 comes onto the map at 08:30, by Russia's way along the south
        // edge.
        let mut world = world(&format!(
            "\n[[sides.russia.ways]]\nname = \"the south edge\"\nfrom = \"{}\"\nto = \"{}\"\n{}{}{}{}arrives = \"08:30\"\n",
            grid(m(230.0, 0.5)),
            grid(m(399.0, 0.5)),
            unit("N1", "nato", "infantry", m(30.0, 580.0)),
            unit("R1", "russia", "infantry", m(380.0, 400.0)),
            unit("R2", "russia", "tank", m(300.0, 400.0)),
            unit("R3", "russia", "infantry", m(350.0, 0.5)),
        ));
        let (r1, r3) = (index(&world, "R1"), index(&world, "R3"));

        // With R1 broken, R3 is still to come, and tanks hold no ground.
        world.units[r1].strength = Strength::Broken;
        world.check_control();
        assert!(!world.has_ended());

        // R3 leaves the map too. While Russia holds a primary objective,
        // the day goes on.
        world.units[r3].arrives = None;
        world.units[r3].left = Some(Departure {
            at: world.now(),
            way: "the south edge".into(),
            order: "R3-1".into(),
        });
        world.control.holds[0].holder = Side::Russia;
        world.check_control();
        assert!(!world.has_ended());

        // Once NATO holds every primary objective, it wins at once.
        world.control.holds[0].holder = Side::Nato;
        world.check_control();
        assert!(world.has_ended());
        let texts: Vec<&str> = world.events().iter().map(|e| e.text.as_str()).collect();
        assert_eq!(
            texts[texts.len() - 3..],
            [
                "The scenario ends.",
                "Result: Russia can no longer field a force: every unit of it that can hold ground is broken or has left the map. NATO holds every primary objective, so NATO wins at once. Objectives held: NATO 2 primary, 2 secondary and 2 tertiary; Russia 0 primary, 0 secondary and 0 tertiary.",
                "Secondary conditions. Preservation achieved: NATO won keeping 3 of its 3 strength points (100%) to Russia's 6 of 9 (67%). No evacuation: no side that did not win got all its unbroken units off the map.",
            ]
        );
        let result = world.control().result.clone().expect("a result");
        assert_eq!(result.unable, Some(Side::Russia));

        // Evacuation: had R2 left the map too, every Russian unit that is
        // not broken would have got away.
        let r2 = index(&world, "R2");
        world.units[r2].left = Some(Departure {
            at: world.now(),
            way: "the south edge".into(),
            order: "R2-1".into(),
        });
        let result = world.day_result(Some(Side::Russia));
        assert_eq!(
            result.evacuation,
            vec![(Side::Russia, vec!["R2".to_string(), "R3".to_string()])]
        );
    }

    #[test]
    fn fire_near_a_protected_site_is_noted_for_the_master_record() {
        let mut world = world(&format!(
            "{}{}",
            unit("N1", "nato", "infantry", m(250.0, 330.0)),
            unit("R1", "russia", "infantry", m(250.0, 500.0)),
        ));
        let places: Vec<Point> = world.units.iter().map(|u| u.at).collect();
        world.note_fire_on_protected_sites(1, 2, &[0, 1], &places);
        let entry = world.events().last().expect("an event");
        assert_eq!(entry.to, Visibility::Master);
        assert_eq!(
            entry.text,
            "Contact 1, exchange 2 counts as fire on protected sites: N1 30 m from Chapel (chapel). Noted for a later laws-of-war layer."
        );
        // Neither side's log shows it.
        assert!(
            world
                .view(Some(Side::Nato))
                .iter()
                .all(|e| !e.text.contains("Chapel"))
        );

        // Nobody within 100 m: nothing to note.
        let count = world.events().len();
        world.units[0].at = m(250.0, 450.0);
        let places: Vec<Point> = world.units.iter().map(|u| u.at).collect();
        world.note_fire_on_protected_sites(1, 3, &[0, 1], &places);
        assert_eq!(world.events().len(), count);
    }
}
