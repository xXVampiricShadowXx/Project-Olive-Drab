// SPDX-License-Identifier: AGPL-3.0-or-later
//! The world: the master record of one running scenario, and the loop that
//! advances it.
//!
//! The world keeps a queue of scheduled moments: an order arriving, a step
//! finishing, an exchange falling due, the end of the day. [`World::run`]
//! takes them in time order. After each one it checks for contact, updates
//! what each side can see, and recomputes control.
//!
//! **Interpretations** made here, listed for review in `crates/README.md`:
//!
//! - A unit stays in its sector until it enters the next one. There are no
//!   halfway positions, so a leg's time passes before the unit is in the
//!   new sector.
//! - One condition adjustment, the largest active when the order starts,
//!   applies to the whole order. A move's extra minutes go on its last leg.
//! - Once its steps are done, an order stays in force as the unit's
//!   position order, so its contact instruction keeps applying.
//! - A new order for a unit in contact waits until the contact ends, but
//!   its contact instruction applies at once.
//! - Everything due at the same second happens together, before the
//!   engine checks for contact.
//! - The day ends at the end time exactly. Anything due at that second,
//!   such as a move finishing, does not count: "completed before the exact
//!   deadline".

use std::collections::{BTreeMap, VecDeque};

use serde::Serialize;

use crate::clock::{self, SECONDS_PER_MINUTE, Time};
use crate::contact::{Contact, ContactId};
use crate::control::{self, ControlState, TownControl};
use crate::dice::Dice;
use crate::events::{Event, Logged, Visibility};
use crate::judgment::Judgment;
use crate::map::{Map, SectorId};
use crate::movement::{self, MoveRequest};
use crate::observe::Picture;
use crate::orders::{Action, ActiveOrder, ContactPlan, OnArrival, Order, Step, Timer};
use crate::rules::{Adjustment, ConditionKind, Timing};
use crate::scenario::{ConditionWindow, Scenario, ScriptedOrder};
use crate::units::{Posture, Side, Strength, Unit, UnitId};

/// Something scheduled to happen.
#[derive(Clone, Debug)]
pub(crate) enum Wake {
    End,
    Script(usize),
    Condition { kind: ConditionKind, starts: bool },
    StepDone { unit: UnitId, token: u64 },
    Exchange { contact: ContactId, number: u32 },
}

/// One side's commander record.
#[derive(Clone, Debug)]
pub struct SideState {
    pub name: String,
    pub zone: Vec<SectorId>,
    pub picture: Picture,
}

/// Counts for the summary.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Stats {
    pub contacts: u32,
    pub exchanges: u32,
    pub rule_gaps: u32,
}

/// The primary result.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "result", content = "side", rename_all = "snake_case")]
pub enum GameResult {
    Win(Side),
    Draw,
    NoWinner,
}

/// How the scenario ended.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Outcome {
    pub ended_at: Time,
    /// True when an immediate victory ended the scenario early.
    pub early: bool,
    pub town: ControlState,
    pub result: GameResult,
    /// For a contested town: which side has the stronger position. This is
    /// a non-authoritative narrative, not a win.
    pub stronger_position: Option<String>,
    pub stats: Stats,
}

/// The master record of a running scenario.
pub struct World {
    pub(crate) name: String,
    pub(crate) map: Map,
    pub(crate) timing: Timing,
    pub(crate) judgment: Judgment,
    pub(crate) seed: u64,
    pub(crate) dice: Dice,
    pub(crate) end: Time,
    pub(crate) now: Time,
    pub(crate) units: BTreeMap<UnitId, Unit>,
    pub(crate) sides: BTreeMap<Side, SideState>,
    pub(crate) contacts: BTreeMap<ContactId, Contact>,
    pub(crate) next_contact: ContactId,
    pub(crate) conditions: Vec<ConditionWindow>,
    pub(crate) stats: Stats,
    script: Vec<ScriptedOrder>,
    queue: BTreeMap<(Time, u64), Wake>,
    queue_seq: u64,
    next_token: u64,
    engine_orders: u32,
    log: Vec<Logged>,
    control: Option<TownControl>,
    outcome: Option<Outcome>,
}

