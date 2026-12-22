// SPDX-License-Identifier: AGPL-3.0-or-later
//! **S13 on the map (placeholder): recovery out of contact.**
//!
//! The sector rules have a unit's readiness come back "after a
//! reorganization period", and a depleted unit "reorganize before another
//! deliberate attack", but leave how long that takes, and what it brings
//! back, to the game master. On a terrain map, with the numbers in S13 of
//! `data/rules/stats.toml`:
//!
//! 1. **Resting.** A unit rests while it is on the map, out of contact,
//!    standing still, with no order waiting for a contact to end, and not
//!    observing: it holds or reorganizes.
//! 2. **Readiness.** Resting, it gets its readiness back a step at a
//!    time: shaken to recovering, then recovering to steady. A step takes
//!    `holding_minutes` while it holds, and `reorganizing_minutes` while
//!    it reorganizes.
//! 3. **Strength.** A unit that reorganizes, once steady, gets its
//!    strength back a step at a time too, each taking `strength_minutes`:
//!    broken to depleted, depleted to pressured, pressured to fresh. A
//!    unit that only holds does not.
//! 4. **Done.** Steady and fresh, a unit that reorganizes has finished,
//!    and holds.
//!
//! Each step counts from the moment the unit started resting, or from its
//! last step. Anything that ends its rest, such as a move, a contact, an
//! order waiting for a contact to end or an order to observe, loses the
//! step under way: the next one starts from nothing when the unit rests
//! again. So does a switch between holding and reorganizing. A new order
//! to go on as it is, such as to hold for a unit holding, changes nothing.
//!
//! Each step, and the end of reorganizing, is logged for the unit's side.
//! [`World::recovery`] tells a commander when the steps still to come are
//! due, or what holds them up.

use serde::{Deserialize, Serialize};

use super::log::Event;
use super::stats::RecoveryRules;
use super::world::{Stance, Unit, Wake, World};
use crate::clock::Time;
use crate::events::Visibility;
use crate::units::{Readiness, Strength};

/// A unit's rest out of contact: the stance it rests in, and the token of
/// its next step of recovery and when that is due.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Rest {
    pub(super) stance: Stance,
    pub(super) token: u64,
    pub(super) due: Time,
}

/// What a unit that has something to recover can count on.
#[derive(Clone, Debug, PartialEq)]
pub struct Recovery {
    /// Each step to come while nothing disturbs its rest, in order. A step
    /// due after the scenario's end never comes.
    pub steps: Vec<Step>,
    /// What keeps it from recovering or, after the steps, from recovering
    /// the rest.
    pub held_up: Option<HeldUp>,
}

/// A step of recovery: when it is due, and how the unit stands from then
/// on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Step {
    pub at: Time,
    pub readiness: Readiness,
    pub strength: Strength,
}

/// What keeps a unit from recovering.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HeldUp {
    /// It is in a contact.
    Contact,
    /// It is on the move.
    Moving,
    /// An order of its waits to start.
    Waiting,
    /// It observes, which is no rest.
    Observing,
    /// It holds, which brings back no strength: only reorganizing does.
    Holding,
}

/// The minutes a unit resting in `stance` takes for its next step, or
/// `None` when that stance brings it nothing more back.
fn step_minutes(
    rules: &RecoveryRules,
    stance: Stance,
    readiness: Readiness,
    strength: Strength,
) -> Option<u32> {
    match (stance, readiness, strength) {
        (Stance::Observe, ..) | (Stance::Hold, Readiness::Steady, _) => None,
        (Stance::Hold, ..) => Some(rules.holding_minutes),
        (Stance::Reorganize, Readiness::Steady, Strength::Fresh) => None,
        (Stance::Reorganize, Readiness::Steady, _) => Some(rules.strength_minutes),
        (Stance::Reorganize, ..) => Some(rules.reorganizing_minutes),
    }
}

impl World {
    /// Whether a unit stands still out of contact: on the map, out of
    /// contact, neither moving nor falling back, with no order waiting for
    /// a contact to end.
    fn stands_still(&self, unit: usize) -> bool {
        let u = &self.units[unit];
        u.on_map()
            && u.contact.is_none()
            && !u.is_moving()
            && !u.falling_back
            && u.waiting.is_none()
    }

