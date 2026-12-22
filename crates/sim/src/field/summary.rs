// SPDX-License-Identifier: AGPL-3.0-or-later
//! How a world went for a side, once it has ended: what its commander
//! looks back on.
//!
//! The log tells all of this as it happens, entry by entry. This module
//! puts together what counts at the end: the result and why, who holds how
//! many objectives, which of them changed hands, what the side kept of its
//! strength, and what each of its units went through.
//!
//! Like the log, it says nothing a side doesn't know:
//!
//! - The result, the secondary conditions and who holds each objective are
//!   public.
//! - What the enemy kept of its strength is public only when one side won,
//!   since the log compares the two then (C4).
//! - What a unit went through is for the unit's own side.

use std::collections::BTreeSet;

use olive_drab_terrain::Tier;
use serde::{Deserialize, Serialize};

use super::control::{DayResult, HOLDS_AT_START, Kept, Outcome, Preservation, TIERS};
use super::log::Event;
use super::plain::{conditions, result, result_because, times};
use super::world::{Unit, World};
use crate::clock::{self, Time};
use crate::units::{Side, Strength, UnitId};

/// How a world that has ended went for a side.
#[derive(Clone, Debug, PartialEq)]
pub struct Summary {
    /// The result. `None` in a scenario where no objectives are in play.
    pub result: Option<SideDay>,
    /// What the side kept of its strength. `None` where units don't fight.
    pub kept: Option<Kept>,
    /// What the enemy kept of its strength, when one side won.
    pub enemy_kept: Option<Kept>,
    /// The side's units, in the scenario's order.
    pub units: Vec<UnitDay>,
}

/// The result of the day for a side.
#[derive(Clone, Debug, PartialEq)]
pub struct SideDay {
    pub finish: Finish,
    /// The result in a few words, such as `Your side won`.
    pub title: String,
    /// Why, in a sentence or two (C2, C3).
    pub why: String,
    /// The secondary conditions (C4), a sentence each.
    pub conditions: Vec<String>,
    /// Who holds how many objectives, primary first.
    pub tiers: Vec<TierHeld>,
    /// The objectives that changed hands: by tier, then in the order they
    /// first did.
    pub changed: Vec<Changed>,
}

/// How the day finished for a side.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Finish {
    Won,
    Lost,
    /// A primary objective is contested.
    Drawn,
    /// Neither side holds every primary objective, and none is contested.
    Undecided,
}

/// Who holds how many objectives of a tier.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TierHeld {
    pub tier: Tier,
    pub total: u32,
    /// The side's own.
    pub held: u32,
    pub enemy: u32,
    /// Of both, how many are contested.
    pub contested: u32,
}

/// An objective that changed hands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Changed {
    /// Its place in [`super::control::Control::objectives`].
    pub objective: usize,
    /// When it did, for the side, to the minute: `lost at 12:06, taken
    /// back at 17:07`.
    pub how: String,
}

/// What one of the side's units went through.
#[derive(Clone, Debug, PartialEq)]
pub struct UnitDay {
    pub unit: UnitId,
    /// The contacts it fought in, and the exchanges it was in.
    pub contacts: usize,
    pub exchanges: usize,
    /// Steps of strength it lost, and those it got back.
    pub lost: u32,
    pub regained: u32,
    /// How far it moved on the map, in whole metres.
    pub moved_m: u32,
}

impl World {
    /// How the world went for `side`, as its commander may know it. `None`
    /// until it has ended.
    pub fn summary(&self, side: Side) -> Option<Summary> {
        if !self.has_ended() {
            return None;
        }
        let day = self.control().result.as_ref();
        let kept = self.kept(side);
        let enemy_kept = |p: Preservation| {
            if p.side == side { p.other_kept } else { p.kept }
        };
        Some(Summary {
            result: day.map(|day| self.side_day(day, side)),
            kept: (kept.of > 0).then_some(kept),
            enemy_kept: day.and_then(|day| day.preservation).map(enemy_kept),
            units: self
                .units()
                .filter(|u| u.side == side)
                .map(|u| self.unit_day(u))
                .collect(),
        })
    }