impl World {
    /// Sets up a scenario. `seed` overrides the scenario's own seed.
    pub fn from_scenario(scenario: Scenario, seed: Option<u64>) -> World {
        let seed = seed.unwrap_or(scenario.seed);
        let sides = scenario
            .sides
            .iter()
            .map(|(side, s)| {
                (
                    *side,
                    SideState {
                        name: s.name.clone(),
                        zone: s.zone.clone(),
                        picture: Picture::default(),
                    },
                )
            })
            .collect();
        let mut world = World {
            name: scenario.name,
            map: scenario.map,
            timing: scenario.timing,
            judgment: scenario.judgment,
            seed,
            dice: Dice::new(seed),
            end: scenario.end,
            now: scenario.start,
            units: scenario
                .units
                .into_iter()
                .map(|u| (u.id.clone(), u))
                .collect(),
            sides,
            contacts: BTreeMap::new(),
            next_contact: 1,
            conditions: scenario.conditions,
            stats: Stats::default(),
            script: scenario.orders,
            queue: BTreeMap::new(),
            queue_seq: 0,
            next_token: 0,
            engine_orders: 0,
            log: Vec::new(),
            control: None,
            outcome: None,
        };

        // The end comes first at its moment, then conditions, then orders.
        world.schedule(world.end, Wake::End);
        let start = world.now;
        for c in world.conditions.clone() {
            if c.until > start && c.from < world.end {
                world.schedule(
                    c.from.max(start),
                    Wake::Condition {
                        kind: c.kind,
                        starts: true,
                    },
                );
                if c.until < world.end {
                    world.schedule(
                        c.until,
                        Wake::Condition {
                            kind: c.kind,
                            starts: false,
                        },
                    );
                }
            }
        }
        for (i, s) in world
            .script
            .iter()
            .enumerate()
            .map(|(i, s)| (i, s.at))
            .collect::<Vec<_>>()
        {
            world.schedule(s, Wake::Script(i));
        }

        world.log(
            Visibility::Public,
            Event::ScenarioStarted {
                name: world.name.clone(),
                map: world.map.name.clone(),
                seed,
                ends: clock::format(world.end),
            },
        );
        for side in Side::BOTH {
            let s = &world.sides[&side];
            let briefing = Event::SideBriefed {
                side,
                name: s.name.clone(),
                units: world
                    .units
                    .values()
                    .filter(|u| u.side == side)
                    .map(|u| u.id.clone())
                    .collect(),
                zone: s.zone.clone(),
            };
            world.log(Visibility::Side(side), briefing);
        }
        world.settle();
        world
    }

    /// Runs the scenario to its end and returns the outcome.
    pub fn run(&mut self) -> Outcome {
        self.advance_to(self.end);
        self.outcome
            .clone()
            .expect("the end of the day always ends the scenario")
    }

    /// Processes everything scheduled up to and including the moment `t`.
    ///
    /// Everything due at one second happens together: a step that finishes
    /// at 10:15 is finished before a contact that opens at 10:15 can pause
    /// it. Then the engine checks for contact, sight and control.
    pub fn advance_to(&mut self, t: Time) {
        while self.outcome.is_none() {
            let Some((&(at, _), _)) = self.queue.first_key_value() else {
                break;
            };
            if at > t {
                break;
            }
            self.now = at;
            while self.outcome.is_none()
                && let Some((&(next, _), _)) = self.queue.first_key_value()
                && next == at
            {
                let (_, wake) = self.queue.pop_first().expect("checked above");
                self.handle(wake);
            }
            if self.outcome.is_none() {
                self.settle();
            }
        }
        if self.outcome.is_none() && t > self.now {
            self.now = t.min(self.end);
        }
    }

    // --- Read access -------------------------------------------------

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn map(&self) -> &Map {
        &self.map
    }

    pub fn seed(&self) -> u64 {
        self.seed
    }

    pub fn now(&self) -> Time {
        self.now
    }

    pub fn end(&self) -> Time {
        self.end
    }

    /// The whole log: the master record.
    pub fn events(&self) -> &[Logged] {
        &self.log
    }

    /// The log as one side's commander sees it, or the whole master record
    /// for `None`. A side's entries are numbered 1, 2, 3 in its own view,
    /// so gaps in the numbering do not give away hidden events.
    pub fn view(&self, side: Option<Side>) -> Vec<Logged> {
        let shown = self
            .log
            .iter()
            .filter(|l| side.is_none_or(|s| l.to.shown_to(s)));
        shown
            .enumerate()
            .map(|(i, l)| Logged {
                seq: i as u64 + 1,
                ..l.clone()
            })
            .collect()
    }

    pub fn units(&self) -> impl Iterator<Item = &Unit> {
        self.units.values()
    }

    pub fn unit(&self, id: &str) -> Option<&Unit> {
        self.units.get(id)
    }

