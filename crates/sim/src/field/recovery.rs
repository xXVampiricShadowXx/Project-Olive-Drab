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

use super::log::Event;
use super::world::{Stance, Wake, World};
use crate::events::Visibility;
use crate::units::{Readiness, Strength};

/// A unit's rest out of contact: the stance it rests in, and the token of
/// its next step of recovery.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Rest {
    pub(super) stance: Stance,
    pub(super) token: u64,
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

    /// How a unit rests now: in its stance, if it rests and has something
    /// to recover; otherwise `None`.
    pub(super) fn rests(&self, unit: usize) -> Option<Stance> {
        let u = &self.units[unit];
        let recovers = match u.stance {
            Stance::Observe => false,
            Stance::Hold => u.readiness != Readiness::Steady,
            Stance::Reorganize => u.readiness != Readiness::Steady || u.strength != Strength::Fresh,
        };
        (recovers && self.stands_still(unit)).then_some(u.stance)
    }

    /// The minutes a unit resting in `stance` takes for its next step.
    fn step_minutes(&self, unit: usize, stance: Stance) -> u32 {
        let rules = &self.scenario.stats.recovery;
        if self.units[unit].readiness != Readiness::Steady {
            match stance {
                Stance::Reorganize => rules.reorganizing_minutes,
                Stance::Hold | Stance::Observe => rules.holding_minutes,
            }
        } else {
            rules.strength_minutes
        }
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
            if let Some(stance) = rests {
                let token = self.new_token();
                let at = self.now.plus_minutes(self.step_minutes(unit, stance));
                self.units[unit].rest = Some(Rest { stance, token });
                self.schedule(at, Wake::Recover { unit, token });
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