    /// The minutes a unit takes for its next step in its stance, if it has
    /// something to recover that way.
    fn next_step_minutes(&self, unit: usize) -> Option<u32> {
        let u = &self.units[unit];
        let rules = &self.scenario.stats.recovery;
        step_minutes(rules, u.stance, u.readiness, u.strength)
    }

    /// How a unit rests now: in its stance, if it rests and has something
    /// to recover; otherwise `None`.
    pub(super) fn rests(&self, unit: usize) -> Option<Stance> {
        (self.next_step_minutes(unit).is_some() && self.stands_still(unit))
            .then_some(self.units[unit].stance)
    }

    /// What a unit can count on to recover, if it has anything to: each
    /// step to come while it rests on undisturbed, and what holds up the
    /// rest. `None` for a unit off the map, or steady and fresh, and for
    /// any once the world has ended.
    pub fn recovery(&self, u: &Unit) -> Option<Recovery> {
        let (mut readiness, mut strength) = (u.readiness, u.strength);
        let recovered = readiness == Readiness::Steady && strength == Strength::Fresh;
        if recovered || !u.on_map() || self.has_ended() {
            return None;
        }
        let Some(rest) = &u.rest else {
            let held_up = if u.contact.is_some() {
                HeldUp::Contact
            } else if u.is_moving() {
                HeldUp::Moving
            } else if u.waiting.is_some() {
                HeldUp::Waiting
            } else if u.stance == Stance::Observe {
                HeldUp::Observing
            } else {
                HeldUp::Holding
            };
            return Some(Recovery {
                steps: Vec::new(),
                held_up: Some(held_up),
            });
        };
        let rules = &self.scenario.stats.recovery;
        let mut steps = Vec::new();
        let mut at = rest.due;
        loop {
            if readiness != Readiness::Steady {
                readiness = readiness.recovered();
            } else {
                strength = strength.stronger();
            }
            steps.push(Step {
                at,
                readiness,
                strength,
            });
            match step_minutes(rules, rest.stance, readiness, strength) {
                Some(minutes) => at = at.plus_minutes(minutes),
                None => break,
            }
        }
        Some(Recovery {
            steps,
            held_up: (strength != Strength::Fresh).then_some(HeldUp::Holding),
        })
    }

    /// Once everything due at a moment has happened: each unit that now
    /// rests starts resting, unless it already does in the same stance,
    /// and each unit that no longer rests stops. A unit that reorganizes
    /// and stands still out of contact with nothing left to recover has
    /// finished, and holds.
    pub(super) fn check_rest(&mut self) {
        for unit in 0..self.units.len() {
            let u = &self.units[unit];
            if u.stance == Stance::Reorganize
                && u.readiness == Readiness::Steady
                && u.strength == Strength::Fresh
                && self.stands_still(unit)
            {
                let u = &mut self.units[unit];
                u.stance = Stance::Hold;
                u.posture = Stance::Hold.posture();
                let (id, side, at) = (u.id.clone(), u.side, u.at);
                let event = Event::ReorganizeFinished {
                    unit: id,
                    at: self.grid(at),
                };
                self.log(Visibility::Side(side), event);
            }
            let rests = self.rests(unit);
            let resting = self.units[unit].rest.as_ref().map(|r| r.stance);
            if rests == resting {
                continue;
            }
            self.units[unit].rest = None;
            if let (Some(stance), Some(minutes)) = (rests, self.next_step_minutes(unit)) {
                let token = self.new_token();
                let due = self.now.plus_minutes(minutes);
                self.units[unit].rest = Some(Rest { stance, token, due });
                self.schedule(due, Wake::Recover { unit, token });
            }
        }
    }