    pub fn side(&self, side: Side) -> &SideState {
        &self.sides[&side]
    }

    pub fn contacts(&self) -> impl Iterator<Item = &Contact> {
        self.contacts.values()
    }

    pub fn control(&self) -> TownControl {
        control::town_control(&self.map, &self.units)
    }

    pub fn outcome(&self) -> Option<&Outcome> {
        self.outcome.as_ref()
    }

    // --- The loop -----------------------------------------------------

    pub(crate) fn schedule(&mut self, at: Time, wake: Wake) {
        self.queue.insert((at, self.queue_seq), wake);
        self.queue_seq += 1;
    }

    fn new_token(&mut self) -> u64 {
        self.next_token += 1;
        self.next_token
    }

    pub(crate) fn log(&mut self, to: Visibility, event: Event) {
        if matches!(event, Event::RuleGap { .. }) {
            self.stats.rule_gaps += 1;
        }
        let text = event.describe();
        self.log.push(Logged {
            seq: self.log.len() as u64 + 1,
            at: self.now,
            time: clock::format(self.now),
            to,
            text,
            event,
        });
    }

    fn handle(&mut self, wake: Wake) {
        match wake {
            Wake::End => self.finish(false),
            Wake::Script(i) => {
                let order = self.script[i].order.clone();
                self.submit(order);
            }
            Wake::Condition { kind, starts } => {
                let event = if starts {
                    Event::ConditionStarted { condition: kind }
                } else {
                    Event::ConditionEnded { condition: kind }
                };
                self.log(Visibility::Public, event);
            }
            Wake::StepDone { unit, token } => self.complete_step(&unit, token),
            Wake::Exchange { contact, number } => self.run_exchange(contact, number),
        }
    }

    /// After each moment: check for contact, update what each side sees
    /// (and check again if a side learned something), then control.
    fn settle(&mut self) {
        for _ in 0..4 {
            self.check_contacts();
            if !self.observe() {
                break;
            }
        }
        self.update_control();
    }

    // --- Conditions ----------------------------------------------------

    pub(crate) fn condition_active(&self, kind: ConditionKind) -> bool {
        self.conditions
            .iter()
            .any(|c| c.kind == kind && c.active_at(self.now))
    }

    /// The largest active adjustment of one kind, and its condition.
    fn adjustment(&self, pick: impl Fn(&Adjustment) -> u32) -> (u32, Option<ConditionKind>) {
        let mut best = (0, None);
        for kind in ConditionKind::ALL {
            let minutes = pick(self.timing.conditions.get(kind));
            if self.condition_active(kind) && minutes > best.0 {
                best = (minutes, Some(kind));
            }
        }
        best
    }

    // --- Orders ----------------------------------------------------------

    /// Submits an order now. An order that cannot be carried out is
    /// returned to its side with a reason. An accepted order replaces the
    /// unit's previous order.
    pub fn submit(&mut self, order: Order) {
        if self.outcome.is_some() {
            return;
        }
        let Some(unit) = self.units.get(&order.unit) else {
            let reason = "there is no such unit".to_string();
            self.log(
                Visibility::Master,
                Event::OrderReturned {
                    order: order.id,
                    unit: order.unit,
                    reason,
                },
            );
            return;
        };
        let side = unit.side;
        let (mut steps, task, timing) = match self.plan_steps(unit, &order) {
            Ok(planned) => planned,
            Err(reason) => {
                self.log(
                    Visibility::Side(side),
                    Event::OrderReturned {
                        order: order.id,
                        unit: order.unit,
                        reason,
                    },
                );
                return;
            }
        };

        // Time already owed by a busy step (such as falling back) is still
        // owed under the new order.
        let now = self.now;
        if let Some(active) = &unit.order
            && let (Some(Step::Busy { why, .. }), Timer::Running { ends_at }) =
                (active.steps.front(), active.timer)
            && ends_at > now
        {
            steps.push_front(Step::Busy {
                minutes: ends_at.seconds_since(now).div_ceil(SECONDS_PER_MINUTE),
                why: why.clone(),
            });
        }

        let total: u32 = steps.iter().map(Step::minutes).sum();
        let in_contact = unit.contact.is_some();
        let replaces = unit.order.as_ref().map(|a| a.order.id.clone());
        let token = self.new_token();
        let mut active = ActiveOrder::new(order.clone(), steps);
        active.token = token;
        if in_contact && let Some(first) = active.steps.front() {
            active.timer = Timer::Paused {
                remaining_s: first.minutes() * SECONDS_PER_MINUTE,
            };
        }
        let unit = self.units.get_mut(&order.unit).expect("checked above");
        unit.order = Some(active);
        self.log(
            Visibility::Side(side),
            Event::OrderAccepted {
                order: order.id.clone(),
                unit: order.unit.clone(),
                task,
                done_at: (total > 0).then(|| clock::format(now.plus_minutes(total))),
                timing,
                replaces,
                waits_for_contact: in_contact,
            },
        );
        if !in_contact {
            self.start_step(&order.unit);
        }
    }