    fn side_day(&self, day: &DayResult, side: Side) -> SideDay {
        let tally = &day.tally;
        let evacuated: Vec<(Side, usize)> = day
            .evacuation
            .iter()
            .map(|(side, units)| (*side, units.len()))
            .collect();
        SideDay {
            finish: match day.outcome {
                Outcome::Win(winner) if winner == side => Finish::Won,
                Outcome::Win(_) => Finish::Lost,
                Outcome::Draw(_) => Finish::Drawn,
                Outcome::NoWin => Finish::Undecided,
            },
            title: result(day.outcome, side).to_string(),
            why: result_because(day.outcome, day.unable, tally, day.decided_by, side),
            conditions: conditions(day.preservation.as_ref(), &evacuated, side),
            tiers: TIERS
                .iter()
                .enumerate()
                .map(|(t, tier)| TierHeld {
                    tier: *tier,
                    total: tally.total[t],
                    held: tally.of(side)[t],
                    enemy: tally.of(side.other())[t],
                    contested: tally.contested[t],
                })
                .collect(),
            changed: self.changed_hands(side),
        }
    }

    /// The objectives that changed hands, and when, as `side` says it.
    fn changed_hands(&self, side: Side) -> Vec<Changed> {
        // In a world that ended on the day it began, the time is enough.
        let (first, last) = (self.start().day(), self.now().day());
        let today = if first == last { last } else { 0 };
        let control = self.control();
        let mut changed: Vec<(Tier, Time, Changed)> = Vec::new();
        for (i, objective) in control.objectives.iter().enumerate() {
            let mut holder = HOLDS_AT_START;
            let mut held = holder == side;
            let mut lost = false;
            let mut first = None;
            let mut how = Vec::new();
            for change in control.changes.iter().filter(|c| c.objective == i) {
                if change.hold.holder == holder {
                    // Only contested, or no longer.
                    continue;
                }
                holder = change.hold.holder;
                first.get_or_insert(change.at);
                let what = if holder == side {
                    if std::mem::replace(&mut held, true) {
                        "taken back"
                    } else {
                        "taken"
                    }
                } else if std::mem::replace(&mut lost, true) {
                    "lost again"
                } else {
                    "lost"
                };
                let minute = Time::from_seconds(change.at.seconds() / 60 * 60);
                how.push(format!("{what} at {}", clock::format(minute)));
            }
            if let Some(first) = first {
                let how = times(&how.join(", "), today);
                changed.push((objective.tier, first, Changed { objective: i, how }));
            }
        }
        changed.sort_by_key(|(tier, first, _)| (*tier, *first));
        changed.into_iter().map(|(_, _, c)| c).collect()
    }

    /// What a unit went through, from the start to now.
    fn unit_day(&self, unit: &Unit) -> UnitDay {
        let fought: Vec<u32> = self
            .events()
            .iter()
            .filter_map(|e| match &e.event {
                Event::ResponseChosen {
                    contact, unit: u, ..
                } if *u == unit.id => Some(*contact),
                _ => None,
            })
            .collect();
        let states = self.states().iter().filter(|s| s.unit == unit.id);
        let (lost, regained) = steps(states.map(|s| s.strength));
        UnitDay {
            unit: unit.id.clone(),
            contacts: fought.iter().collect::<BTreeSet<_>>().len(),
            exchanges: fought.len(),
            lost,
            regained,
            moved_m: unit.moved_m(self.now()).round() as u32,
        }
    }
}

