// SPDX-License-Identifier: AGPL-3.0-or-later
//! Orders, the timed steps that carry them out, and standing instructions
//! for contact.
//!
//! From "Order lifecycle" in `docs/reference/prototype/operating-procedure.md`:
//! a unit has at most one active operational order, and a new accepted
//! order replaces the old one along with its behaviors.
//!
//! The engine runs an order as a queue of timed [`Step`]s: one leg per
//! sector entered, then any preparation. When contact interrupts, the
//! current step's timer pauses and later resumes with the same remaining
//! time.
//!
//! Once its steps are done, an order stays in force as the unit's position
//! order, so its contact instructions keep applying until a new order
//! replaces it.

use std::collections::VecDeque;

use serde::{Deserialize, Serialize};

use crate::clock::{SECONDS_PER_MINUTE, Time};
use crate::map::SectorId;
use crate::units::{Strength, UnitId};

/// The commander decision menu for a contact.
///
/// Reserve/commit is one response with an explicit choice, so it appears
/// here as `Reserve` (stay uncommitted) and `Commit` (commit now).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Response {
    Hold,
    Probe,
    Attack,
    Prepare,
    Reserve,
    Commit,
    Withdraw,
}

impl Response {
    pub fn label(self) -> &'static str {
        match self {
            Response::Hold => "hold",
            Response::Probe => "probe",
            Response::Attack => "attack",
            Response::Prepare => "prepare",
            Response::Reserve => "stay in reserve",
            Response::Commit => "commit",
            Response::Withdraw => "withdraw",
        }
    }

    /// Attack, Commit and Probe press the enemy; the others do not.
    pub fn presses(self) -> bool {
        matches!(self, Response::Attack | Response::Commit | Response::Probe)
    }
}

/// A standing instruction for contact: one primary response, with an
/// optional limit and fallback, as the decision menu allows. For example,
/// "Attack, but withdraw to B2 once depleted".
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContactPlan {
    pub response: Response,
    /// Withdraw instead once the unit's strength falls to this level.
    #[serde(default)]
    pub withdraw_at: Option<Strength>,
    /// Where to withdraw to: a neighboring sector. Without one, the engine
    /// picks the safest sector.
    #[serde(default)]
    pub withdraw_to: Option<SectorId>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Action {
    /// Move along a route. `route` lists every sector entered, in order;
    /// empty means the fastest route to `to`.
    Move {
        to: SectorId,
        route: Vec<SectorId>,
        unknown_route: bool,
        /// A slower, deliberate movement: the order states the minimum
        /// time it takes.
        at_least_minutes: Option<u32>,
    },
    /// Establish a temporary position.
    Prepare,
    /// Observe one adjacent sector.
    Observe { sector: SectorId },
    /// Stay in the current sector.
    Hold,
}

/// What a unit does when it arrives.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OnArrival {
    #[default]
    Hold,
    Prepare,
}

/// An order as submitted, with the minimum order form's fields.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Order {
    pub id: String,
    pub unit: UnitId,
    pub action: Action,
    pub purpose: String,
    pub on_arrival: OnArrival,
    pub on_contact: Option<ContactPlan>,
    /// Set for orders the engine writes itself, such as a withdrawal after
    /// an exchange.
    pub withdrawal: bool,
}

/// One timed piece of an order in progress.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Step {
    /// Move into the next sector.
    Leg {
        to: SectorId,
        minutes: u32,
        crossing: bool,
    },
    /// Establish a temporary position.
    Prepare { minutes: u32 },
    /// Deliberately observe one adjacent sector.
    Observe { sector: SectorId, minutes: u32 },
    /// Busy for a time, such as reorganizing after a withdrawal.
    Busy { minutes: u32, why: String },
}

impl Step {
    pub fn minutes(&self) -> u32 {
        match self {
            Step::Leg { minutes, .. }
            | Step::Prepare { minutes }
            | Step::Observe { minutes, .. }
            | Step::Busy { minutes, .. } => *minutes,
        }
    }

    fn set_minutes(&mut self, m: u32) {
        match self {
            Step::Leg { minutes, .. }
            | Step::Prepare { minutes }
            | Step::Observe { minutes, .. }
            | Step::Busy { minutes, .. } => *minutes = m,
        }
    }
}

/// The current step's timer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Timer {
    /// No step is running: the order is done and the unit holds.
    Idle,
    Running {
        ends_at: Time,
    },
    /// Paused by contact, with the seconds the step still needs.
    Paused {
        remaining_s: u32,
    },
}

/// An accepted order in progress.
#[derive(Clone, Debug)]
pub struct ActiveOrder {
    pub order: Order,
    /// Steps still to do. The front one is current.
    pub steps: VecDeque<Step>,
    pub timer: Timer,
    /// Changes every time the timer is rescheduled, so a stale wake-up for
    /// an old timer is ignored.
    pub token: u64,
}

impl ActiveOrder {
    pub fn new(order: Order, steps: VecDeque<Step>) -> ActiveOrder {
        ActiveOrder {
            order,
            steps,
            timer: Timer::Idle,
            token: 0,
        }
    }

    /// Seconds left in the whole order, counting the current step's
    /// remaining time if it is running or paused.
    pub fn remaining_seconds(&self, now: Time) -> u32 {
        let current = match (self.timer, self.steps.front()) {
            (Timer::Running { ends_at }, Some(_)) => ends_at.seconds_since(now),
            (Timer::Paused { remaining_s }, Some(_)) => remaining_s,
            (Timer::Idle, Some(step)) => step.minutes() * SECONDS_PER_MINUTE,
            (_, None) => 0,
        };
        let later: u32 = self.steps.iter().skip(1).map(Step::minutes).sum();
        current + later * SECONDS_PER_MINUTE
    }

    /// The sector the current leg is heading into, if the unit is moving or
    /// paused mid-move.
    pub fn next_sector(&self) -> Option<&SectorId> {
        match self.steps.front() {
            Some(Step::Leg { to, .. }) => Some(to),
            _ => None,
        }
    }

    /// Whether the current leg's timer is running (the unit is on its way).
    pub fn is_moving(&self) -> bool {
        matches!(self.timer, Timer::Running { .. }) && self.next_sector().is_some()
    }

    /// Adds minutes to the current step, such as a time consequence.
    pub fn delay(&mut self, minutes: u32) {
        match &mut self.timer {
            Timer::Paused { remaining_s } => *remaining_s += minutes * SECONDS_PER_MINUTE,
            Timer::Running { ends_at } => *ends_at = ends_at.plus_minutes(minutes),
            Timer::Idle => {
                if let Some(step) = self.steps.front_mut() {
                    let m = step.minutes() + minutes;
                    step.set_minutes(m);
                }
            }
        }
    }
}