    /// Turns an order into timed steps, or explains why it cannot be done.
    fn plan_steps(
        &self,
        unit: &Unit,
        order: &Order,
    ) -> Result<(VecDeque<Step>, String, Option<String>), String> {
        if !unit.is_present() {
            return Err("the unit has left the map".into());
        }
        let mut steps = VecDeque::new();
        let (task, timing) = match &order.action {
            Action::Move {
                to,
                route,
                unknown_route,
                at_least_minutes,
            } => {
                let (condition_minutes, condition) = self.adjustment(|a| a.movement);
                let planned = movement::plan(
                    &self.map,
                    &self.timing.movement,
                    &MoveRequest {
                        from: &unit.sector,
                        to,
                        route,
                        unknown_route: *unknown_route,
                        condition_minutes,
                        at_least_minutes: *at_least_minutes,
                    },
                )?;
                let mut timing = planned.explain(condition.map(ConditionKind::label));
                let sectors = planned.sectors();
                let mut task = match &sectors[..sectors.len() - 1] {
                    [] => format!("moves to {to}"),
                    through => format!("moves to {to} through {}", through.join(", ")),
                };
                for (leg, minutes) in planned.legs.iter().zip(planned.leg_times()) {
                    steps.push_back(Step::Leg {
                        to: leg.to.clone(),
                        minutes,
                        crossing: leg.crossing,
                    });
                }
                if order.on_arrival == OnArrival::Prepare {
                    let minutes = self.prepare_minutes();
                    steps.push_back(Step::Prepare { minutes });
                    task += ", then prepares a position";
                    timing += &format!(", then {minutes} min to prepare");
                }
                (task, Some(timing))
            }
            Action::Prepare => {
                let minutes = self.prepare_minutes();
                steps.push_back(Step::Prepare { minutes });
                (
                    format!("prepares a position in {}", unit.sector),
                    Some(format!("{minutes} min")),
                )
            }
            Action::Observe { sector } => {
                if !self.map.are_neighbors(&unit.sector, sector) {
                    return Err(format!("{sector} is not next to {}", unit.sector));
                }
                let (extra, _) = self.adjustment(|a| a.observation);
                let minutes = self.timing.actions.observe_adjacent + extra;
                steps.push_back(Step::Observe {
                    sector: sector.clone(),
                    minutes,
                });
                (format!("observes {sector}"), Some(format!("{minutes} min")))
            }
            Action::Hold => (format!("holds in {}", unit.sector), None),
        };
        Ok((steps, task, timing))
    }

    fn prepare_minutes(&self) -> u32 {
        let (extra, _) = self.adjustment(|a| a.preparation);
        self.timing.actions.establish_position + extra
    }

    /// Starts the unit's current step, or marks the order done.
    fn start_step(&mut self, id: &str) {
        let token = self.new_token();
        let now = self.now;
        let ends = {
            let Some(unit) = self.units.get_mut(id) else {
                return;
            };
            let Some(active) = unit.order.as_mut() else {
                return;
            };
            match active.steps.front() {
                None => {
                    active.timer = Timer::Idle;
                    unit.posture = Posture::Holding;
                    None
                }
                Some(step) => {
                    let ends_at = now.plus_minutes(step.minutes());
                    unit.posture = step_posture(step, active.order.withdrawal);
                    active.timer = Timer::Running { ends_at };
                    active.token = token;
                    Some(ends_at)
                }
            }
        };
        if let Some(ends_at) = ends {
            self.schedule(
                ends_at,
                Wake::StepDone {
                    unit: id.to_string(),
                    token,
                },
            );
        }
    }