/// The steps of strength lost, and those regained, by a unit that went
/// through `strengths`.
fn steps(strengths: impl IntoIterator<Item = Strength>) -> (u32, u32) {
    let strengths: Vec<u32> = strengths.into_iter().map(|s| s as u32).collect();
    let (mut lost, mut regained) = (0, 0);
    for step in strengths.windows(2) {
        lost += step[1].saturating_sub(step[0]);
        regained += step[0].saturating_sub(step[1]);
    }
    (lost, regained)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::field::control::{ControlChange, Hold};
    use crate::field::scenario::{ActionKind, OrderText};
    use crate::field::testmap::{grid, m, scenario_on, stats, unit, valley, with_sites};

    /// The valley with an objective of each tier, and two that nobody
    /// comes near. N1 and N2 are NATO's, R1 Russia's.
    fn world() -> World {
        let terrain = with_sites(&[
            ("Farm", "farm", Tier::Tertiary, m(300.0, 450.0)),
            ("Mill", "mill", Tier::Secondary, m(60.0, 450.0)),
            ("Bridge", "bridge", Tier::Primary, m(207.5, 50.0)),
            ("Hilltop", "hilltop", Tier::Primary, m(140.0, 500.0)),
        ]);
        let units = format!(
            "{}{}{}",
            unit("N1", "nato", "infantry", m(30.0, 580.0)),
            unit("N2", "nato", "infantry", m(100.0, 580.0)),
            unit("R1", "russia", "infantry", m(380.0, 30.0)),
        );
        World::from_scenario(
            scenario_on(terrain, &units, true, stats()).expect("the scenario loads"),
        )
    }

    /// Hands the objective named `name` to a side at `at`.
    fn hand(world: &mut World, name: &str, at: &str, holder: Side) {
        let control = &mut world.control;
        let objective = control
            .objectives
            .iter()
            .position(|o| o.name == name)
            .expect("the objective");
        let hold = Hold {
            holder,
            contested: false,
        };
        control.holds[objective] = hold;
        control.changes.push(ControlChange {
            at: clock::parse(at).expect("a time"),
            objective,
            hold,
        });
    }

    fn changed(world: &World, side: Side) -> Vec<(String, String)> {
        world
            .changed_hands(side)
            .into_iter()
            .map(|c| (world.control().objectives[c.objective].name.clone(), c.how))
            .collect()
    }

    #[test]
    fn a_world_has_a_summary_for_each_side_once_it_has_ended() {
        let mut world = world();
        assert_eq!(world.summary(Side::Nato), None);
        world.run();
        let nato = world.summary(Side::Nato).expect("it has ended");
        let day = nato.result.expect("objectives are in play");
        assert_eq!(day.finish, Finish::Won);
        assert_eq!(day.title, "Your side won");
        assert_eq!(
            day.why,
            "It holds every primary objective, and none is contested."
        );
        assert_eq!(
            day.conditions,
            [
                "Your side kept 100% of its strength and the enemy 100%: it won, but did not preserve its force."
            ]
        );
        let held: Vec<[u32; 4]> = day
            .tiers
            .iter()
            .map(|t| [t.total, t.held, t.enemy, t.contested])
            .collect();
        assert_eq!(held, [[2, 2, 0, 0], [1, 1, 0, 0], [1, 1, 0, 0]]);
        assert_eq!(day.changed, []);
        assert_eq!(nato.kept, Some(Kept { points: 6, of: 6 }));
        assert_eq!(nato.enemy_kept, Some(Kept { points: 3, of: 3 }));
        let units: Vec<&str> = nato.units.iter().map(|u| u.unit.as_str()).collect();
        assert_eq!(units, ["N1", "N2"]);

        // The same day for the other side.
        let russia = world.summary(Side::Russia).expect("it has ended");
        let day = russia.result.expect("objectives are in play");
        assert_eq!(day.finish, Finish::Lost);
        assert_eq!(day.title, "The enemy won");
        assert_eq!([day.tiers[0].held, day.tiers[0].enemy], [0, 2]);
        assert_eq!(russia.kept, Some(Kept { points: 3, of: 3 }));
        assert_eq!(russia.enemy_kept, Some(Kept { points: 6, of: 6 }));
        assert_eq!(russia.units.len(), 1);
    }

    #[test]
    fn what_the_enemy_kept_is_told_only_when_a_side_won() {
        let mut world = world();
        hand(&mut world, "Bridge", "08:30", Side::Russia);
        world.run();
        for side in Side::BOTH {
            let summary = world.summary(side).expect("it has ended");
            assert!(summary.kept.is_some());
            assert_eq!(summary.enemy_kept, None);
            let day = summary.result.expect("objectives are in play");
            assert_eq!(day.finish, Finish::Undecided);
        }
    }

    #[test]
    fn an_objective_that_changed_hands_says_when_for_each_side() {
        let mut world = world();
        world.run();
        hand(&mut world, "Mill", "08:10", Side::Russia);
        hand(&mut world, "Farm", "08:15", Side::Russia);
        hand(&mut world, "Hilltop", "08:20", Side::Russia);
        hand(&mut world, "Mill", "08:30:10", Side::Nato);
        // Contested and then not: it stays in the same hands.
        hand(&mut world, "Mill", "08:35", Side::Nato);
        hand(&mut world, "Mill", "08:40", Side::Russia);
        let said = |side| {
            changed(&world, side)
                .into_iter()
                .map(|(name, how)| format!("{name}: {how}"))
                .collect::<Vec<_>>()
        };
        // By tier, then in the order they first changed hands.
        assert_eq!(
            said(Side::Nato),
            [
                "Hilltop: lost at 08:20",
                "Mill: lost at 08:10, taken back at 08:30, lost again at 08:40",
                "Farm: lost at 08:15",
            ]
        );
        assert_eq!(
            said(Side::Russia),
            [
                "Hilltop: taken at 08:20",
                "Mill: taken at 08:10, lost at 08:30, taken back at 08:40",
                "Farm: taken at 08:15",
            ]
        );
    }

    #[test]
    fn a_unit_sums_up_its_fights_and_its_moves() {
        let mut world = World::from_scenario(
            scenario_on(
                valley(),
                &format!(
                    "{}{}{}",
                    unit("N1", "nato", "infantry", m(60.0, 100.0)),
                    unit("N2", "nato", "infantry", m(380.0, 30.0)),
                    unit("R1", "russia", "infantry", m(60.0, 490.0)),
                ),
                true,
                stats(),
            )
            .expect("the scenario loads"),
        );
        // R1 moves south, until N2 sees it across the river.
        let mut order = OrderText::new("R1", ActionKind::Move);
        order.to = Some(grid(m(60.0, 120.0)));
        world.give(Side::Russia, order).expect("taken");
        world.run();
        let day = |world: &World, id: &str| {
            let unit = world.unit(id).expect("the unit");
            world.unit_day(unit)
        };
        // N2 fought it, and N1 nobody.
        let n1 = day(&world, "N1");
        assert_eq!([n1.contacts, n1.exchanges], [0, 0]);
        assert_eq!([n1.lost, n1.regained, n1.moved_m], [0, 0, 0]);
        let n2 = day(&world, "N2");
        assert_eq!(n2.contacts, 1);
        assert!(n2.exchanges > 0);
        assert_eq!(n2.moved_m, 0);
        // R1 covered part of the 370 m before its contact.
        let r1 = day(&world, "R1");
        assert_eq!([r1.contacts, r1.exchanges], [1, n2.exchanges]);
        assert!((1..400).contains(&r1.moved_m), "{}", r1.moved_m);
    }

    #[test]
    fn strength_lost_and_regained_count_apart() {
        use Strength::{Broken, Depleted, Fresh, Pressured};
        assert_eq!(steps([]), (0, 0));
        assert_eq!(steps([Fresh]), (0, 0));
        // Two steps at one go are two.
        assert_eq!(steps([Fresh, Depleted, Pressured, Broken]), (4, 1));
        assert_eq!(steps([Pressured, Fresh, Fresh, Pressured]), (1, 1));
    }

    #[test]
    fn a_world_where_units_dont_fight_ends_with_no_result() {
        let mut world = World::from_scenario(
            scenario_on(
                valley(),
                &unit("N1", "nato", "infantry", m(60.0, 100.0)),
                false,
                stats(),
            )
            .expect("the scenario loads"),
        );
        world.run();
        let summary = world.summary(Side::Nato).expect("it has ended");
        assert_eq!(summary.result, None);
        assert_eq!(summary.kept, None);
        assert_eq!(summary.units.len(), 1);
    }
}