    /// A resting unit's next step is due: it gets back a step of
    /// readiness, or, reorganizing and steady, of strength. The next
    /// step, if any, starts from now.
    pub(super) fn recover(&mut self, unit: usize, token: u64) {
        let Some(rest) = self.units[unit].rest.take() else {
            return;
        };
        if rest.token != token || self.rests(unit) != Some(rest.stance) {
            self.units[unit].rest = Some(rest);
            return;
        }
        let u = &mut self.units[unit];
        let event = if u.readiness != Readiness::Steady {
            let from = u.readiness;
            u.readiness = from.recovered();
            Event::ReadinessRecovered {
                unit: u.id.clone(),
                from,
                to: u.readiness,
            }
        } else {
            let from = u.strength;
            u.strength = from.stronger();
            Event::StrengthRecovered {
                unit: u.id.clone(),
                from,
                to: u.strength,
            }
        };
        let side = u.side;
        self.log(Visibility::Side(side), event);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock;
    use crate::field::scenario::{ActionKind, OrderText};
    use crate::field::testmap::{grid, m, scenario_from, stats, unit, valley};
    use crate::units::Side;

    /// N1, an infantry platoon alone on the valley from 08:00 to 20:00,
    /// worn down as given.
    fn worn(readiness: Readiness, strength: Strength) -> World {
        let s = scenario_from(
            valley(),
            ("08:00", "20:00"),
            "",
            &unit("N1", "nato", "infantry", m(250.0, 100.0)),
            true,
            stats(),
        )
        .expect("the scenario loads");
        let mut world = World::from_scenario(s);
        world.units[0].readiness = readiness;
        world.units[0].strength = strength;
        world.advance_to(world.start());
        world
    }

    fn outlook(world: &World) -> Option<Recovery> {
        world.recovery(world.unit("N1").expect("N1"))
    }

    fn give(world: &mut World, action: ActionKind, to: Option<String>) {
        let mut order = OrderText::new("N1", action);
        order.to = to;
        world.give(Side::Nato, order).expect("taken");
    }

    /// Runs the world to its end, and returns each step the unit really
    /// took, as an outlook gives them.
    fn steps_taken(world: &mut World) -> Vec<Step> {
        let mut steps = Vec::new();
        let mut t = world.now();
        while !world.has_ended() {
            let u = world.unit("N1").expect("N1");
            let before = (u.readiness, u.strength);
            t = t.plus_minutes(1);
            world.advance_to(t);
            let u = world.unit("N1").expect("N1");
            if (u.readiness, u.strength) != before {
                steps.push(Step {
                    at: world.now(),
                    readiness: u.readiness,
                    strength: u.strength,
                });
            }
        }
        steps
    }

    #[test]
    fn the_outlook_of_a_unit_that_rests_comes_true() {
        // Reorganizing, it gets everything back.
        let mut world = worn(Readiness::Shaken, Strength::Depleted);
        give(&mut world, ActionKind::Reorganize, None);
        let all = outlook(&world).expect("something to recover");
        let times: Vec<String> = all.steps.iter().map(|s| clock::format(s.at)).collect();
        assert_eq!(times, ["D1 08:30", "D1 09:00", "D1 11:00", "D1 13:00"]);
        assert_eq!(all.held_up, None);
        // Part of the way there, the rest of it is what is left.
        world.advance_to(clock::parse("08:40").expect("a time"));
        let rest = outlook(&world).expect("something to recover");
        assert_eq!(rest.steps, all.steps[1..]);
        assert_eq!(steps_taken(&mut world), all.steps[1..]);
        assert_eq!(outlook(&world), None, "steady and fresh");

        // Holding brings its readiness back, and then nothing more.
        let mut world = worn(Readiness::Shaken, Strength::Depleted);
        let holding = outlook(&world).expect("something to recover");
        assert_eq!(holding.steps.len(), 2);
        assert_eq!(holding.held_up, Some(HeldUp::Holding));
        assert_eq!(steps_taken(&mut world), holding.steps);

        // Fresh, that is all it needs.
        let mut world = worn(Readiness::Recovering, Strength::Fresh);
        let holding = outlook(&world).expect("something to recover");
        assert_eq!((holding.steps.len(), holding.held_up), (1, None));
        assert_eq!(steps_taken(&mut world), holding.steps);
    }

    #[test]
    fn the_outlook_says_what_keeps_a_unit_from_recovering() {
        let held_up = |world: &World| {
            let outlook = outlook(world).expect("something to recover");
            assert!(outlook.steps.is_empty(), "{outlook:?}");
            outlook.held_up
        };
        let mut world = worn(Readiness::Steady, Strength::Pressured);
        assert_eq!(held_up(&world), Some(HeldUp::Holding));
        give(&mut world, ActionKind::Observe, None);
        assert_eq!(held_up(&world), Some(HeldUp::Observing));
        give(&mut world, ActionKind::Move, Some(grid(m(250.0, 300.0))));
        assert_eq!(held_up(&world), Some(HeldUp::Moving));
        world.units[0].contact = Some(1);
        assert_eq!(held_up(&world), Some(HeldUp::Contact));

        // A unit with nothing to recover has no outlook.
        assert_eq!(outlook(&worn(Readiness::Steady, Strength::Fresh)), None);
    }
}