    fn complete_step(&mut self, id: &str, token: u64) {
        let now = self.now;
        let (side, step, order_id, done) = {
            let Some(unit) = self.units.get_mut(id) else {
                return;
            };
            let Some(active) = unit.order.as_mut() else {
                return;
            };
            if active.token != token || active.timer != (Timer::Running { ends_at: now }) {
                return; // A stale wake-up for a replaced or paused step.
            }
            let Some(step) = active.steps.pop_front() else {
                return;
            };
            active.timer = Timer::Idle;
            (
                unit.side,
                step,
                active.order.id.clone(),
                active.steps.is_empty(),
            )
        };
        match step {
            Step::Leg { to, .. } => {
                let unit = self.units.get_mut(id).expect("unit");
                unit.sector = to.clone();
                unit.preparation = crate::units::Preparation::Unprepared;
                let sector_name = self
                    .map
                    .sector(&to)
                    .map(|s| s.name.clone())
                    .unwrap_or_default();
                self.log(
                    Visibility::Side(side),
                    Event::Entered {
                        unit: id.to_string(),
                        sector: to,
                        sector_name,
                    },
                );
            }
            Step::Prepare { .. } => {
                let unit = self.units.get_mut(id).expect("unit");
                unit.preparation = unit.preparation.improved();
                let preparation = unit.preparation;
                self.log(
                    Visibility::Side(side),
                    Event::PositionImproved {
                        unit: id.to_string(),
                        preparation,
                    },
                );
            }
            Step::Observe { sector, .. } => self.deliberate_observe(id, &sector),
            Step::Busy { .. } => {}
        }
        if done {
            self.units.get_mut(id).expect("unit").posture = Posture::Holding;
            self.log(
                Visibility::Side(side),
                Event::OrderDone {
                    order: order_id,
                    unit: id.to_string(),
                },
            );
        } else {
            self.start_step(id);
        }
    }

    /// Pauses the unit's running step: contact has interrupted it.
    pub(crate) fn pause_order(&mut self, id: &str) {
        let now = self.now;
        let token = self.new_token();
        if let Some(active) = self.units.get_mut(id).and_then(|u| u.order.as_mut())
            && let Timer::Running { ends_at } = active.timer
        {
            active.timer = Timer::Paused {
                remaining_s: ends_at.seconds_since(now),
            };
            active.token = token;
        }
    }

    /// Restarts a paused step with the time it still needed.
    pub(crate) fn resume_order(&mut self, id: &str) {
        let now = self.now;
        let token = self.new_token();
        let resumed = {
            let Some(unit) = self.units.get_mut(id) else {
                return;
            };
            let side = unit.side;
            let Some(active) = unit.order.as_mut() else {
                return;
            };
            let Timer::Paused { remaining_s } = active.timer else {
                return;
            };
            let ends_at = now.plus_seconds(remaining_s);
            active.timer = Timer::Running { ends_at };
            active.token = token;
            let posture = active
                .steps
                .front()
                .map(|s| step_posture(s, active.order.withdrawal));
            let done_at = now.plus_seconds(active.remaining_seconds(now));
            let order = active.order.id.clone();
            unit.posture = posture.unwrap_or(Posture::Holding);
            (side, ends_at, order, done_at)
        };
        let (side, ends_at, order, done_at) = resumed;
        self.schedule(
            ends_at,
            Wake::StepDone {
                unit: id.to_string(),
                token,
            },
        );
        self.log(
            Visibility::Side(side),
            Event::OrderResumed {
                order,
                unit: id.to_string(),
                done_at: clock::format(done_at),
            },
        );
    }

    /// Drops the rest of the unit's order. The order stays in force as a
    /// position order, so its contact instruction still applies.
    pub(crate) fn close_order(&mut self, id: &str, reason: &str) {
        let Some(unit) = self.units.get_mut(id) else {
            return;
        };
        let side = unit.side;
        let Some(active) = unit.order.as_mut() else {
            return;
        };
        if active.steps.is_empty() {
            return; // Nothing left to close.
        }
        active.steps.clear();
        active.timer = Timer::Idle;
        let order = active.order.id.clone();
        unit.posture = Posture::Holding;
        self.log(
            Visibility::Side(side),
            Event::OrderClosed {
                order,
                unit: id.to_string(),
                reason: reason.to_string(),
            },
        );
    }

    /// Adds minutes to the unit's current step. Returns false if the unit
    /// has no step in progress.
    pub(crate) fn delay(&mut self, id: &str, minutes: u32) -> bool {
        let token = self.new_token();
        let reschedule = {
            let Some(active) = self.units.get_mut(id).and_then(|u| u.order.as_mut()) else {
                return false;
            };
            if active.steps.is_empty() {
                return false;
            }
            active.delay(minutes);
            match active.timer {
                Timer::Running { ends_at } => {
                    active.token = token;
                    Some(ends_at)
                }
                _ => None,
            }
        };
        if let Some(at) = reschedule {
            self.schedule(
                at,
                Wake::StepDone {
                    unit: id.to_string(),
                    token,
                },
            );
        }
        true
    }

    /// Gives a unit an order the engine writes itself, such as falling back
    /// after an exchange, and starts it.
    pub(crate) fn engine_order(
        &mut self,
        id: &str,
        kind: &str,
        steps: VecDeque<Step>,
        withdrawal: bool,
        task: String,
        on_contact: Option<ContactPlan>,
    ) {
        self.engine_orders += 1;
        let order = Order {
            id: format!("{id}-{kind}-{}", self.engine_orders),
            unit: id.to_string(),
            action: Action::Hold,
            purpose: task.clone(),
            on_arrival: OnArrival::Hold,
            on_contact,
            withdrawal,
        };
        let total: u32 = steps.iter().map(Step::minutes).sum();
        let now = self.now;
        let unit = self.units.get_mut(id).expect("unit");
        let side = unit.side;
        let replaces = unit.order.as_ref().map(|a| a.order.id.clone());
        let order_id = order.id.clone();
        unit.order = Some(ActiveOrder::new(order, steps));
        self.log(
            Visibility::Side(side),
            Event::OrderAccepted {
                order: order_id,
                unit: id.to_string(),
                task,
                done_at: Some(clock::format(now.plus_minutes(total))),
                timing: Some(format!("{total} min")),
                replaces,
                waits_for_contact: false,
            },
        );
        self.start_step(id);
    }

    // --- Control and the end of the day ---------------------------------

    fn update_control(&mut self) {
        let current = control::town_control(&self.map, &self.units);
        let previous = self.control.replace(current.clone());
        let mut changes = Vec::new();
        for (i, (name, state)) in current.pairs.iter().enumerate() {
            let before = previous.as_ref().map(|p| p.pairs[i].1);
            if before != Some(*state) {
                let sectors = self.map.control_pairs[i].sectors.join(" and ");
                changes.push((format!("{name} ({sectors})"), *state));
            }
        }
        if previous.as_ref().map(|p| p.town) != Some(current.town) {
            changes.push((format!("The town of {}", self.map.name), current.town));
        }
        for (area, state) in changes {
            self.log(Visibility::Public, Event::ControlChanged { area, state });
        }
        // Immediate victory: the enemy can no longer field a company, and
        // this side controls the town.
        for side in Side::BOTH {
            if current.town == ControlState::Controlled(side) && self.unable_to_field(side.other())
            {
                self.finish(true);
                return;
            }
        }
    }

    /// Every one of the side's units is broken or has formally withdrawn.
    fn unable_to_field(&self, side: Side) -> bool {
        self.units
            .values()
            .filter(|u| u.side == side)
            .all(|u| u.withdrawn || u.strength == Strength::Broken)
    }

    fn finish(&mut self, early: bool) {
        let open: Vec<ContactId> = self.contacts.keys().copied().collect();
        for contact in open {
            self.log(Visibility::Public, Event::Unresolved { contact });
        }
        let town = control::town_control(&self.map, &self.units).town;
        let (result, text) = match town {
            ControlState::Controlled(side) if early => (
                GameResult::Win(side),
                format!(
                    "{side} wins at once: the enemy can no longer field its company and {side} controls the town"
                ),
            ),
            ControlState::Controlled(side) => (
                GameResult::Win(side),
                format!("{side} wins the primary objective"),
            ),
            ControlState::Contested => (
                GameResult::Draw,
                "The primary objective is a draw".to_string(),
            ),
            ControlState::Uncontrolled => (
                GameResult::NoWinner,
                "Neither side wins the primary objective".to_string(),
            ),
        };
        let stronger_position = (town == ControlState::Contested).then(|| self.stronger_position());
        self.log(
            Visibility::Public,
            Event::ScenarioEnded {
                result: text,
                town,
                narrative: stronger_position.clone(),
            },
        );
        self.outcome = Some(Outcome {
            ended_at: self.now,
            early,
            town,
            result,
            stronger_position,
            stats: self.stats,
        });
        self.queue.clear();
    }

    /// The non-authoritative narrative for a contested town: which side
    /// holds more of the four central sectors, then more strength there.
    fn stronger_position(&self) -> String {
        let central = self.map.control_sectors();
        let measure = |side: Side| {
            let here: Vec<&Unit> = self
                .units
                .values()
                .filter(|u| u.side == side && u.is_eligible() && central.contains(&u.sector))
                .collect();
            let sectors: std::collections::BTreeSet<&str> =
                here.iter().map(|u| u.sector.as_str()).collect();
            let points: u32 = here
                .iter()
                .map(|u| self.judgment.strength_points(u.strength))
                .sum();
            (sectors.len(), points)
        };
        let (n, r) = (measure(Side::Nato), measure(Side::Russia));
        let lead = match n.cmp(&r) {
            std::cmp::Ordering::Greater => Some(Side::Nato),
            std::cmp::Ordering::Less => Some(Side::Russia),
            std::cmp::Ordering::Equal => None,
        };
        match lead {
            Some(side) => format!(
                "Narrative only, not a win: {side} has the stronger position (NATO in {} central sectors with {} strength points, Russia in {} with {}).",
                n.0, n.1, r.0, r.1
            ),
            None => "Narrative only: neither side has the stronger position.".to_string(),
        }
    }
}

fn step_posture(step: &Step, withdrawal: bool) -> Posture {
    match step {
        Step::Leg { .. } | Step::Busy { .. } if withdrawal => Posture::Withdrawing,
        Step::Leg { .. } => Posture::Moving,
        Step::Busy { .. } => Posture::Reorganizing,
        Step::Prepare { .. } | Step::Observe { .. } => Posture::Holding,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::orders::Response;
    use crate::testutil::{scenario, small_scenario};

    #[test]
    fn a_move_takes_its_movement_aid_time() {
        let mut world = World::from_scenario(
            small_scenario(
                r#"
[[orders]]
at = "08:00"
unit = "N1"
action = "move"
to = "C2"
"#,
            ),
            None,
        );
        world.advance_to(clock::parse("08:29").unwrap());
        assert_eq!(
            world.unit("N1").unwrap().sector,
            "B2",
            "no halfway positions"
        );
        world.advance_to(clock::parse("08:30").unwrap());
        assert_eq!(world.unit("N1").unwrap().sector, "C2");
    }

    #[test]
    fn a_new_order_replaces_the_old_one() {
        let mut world = World::from_scenario(
            small_scenario(
                r#"
[[orders]]
at = "08:00"
unit = "N1"
action = "move"
to = "C2"

[[orders]]
at = "08:20"
unit = "N1"
action = "move"
to = "B1"
"#,
            ),
            None,
        );
        world.advance_to(clock::parse("08:50").unwrap());
        assert_eq!(world.unit("N1").unwrap().sector, "B1");
    }

    #[test]
    fn contact_pauses_the_order_and_the_deadline_brings_a_default() {
        // R1 waits in D2 (built-up, unseen). N1 walks in from C2 without
        // knowing: close contact, and neither side has an instruction, so
        // the first exchange waits for the 15-minute deadline.
        let mut world = World::from_scenario(
            small_scenario(
                r#"
[[orders]]
at = "08:00"
unit = "R1"
action = "move"
to = "D2"

[[orders]]
at = "09:05"
unit = "N1"
action = "move"
to = "D2"
route = ["C2", "D2"]
"#,
            ),
            None,
        );
        world.advance_to(clock::parse("10:35").unwrap());
        assert_eq!(world.unit("N1").unwrap().sector, "D2");
        assert!(world.unit("N1").unwrap().contact.is_some());
        let opened = world
            .events()
            .iter()
            .find(|l| matches!(l.event, Event::ContactOpened { .. }))
            .unwrap();
        assert_eq!(opened.time, "D1 10:35");
        world.advance_to(clock::parse("10:50").unwrap());
        let chosen: Vec<&Logged> = world
            .events()
            .iter()
            .filter(|l| matches!(l.event, Event::ResponseChosen { .. }))
            .collect();
        assert_eq!(chosen.len(), 2);
        assert!(chosen.iter().all(|l| l.time == "D1 10:50"));
        assert!(matches!(
            chosen[0].event,
            Event::ResponseChosen {
                response: Response::Hold,
                ..
            }
        ));
    }

    #[test]
    fn standing_instructions_answer_at_once() {
        let mut world = World::from_scenario(
            small_scenario(
                r#"
[[orders]]
at = "08:00"
unit = "R1"
action = "move"
to = "D2"
on_contact = { response = "hold" }

[[orders]]
at = "09:05"
unit = "N1"
action = "move"
to = "D2"
route = ["C2", "D2"]
on_contact = { response = "attack" }
"#,
            ),
            None,
        );
        world.advance_to(clock::parse("10:35").unwrap());
        assert!(
            world
                .events()
                .iter()
                .any(|l| matches!(l.event, Event::ExchangeRolled { number: 1, .. }))
        );
    }

    #[test]
    fn setting_off_toward_a_reported_enemy_is_a_contact() {
        // R1 waits in open E1. N1 reaches D1 and sees it there; when N1
        // sets off into E1, its side has a report of the enemy, so contact
        // opens before N1 arrives (J1, trigger 2).
        let mut world = World::from_scenario(
            small_scenario(
                r#"
[[orders]]
at = "08:00"
unit = "R1"
action = "move"
to = "E1"
on_contact = { response = "hold" }

[[orders]]
at = "08:00"
unit = "N1"
action = "move"
to = "D1"
route = ["B1", "C1", "D1"]

[[orders]]
at = "10:30"
unit = "N1"
action = "move"
to = "E1"
on_contact = { response = "probe" }
"#,
            ),
            None,
        );
        world.advance_to(clock::parse("10:30").unwrap());
        let opened = world
            .events()
            .iter()
            .find_map(|l| match &l.event {
                Event::ContactOpened {
                    trigger,
                    sectors,
                    window,
                    ..
                } => Some((l.time.clone(), trigger.clone(), sectors.clone(), *window)),
                _ => None,
            })
            .expect("a contact opened");
        assert_eq!(opened.0, "D1 10:30");
        assert!(opened.1.contains("moving into E1"), "{}", opened.1);
        assert_eq!(opened.2, ["D1", "E1"]);
        assert_eq!(opened.3, 30, "routine contact");
        assert_eq!(world.unit("N1").unwrap().sector, "D1");
        // The probe replaces the move: N1 stays in D1 and the contact ends.
        world.advance_to(clock::parse("10:31").unwrap());
        assert_eq!(world.unit("N1").unwrap().sector, "D1");
        assert!(world.contacts().next().is_none());
    }

    #[test]
    fn a_unit_at_its_limit_withdraws_to_its_named_sector() {
        let mut world = World::from_scenario(
            scenario(
                r#"
[[units]]
id = "N1"
name = "1st Echelon"
side = "nato"
sector = "B2"
strength = "depleted"

[[units]]
id = "R1"
name = "1st Echelon"
side = "russia"
sector = "E2"

[[orders]]
at = "08:00"
unit = "N1"
action = "hold"
on_contact = { response = "hold", withdraw_at = "depleted", withdraw_to = "A2" }

[[orders]]
at = "08:00"
unit = "R1"
action = "move"
to = "B2"
route = ["D2", "C2", "B2"]
on_contact = { response = "attack" }
"#,
            ),
            None,
        );
        world.run();
        let chosen = world
            .events()
            .iter()
            .find_map(|l| match &l.event {
                Event::ResponseChosen {
                    unit,
                    response,
                    source,
                    ..
                } if unit == "N1" => Some((*response, source.clone())),
                _ => None,
            })
            .expect("N1 answered the contact");
        assert_eq!(chosen.0, Response::Withdraw);
        assert!(chosen.1.contains("withdraw once depleted"), "{}", chosen.1);
        let n1 = world.unit("N1").unwrap();
        assert!(
            n1.sector == "A2" || n1.strength == Strength::Broken,
            "N1 either withdrew to A2 or failed and broke: {} {:?}",
            n1.sector,
            n1.strength
        );
    }

    #[test]
    fn side_views_never_name_enemy_units() {
        let mut world = World::from_scenario(
            small_scenario(
                r#"
[[orders]]
at = "08:00"
unit = "R1"
action = "move"
to = "D2"
on_contact = { response = "hold" }

[[orders]]
at = "08:00"
unit = "N1"
action = "move"
to = "D2"
route = ["C2", "D2"]
on_contact = { response = "attack", withdraw_at = "depleted" }
"#,
            ),
            None,
        );
        world.run();
        for (side, enemy) in [(Side::Nato, "R1"), (Side::Russia, "N1")] {
            for entry in world.view(Some(side)) {
                let json = serde_json::to_string(&entry).unwrap();
                assert!(
                    !json.contains(&format!("\"{enemy}\"")),
                    "{side} saw {enemy}: {json}"
                );
                assert!(
                    !entry.text.contains(enemy),
                    "{side} saw {enemy}: {}",
                    entry.text
                );
            }
        }
    }
}
