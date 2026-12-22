// SPDX-License-Identifier: AGPL-3.0-or-later
//! Units on a terrain map: the orders that move them, what they see of
//! each other, contact, and the event log.
//!
//! A moving unit keeps its route and the moment it set off, so where it
//! is can be worked out at any second without ticking through the time in
//! between. The engine wakes only when something happens: an order
//! arrives, the weather or the light changes, a unit reaches a river
//! crossing or arrives, an exchange is due, a resting unit recovers a
//! step ([`super::recovery`]), the scenario ends; and, while anything
//! moves or a side has an enemy in view, every [`LOOK_EVERY_S`] seconds,
//! to see who sees whom.
//!
//! Units look only on the beat: every [`LOOK_EVERY_S`] seconds from the
//! scenario's start. On the first beat after anything happens, the engine
//! settles: each unit looks at every enemy unit ([`super::sight`]), each
//! side's picture takes in what its units see ([`super::picture`]),
//! contacts open, grow or end ([`super::contact`]), and who holds each
//! objective is worked out ([`super::control`]). So nothing a side learns
//! by looking, or from its contacts, comes at a second between beats,
//! where it could hint at the moment of an enemy event the side did not
//! see. A scenario with `contact = false` skips all of that: its units
//! pass each other unseen.
//!
//! **Interpretations**, listed for review in `crates/README.md`:
//!
//! - A new order for a moving unit stops it where it is, and the new
//!   order starts from there at once. A new order for a unit in contact
//!   waits for the contact to end; its instruction for contact applies at
//!   once. An order to hold for a unit standing in its contact needs no
//!   waiting.
//! - A unit standing still out of contact holds, observes or reorganizes,
//!   as its last order to stand said; a move ends in holding. It keeps
//!   doing so through a contact: once the contact ends, it goes back to
//!   it, even where it fell back to. Observing and reorganizing change how
//!   far it sees (S12) only while its posture says so, which in a contact
//!   lasts until its first exchange.
//! - An order given while the world runs ([`World::give`]) reaches the
//!   unit the second it is given, after everything else due that second,
//!   and units look on the next beat. It takes no time to travel down a
//!   chain of command yet.
//! - The weather and the dark when an order starts hold for the whole
//!   move, as with the movement aid in the sector rules. A move a contact
//!   paused keeps its route and its pace when it resumes.
//! - Units look on a beat of 10 seconds from the scenario's start: on
//!   every beat while anything moves, any side has an enemy in view or a
//!   contact is open, and otherwise on the first beat after anything
//!   happens. An exchange is due only on a beat. Enemy units a side first
//!   learns of at the same moment get their labels, and their reports,
//!   in an order of the side's own, drawn from the seed, never in the
//!   scenario's order of the units. Contacts that open at the same moment
//!   are numbered in an order drawn from the seed too.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use olive_drab_terrain::Point;
use olive_drab_terrain::query::distance_m;

use super::contact::Contact;
use super::control::Control;
use super::light::Light;
pub use super::log::{ContactId, Entry, Event, NextLight};
use super::picture::Picture;
use super::preview::Plan;
use super::recovery::Rest;
use super::resume::{Interrupted, Verdict};
use super::route::{Description, Mover, Route, distance, duration};
use super::scenario::{
    Action, ActionKind, AfterContact, ContactRules, OnContact, Order, OrderText, Scenario,
    short_ref,
};
use super::sight::{Glance, Motion, line_of_sight, size_up};
use super::stats::UnitType;
use crate::Error;
use crate::clock::{self, Time};
use crate::dice::{Dice, mix};
use crate::events::Visibility;
use crate::judgment::Sight;
use crate::orders::Response;
use crate::rules::ConditionKind;
use crate::units::{Posture, Preparation, Readiness, Side, Strength, UnitId};
use olive_drab_terrain::query::Obstacle;

/// The beat units look on, in seconds from the scenario's start: on every
/// beat while anything moves or a side has an enemy in view, and on the
/// first beat after anything else happens.
pub const LOOK_EVERY_S: u32 = 10;

/// A unit on a terrain map.
#[derive(Clone, Debug)]
pub struct Unit {
    pub id: UnitId,
    pub name: String,
    pub side: Side,
    /// Its unit type in the stats, such as `infantry`.
    pub kind: String,
    /// Where it stood when the scenario started.
    pub start: Point,
    /// Where it stands while it is not moving.
    pub at: Point,
    /// Every move it has made, in order. A move stopped by a new order or
    /// a contact, or still going when the scenario ended, is cut where it
    /// stopped.
    pub legs: Vec<Leg>,
    /// The token of the move it is making now, the last leg.
    pub(super) moving: Option<u64>,
    pub strength: Strength,
    pub readiness: Readiness,
    pub preparation: Preparation,
    pub posture: Posture,
    /// The contact it is in.
    pub contact: Option<ContactId>,
    /// Its standing instruction for contact, from its last order.
    pub on_contact: Option<OnContact>,
    /// What becomes of a move of its that a contact pauses, from its last
    /// order. Without it, the engine decides ([`super::resume`]).
    pub after_contact: Option<AfterContact>,
    /// Its response in the last exchange of its current contact.
    pub(super) last_response: Option<Response>,
    /// An order waiting for its contact to end.
    pub(super) waiting: Option<Waiting>,
    /// What became of its last order that a contact held up, until its next
    /// order, or until the move that went on is done.
    pub interrupted: Option<Interrupted>,
    /// Seconds the waiting order owes before it starts: time costs (J4).
    pub(super) owed_s: u32,
    /// The scheduled start of the waiting order, while only the time it
    /// owes holds it up.
    pub(super) start_due: Option<Start>,
    /// True while it gives ground or withdraws out of a contact: that
    /// move is the contact's own, so no contact pauses it.
    pub(super) falling_back: bool,
    /// When it comes onto the map, while it has not yet.
    pub arrives: Option<Time>,
    /// When and how it left the map, once it has: a formal withdrawal.
    pub left: Option<Departure>,
    /// The order taking it off the map, and the way it leaves by, while
    /// it carries the order out.
    pub(super) leaving: Option<(String, String)>,
    /// What it does while it stands still out of contact.
    pub stance: Stance,
    /// Its rest out of contact, while it recovers (S13).
    pub(super) rest: Option<Rest>,
}

/// What a unit does while it stands still out of contact: hold, observe
/// or reorganize, as its last order said. A move or an order to leave
/// ends in holding.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Stance {
    #[default]
    Hold,
    Observe,
    Reorganize,
}

impl Stance {
    /// The posture of a unit standing still out of contact in this
    /// stance.
    pub fn posture(self) -> Posture {
        match self {
            Stance::Hold => Posture::Holding,
            Stance::Observe => Posture::Observing,
            Stance::Reorganize => Posture::Reorganizing,
        }
    }

    /// The stance an order leaves a unit in once it is carried out.
    pub(super) fn of(action: &Action) -> Stance {
        match action {
            Action::Observe => Stance::Observe,
            Action::Reorganize => Stance::Reorganize,
            Action::Hold | Action::Move { .. } | Action::Leave { .. } => Stance::Hold,
            Action::Instruct => unreachable!("new instructions leave a unit's stance alone"),
        }
    }
}

/// A unit's formal withdrawal from the scenario (C3): it left the map by
/// one of its side's ways, on an order to leave by it.
#[derive(Clone, Debug, PartialEq)]
pub struct Departure {
    pub at: Time,
    /// The way it left by, such as `road 653 west, toward Suwałki`.
    pub way: String,
    /// The order it left on.
    pub order: String,
}

/// A scheduled start of a waiting order: its token, and when it is due.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Start {
    pub(super) token: u64,
    pub(super) due: Time,
}

/// An order waiting for a unit's contact to end.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Waiting {
    /// A move a contact paused: the rest of its route and, once the
    /// contact has ended and only the time it cost holds the move up, why
    /// it goes on.
    Paused {
        order: String,
        rest: Route,
        verdict: Option<Verdict>,
    },
    /// An order that arrived during the contact.
    Pending(Order),
}

impl Waiting {
    pub(super) fn order_id(&self) -> &str {
        match self {
            Waiting::Paused { order, .. } => order,
            Waiting::Pending(order) => &order.id,
        }
    }
}

/// One move: a route followed from a set moment.
#[derive(Clone, Debug, PartialEq)]
pub struct Leg {
    /// The order it carries out.
    pub order: String,
    /// When the unit set off.
    pub start: Time,
    /// The route as far as the unit went: cut where it stopped, if it
    /// stopped early.
    pub route: Route,
    /// The whole route, as planned when the unit set off.
    pub planned: Route,
}

impl Leg {
    /// Where the unit is at `t`.
    pub fn position(&self, t: Time) -> Point {
        self.route.position(f64::from(t.seconds_since(self.start)))
    }

    /// The second the move ends.
    pub fn end(&self) -> Time {
        self.start.plus_seconds(self.route.seconds().ceil() as u32)
    }
}

impl Unit {
    pub fn is_moving(&self) -> bool {
        self.moving.is_some()
    }

    /// Whether it is on the map now: it has arrived and has not left.
    pub fn on_map(&self) -> bool {
        self.arrives.is_none() && self.left.is_none()
    }

    /// Whether it is on the move at `t`.
    pub fn is_moving_at(&self, t: Time) -> bool {
        self.current()
            .is_some_and(|leg| leg.start <= t && t < leg.end())
    }

    /// Where the unit is at `t`, for any `t` from the start of its current
    /// move on.
    pub fn position(&self, t: Time) -> Point {
        match (self.moving, self.legs.last()) {
            (Some(_), Some(leg)) => leg.position(t),
            _ => self.at,
        }
    }

    /// The move it is making now.
    pub fn current(&self) -> Option<&Leg> {
        self.moving.and(self.legs.last())
    }

    /// Metres moved from the start up to `t`.
    pub fn moved_m(&self, t: Time) -> f64 {
        self.legs
            .iter()
            .filter(|leg| leg.start <= t)
            .map(|leg| {
                leg.route
                    .until(f64::from(t.seconds_since(leg.start)))
                    .length_m()
            })
            .sum()
    }

    /// The ground it has covered up to `t`, for any `t` from the start of
    /// its current move on: where it started, then each point where its way
    /// starts or bends.
    pub(super) fn came(&self, t: Time) -> Vec<Point> {
        let mut path = vec![self.start];
        for leg in self.legs.iter().filter(|leg| leg.start <= t) {
            let done = leg.route.until(f64::from(t.seconds_since(leg.start)));
            path.extend(done.points);
        }
        path
    }

    /// The unit's track, for the replay: each point where it starts,
    /// bends or changes speed, and the moment it gets there, in seconds
    /// since 00:00 on Day 1. It starts at `start`, where the unit stood
    /// when the scenario started.
    pub fn track(&self, start: Time) -> Vec<(f64, Point)> {
        let mut track = vec![(f64::from(start.seconds()), self.start)];
        for leg in &self.legs {
            let t0 = f64::from(leg.start.seconds());
            for (p, t) in leg.route.points.iter().zip(&leg.route.times) {
                track.push((t0 + t, *p));
            }
        }
        track
    }

    /// Where the unit stands now in the contact procedure: strength,
    /// readiness, preparation, posture and the contact it is in. The
    /// record of states keeps one entry each time this changes.
    fn state(&self) -> (Strength, Readiness, Preparation, Posture, Option<ContactId>) {
        (
            self.strength,
            self.readiness,
            self.preparation,
            self.posture,
            self.contact,
        )
    }
}

/// Who saw whom, from when until when: one span for each level of sight
/// one unit had of one enemy unit. For the replay.
#[derive(Clone, Debug, PartialEq)]
pub struct SightSpan {
    pub watcher: UnitId,
    pub target: UnitId,
    pub sight: Sight,
    pub from: Time,
    /// `None` while it lasts.
    pub until: Option<Time>,
}

/// A unit's state from a moment on. For the replay.
#[derive(Clone, Debug, PartialEq)]
pub struct StateChange {
    pub at: Time,
    pub unit: UnitId,
    pub strength: Strength,
    pub readiness: Readiness,
    pub preparation: Preparation,
    pub posture: Posture,
    pub contact: Option<ContactId>,
}

#[derive(Clone, Debug)]
pub(super) enum Wake {
    End,
    Condition {
        kind: ConditionKind,
        starts: bool,
    },
    /// The light changes: the scenario's light change of this number.
    Light(usize),
    Script(usize),
    /// A unit comes onto the map.
    Enter(usize),
    Crossing {
        unit: usize,
        token: u64,
        crossing: String,
    },
    Arrive {
        unit: usize,
        token: u64,
    },
    /// Units look around.
    Look,
    /// A contact's exchange is due.
    Exchange {
        contact: ContactId,
        number: u32,
    },
    /// A waiting order has paid its time cost and may start.
    Start {
        unit: usize,
        token: u64,
    },
    /// A resting unit's next step of recovery is due.
    Recover {
        unit: usize,
        token: u64,
    },
}

/// A scenario on a terrain map, running.
pub struct World {
    /// Shared with the previews of orders worked out beside the world
    /// ([`super::preview`]). Nothing changes it.
    pub(super) scenario: Arc<Scenario>,
    pub(super) now: Time,
    pub(super) units: Vec<Unit>,
    pub(super) queue: BTreeMap<(Time, u64), Wake>,
    queue_seq: u64,
    next_token: u64,
    log: Vec<Entry>,
    ended: bool,
    pub(super) dice: Dice,
    /// Each side's picture of the enemy.
    pub(super) sides: BTreeMap<Side, Picture>,
    /// Every contact, open or ended.
    pub(super) contacts: BTreeMap<ContactId, Contact>,
    pub(super) next_contact: ContactId,
    pub(super) engine_orders: u32,
    /// What each unit saw of each enemy unit at the last look, keyed by
    /// (watcher, target): only the glances that saw something.
    pub(super) glances: BTreeMap<(usize, usize), Glance>,
    /// The last line of sight between each pair of units, keyed by
    /// (watcher, target): where each stood, and what blocked the view.
    /// Reused while neither moves.
    lines: BTreeMap<(usize, usize), Line>,
    /// Exchanges due, each with the moment it was due: run on the beat,
    /// once units have looked.
    due: Vec<(ContactId, u32, Time)>,
    spans: Vec<SightSpan>,
    open_spans: BTreeMap<(usize, usize), usize>,
    pub(super) look_due: Option<Time>,
    states: Vec<StateChange>,
    /// The objectives and protected sites, and who holds what.
    pub(super) control: Control,
    /// The name of every order so far, scripted, given while the world
    /// runs or the engine's own: no two orders share one.
    pub(super) order_ids: BTreeSet<String>,
    /// For each side, the enemy units in the order its picture takes them
    /// in when it learns of several at the same moment: fixed by the seed,
    /// so that it says nothing of the scenario's order of the units.
    secret_order: BTreeMap<Side, Vec<usize>>,
}

/// A line of sight as last worked out: where the watcher and the target
/// stood, and what blocked the view and where, if anything did.
type Line = (Point, Point, Option<(Obstacle, Point)>);

/// The enemy units of `side`, in an order of the side's own: shuffled by
/// a hash of the seed, the side and each unit's place in the scenario.
/// Never by the units' names, which the side must not learn either.
fn secret_order(seed: u64, side: Side, units: &[Unit]) -> Vec<usize> {
    let salt: u64 = match side {
        Side::Nato => 0x4e41_544f,
        Side::Russia => 0x5255_5353,
    };
    let key = |u: usize| mix(mix(mix(seed) ^ salt) ^ u as u64);
    let mut order: Vec<usize> = (0..units.len())
        .filter(|&u| units[u].side != side)
        .collect();
    order.sort_by_key(|&u| key(u));
    order
}

impl World {
    /// Sets up a scenario: places the units and schedules the script.
    pub fn from_scenario(scenario: Scenario) -> World {
        let units: Vec<Unit> = scenario
            .units
            .iter()
            .map(|u| Unit {
                id: u.id.clone(),
                name: u.name.clone(),
                side: u.side,
                kind: u.kind.clone(),
                start: u.at,
                at: u.at,
                legs: Vec::new(),
                moving: None,
                strength: Strength::Fresh,
                readiness: Readiness::Steady,
                preparation: Preparation::Unprepared,
                posture: Posture::Holding,
                contact: None,
                on_contact: None,
                after_contact: None,
                last_response: None,
                waiting: None,
                interrupted: None,
                owed_s: 0,
                start_due: None,
                falling_back: false,
                arrives: u.arrives,
                left: None,
                leaving: None,
                stance: Stance::Hold,
                rest: None,
            })
            .collect();
        let control = Control::new(&scenario.terrain);
        let order_ids = scenario.orders.iter().map(|o| o.order.id.clone()).collect();
        let secret_order = Side::BOTH
            .map(|side| (side, secret_order(scenario.seed, side, &units)))
            .into();
        let mut world = World {
            now: scenario.start,
            units,
            queue: BTreeMap::new(),
            queue_seq: 0,
            next_token: 0,
            log: Vec::new(),
            ended: false,
            dice: Dice::new(scenario.seed),
            sides: Side::BOTH.map(|s| (s, Picture::default())).into(),
            contacts: BTreeMap::new(),
            next_contact: 1,
            engine_orders: 0,
            glances: BTreeMap::new(),
            lines: BTreeMap::new(),
            due: Vec::new(),
            spans: Vec::new(),
            open_spans: BTreeMap::new(),
            look_due: None,
            states: Vec::new(),
            control,
            order_ids,
            secret_order,
            scenario: Arc::new(scenario),
        };

        // The end comes first at its moment, then the weather and the
        // light, then units coming onto the map, then orders.
        let (start, end) = (world.scenario.start, world.scenario.end);
        world.schedule(end, Wake::End);
        for c in world.scenario.conditions.clone() {
            if c.until > start && c.from < end {
                world.schedule(
                    c.from.max(start),
                    Wake::Condition {
                        kind: c.kind,
                        starts: true,
                    },
                );
                if c.until < end {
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
        for i in 1..world.scenario.light.len() {
            world.schedule(world.scenario.light[i].at, Wake::Light(i));
        }
        for unit in 0..world.units.len() {
            if let Some(at) = world.units[unit].arrives {
                world.schedule(at, Wake::Enter(unit));
            }
        }
        for i in 0..world.scenario.orders.len() {
            world.schedule(world.scenario.orders[i].at, Wake::Script(i));
        }

        world.log(
            Visibility::Public,
            Event::ScenarioStarted {
                name: world.scenario.name.clone(),
                map: world.scenario.terrain.manifest.name.clone(),
                ends: clock::format(end),
            },
        );
        if world.scenario.contact.is_some() {
            let seed = world.scenario.seed;
            world.log(Visibility::Master, Event::DiceSeed { seed });
        }
        if let Some(calendar) = world.scenario.calendar {
            let event = Event::Calendar {
                date: calendar.date_text(),
                utc_offset: calendar.offset_text(),
                light: world.scenario.light_at(start),
                next: world.next_light(0),
            };
            world.log(Visibility::Public, event);
        }
        for side in Side::BOTH {
            let units = world
                .units
                .iter()
                .filter(|u| u.side == side)
                .map(|u| match u.arrives {
                    None => format!("{} at {}", u.id, world.grid(u.at)),
                    Some(t) => format!(
                        "{} coming onto the map at {} at {}",
                        u.id,
                        world.grid(u.at),
                        clock::format(t)
                    ),
                })
                .collect();
            let ways = world.scenario.ways[&side]
                .iter()
                .map(|w| world.way_text(w))
                .collect();
            let briefing = Event::SideBriefed {
                side,
                name: world.scenario.sides[&side].clone(),
                units,
                ways,
            };
            world.log(Visibility::Side(side), briefing);
        }
        world.brief_objectives();
        // Units first look once everything due at the start has happened,
        // so that instructions given at the start count in a contact.
        world.look_due = Some(start);
        world.schedule(start, Wake::Look);
        world
    }

    /// Runs the scenario to its end.
    pub fn run(&mut self) {
        self.advance_to(self.scenario.end);
    }

    /// Processes everything scheduled up to and including the moment `t`.
    ///
    /// Everything due at one second happens together. On the beat, the
    /// engine then settles: units look, and contacts open, grow or end.
    /// Between beats, all that waits for the next beat.
    pub fn advance_to(&mut self, t: Time) {
        while !self.ended {
            let Some((&(at, _), _)) = self.queue.first_key_value() else {
                break;
            };
            if at > t {
                break;
            }
            self.now = at;
            while !self.ended
                && let Some((&(next, _), _)) = self.queue.first_key_value()
                && next == at
            {
                let (_, wake) = self.queue.pop_first().expect("checked above");
                self.handle(wake);
            }
            if !self.ended {
                self.settle();
            }
        }
        if !self.ended && t > self.now {
            self.now = t.min(self.scenario.end);
        }
    }

    /// Gives an order now, from one side's commander, while the world
    /// runs: checks it and carries it out at once, as if it arrived this
    /// second, after everything else due this second. Units look on the
    /// next beat, so that nothing the enemy learns of the order comes
    /// before then. Returns the order's name.
    ///
    /// An order the engine cannot take is refused, and nothing changes:
    /// one for a unit the side does not have, for a unit not on the map,
    /// with a name already used, or with a mistake in it. An order the
    /// unit cannot carry out, such as a move to a place it cannot reach,
    /// is taken and comes back in the log, as a scripted order would.
    pub fn give(&mut self, side: Side, text: OrderText) -> crate::Result<String> {
        self.advance_to(self.now);
        let (_, order) = self.read(side, text)?;
        let id = order.id.clone();
        self.order_ids.insert(id.clone());
        self.order(order, false);
        self.look_on_next_beat();
        self.check_rest();
        self.record_states();
        Ok(id)
    }

    /// Checks an order from one side's commander, and reads it: the unit it
    /// is for, and the order under its name.
    pub(super) fn read(&self, side: Side, text: OrderText) -> crate::Result<(usize, Order)> {
        if self.ended {
            return Err(Error::new(format!(
                "the scenario ended at {}",
                clock::format(self.now)
            )));
        }
        let Some(unit) = self
            .units
            .iter()
            .position(|u| u.id == text.unit && u.side == side)
        else {
            return Err(Error::new(format!(
                "{side} has no unit called {}",
                text.unit
            )));
        };
        let u = &self.units[unit];
        if let Some(at) = u.arrives {
            return Err(Error::new(format!(
                "{} is not on the map yet: it comes onto it at {}",
                u.id,
                clock::format(at)
            )));
        }
        if let Some(gone) = &u.left {
            return Err(Error::new(format!(
                "{} left the map by {} at {}",
                u.id,
                gone.way,
                clock::format(gone.at)
            )));
        }
        let id = match &text.id {
            Some(id) if self.order_ids.contains(id) => {
                return Err(Error::new(format!("order name {id} is taken")));
            }
            Some(id) => id.clone(),
            None => (1..)
                .map(|n| format!("{}-{n}", text.unit))
                .find(|id| !self.order_ids.contains(id))
                .expect("some number is free"),
        };
        Ok((unit, self.scenario.read_order(text, id)?))
    }

    // --- Read access -------------------------------------------------

    pub fn scenario(&self) -> &Scenario {
        &self.scenario
    }

    pub fn name(&self) -> &str {
        &self.scenario.name
    }

    pub fn now(&self) -> Time {
        self.now
    }

    pub fn start(&self) -> Time {
        self.scenario.start
    }

    pub fn end(&self) -> Time {
        self.scenario.end
    }

    /// Whether the run is over: at the scenario's end, or earlier when a
    /// side could no longer field a force (C3).
    pub fn has_ended(&self) -> bool {
        self.ended
    }

    /// The dice's seed.
    pub fn seed(&self) -> u64 {
        self.scenario.seed
    }

    /// Whether units see and fight each other in this scenario.
    pub fn has_contact(&self) -> bool {
        self.scenario.contact.is_some()
    }

    pub fn units(&self) -> impl Iterator<Item = &Unit> {
        self.units.iter()
    }

    pub fn unit(&self, id: &str) -> Option<&Unit> {
        self.units.iter().find(|u| u.id == id)
    }

    /// A side's picture of the enemy.
    pub fn picture(&self, side: Side) -> &Picture {
        &self.sides[&side]
    }

    /// Every contact, open or ended, in order.
    pub fn contacts(&self) -> impl Iterator<Item = &Contact> {
        self.contacts.values()
    }

    /// Who saw whom, and when.
    pub fn sight_spans(&self) -> &[SightSpan] {
        &self.spans
    }

    /// Each unit's state after every change.
    pub fn states(&self) -> &[StateChange] {
        &self.states
    }

    /// A point's grid reference to 10 m, such as `FE 5374 9773`.
    pub fn grid(&self, p: Point) -> String {
        short_ref(&self.scenario.terrain, p)
    }

    /// The whole log: the master record.
    pub fn events(&self) -> &[Entry] {
        &self.log
    }

    /// The log as one side's commander sees it, or the whole master record
    /// for `None`, numbered 1, 2, 3 in its own view.
    pub fn view(&self, side: Option<Side>) -> Vec<Entry> {
        self.log
            .iter()
            .filter(|l| side.is_none_or(|s| l.to.shown_to(s)))
            .enumerate()
            .map(|(i, l)| Entry {
                seq: i as u64 + 1,
                ..l.clone()
            })
            .collect()
    }

    // --- The loop -----------------------------------------------------

    pub(super) fn schedule(&mut self, at: Time, wake: Wake) {
        self.queue.insert((at, self.queue_seq), wake);
        self.queue_seq += 1;
    }

    pub(super) fn new_token(&mut self) -> u64 {
        self.next_token += 1;
        self.next_token
    }

    pub(super) fn log(&mut self, to: Visibility, event: Event) {
        let text = event.describe();
        self.log.push(Entry {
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
            Wake::End => self.finish(),
            Wake::Condition { kind, starts } => {
                let event = if starts {
                    Event::ConditionStarted { condition: kind }
                } else {
                    Event::ConditionEnded { condition: kind }
                };
                self.log(Visibility::Public, event);
            }
            Wake::Light(i) => {
                let event = Event::LightChanged {
                    from: self.scenario.light[i - 1].light,
                    to: self.scenario.light[i].light,
                    next: self.next_light(i),
                };
                self.log(Visibility::Public, event);
            }
            Wake::Script(i) => {
                let order = self.scenario.orders[i].order.clone();
                self.order(order, false);
            }
            Wake::Enter(unit) => self.enter(unit),
            Wake::Crossing {
                unit,
                token,
                crossing,
            } => {
                if self.units[unit].moving == Some(token) {
                    let u = &self.units[unit];
                    let event = Event::Crossed {
                        unit: u.id.clone(),
                        order: u.legs.last().expect("moving").order.clone(),
                        crossing,
                        at: self.grid(u.position(self.now)),
                    };
                    self.log(Visibility::Side(u.side), event);
                }
            }
            Wake::Arrive { unit, token } => {
                if self.units[unit].moving == Some(token) {
                    self.arrive(unit);
                }
            }
            Wake::Look => self.look_due = None,
            Wake::Exchange { contact, number } => self.due.push((contact, number, self.now)),
            Wake::Start { unit, token } => {
                let u = &self.units[unit];
                if u.start_due.is_some_and(|s| s.token == token)
                    && u.contact.is_none()
                    && !u.falling_back
                {
                    self.units[unit].start_due = None;
                    self.start_waiting(unit);
                }
            }
            Wake::Recover { unit, token } => self.recover(unit, token),
        }
    }

    /// After each moment. On the beat: units look, contacts open or grow,
    /// exchanges due are resolved, units no longer engaged leave their
    /// contacts, and who holds each objective is worked out. Between
    /// beats, all that waits for the next beat. Then units standing still
    /// out of contact rest.
    fn settle(&mut self) {
        if self.scenario.contact.is_some() {
            if !self.on_beat(self.now) {
                self.look_on_next_beat();
            } else {
                self.look();
                self.check_contacts();
                for (contact, number, due) in std::mem::take(&mut self.due) {
                    self.run_exchange(contact, number, due);
                }
                self.check_disengagement();
                self.check_control();
                if self.ended {
                    return;
                }
                if self.needs_look() {
                    self.look_on_next_beat();
                }
            }
        }
        self.check_rest();
        self.record_states();
    }

    /// Whether `t` is on the beat: a whole number of [`LOOK_EVERY_S`]
    /// from the scenario's start.
    pub(super) fn on_beat(&self, t: Time) -> bool {
        t.seconds_since(self.scenario.start)
            .is_multiple_of(LOOK_EVERY_S)
    }

    /// The first beat after the moment `t`.
    pub(super) fn beat_after(&self, t: Time) -> Time {
        let since = t.seconds_since(self.scenario.start);
        t.plus_seconds(LOOK_EVERY_S - since % LOOK_EVERY_S)
    }

    /// Has units look on the first beat after now, unless a look is due
    /// already or the scenario ends first.
    fn look_on_next_beat(&mut self) {
        if self.scenario.contact.is_none() || self.look_due.is_some() {
            return;
        }
        let at = self.beat_after(self.now);
        if at < self.scenario.end {
            self.look_due = Some(at);
            self.schedule(at, Wake::Look);
        }
    }

    /// Puts enemy units of `side` in the side's own order: the order its
    /// picture takes them in when it learns of several at once.
    pub(super) fn in_secret_order(&self, side: Side, units: &mut [usize]) {
        let order = &self.secret_order[&side];
        units.sort_by_key(|u| order.iter().position(|o| o == u));
    }

    /// Whether units must keep looking: while a unit is on the move,
    /// while a side has an enemy in view, so that its reports say when
    /// the enemy was last seen, and while a contact is open, so that it
    /// ends when its lull has lasted.
    pub(super) fn needs_look(&self) -> bool {
        self.units.iter().any(|u| u.is_moving())
            || self
                .sides
                .values()
                .any(|p| p.entries().any(|(_, s)| s.in_view))
            || self.contacts.values().any(|c| c.is_open())
    }

    /// Records each unit's state where it has changed.
    fn record_states(&mut self) {
        for u in 0..self.units.len() {
            let unit = &self.units[u];
            let now = unit.state();
            let last = self
                .states
                .iter()
                .rev()
                .find(|s| s.unit == unit.id)
                .map(|s| (s.strength, s.readiness, s.preparation, s.posture, s.contact));
            if last != Some(now) {
                let (strength, readiness, preparation, posture, contact) = now;
                self.states.push(StateChange {
                    at: self.now,
                    unit: unit.id.clone(),
                    strength,
                    readiness,
                    preparation,
                    posture,
                    contact,
                });
            }
        }
    }

    /// The rules for contact. Only called where units see and fight.
    pub(super) fn rules(&self) -> &ContactRules {
        self.scenario
            .contact
            .as_ref()
            .expect("units see and fight in this scenario")
    }

    /// The weather now: the worst of all conditions in force and of the
    /// dark.
    pub(super) fn weather(&self) -> super::stats::Weather {
        let now = self.now;
        let stats = &self.scenario.stats;
        stats
            .weather_of(
                self.scenario
                    .conditions
                    .iter()
                    .filter(|c| c.active_at(now))
                    .map(|c| c.kind),
            )
            .worst(stats.light_weather(self.light()))
    }

    /// The light now: always day in a scenario without a calendar.
    pub fn light(&self) -> Light {
        self.scenario.light_at(self.now)
    }

    /// The change of the light after the scenario's change number `i`,
    /// if one comes before the end.
    fn next_light(&self, i: usize) -> Option<NextLight> {
        self.scenario.light.get(i + 1).map(|c| NextLight {
            light: c.light,
            at: clock::format(c.at),
        })
    }

    pub(super) fn unit_type(&self, unit: usize) -> &UnitType {
        self.scenario
            .stats
            .unit_type(&self.units[unit].kind)
            .expect("the scenario checked the unit type")
    }

    // --- Sight ---------------------------------------------------------

    /// Every unit looks at every enemy unit, and each side takes in what
    /// its units see.
    fn look(&mut self) {
        let now = self.now;
        let weather = self.weather();
        let n = self.units.len();
        let places: Vec<Point> = self.units.iter().map(|u| u.position(now)).collect();
        let moving: Vec<bool> = self.units.iter().map(|u| u.is_moving_at(now)).collect();
        let mut glances = BTreeMap::new();
        let mut lines = std::mem::take(&mut self.lines);
        {
            let s = &self.scenario;
            for w in 0..n {
                for t in 0..n {
                    let (uw, ut) = (&self.units[w], &self.units[t]);
                    if uw.side == ut.side || !uw.on_map() || !ut.on_map() {
                        continue;
                    }
                    let motion = if moving[t] {
                        Motion::Moving
                    } else if uw.contact.is_some() && uw.contact == ut.contact {
                        Motion::Fighting
                    } else {
                        Motion::Still
                    };
                    let (kw, kt) = (self.unit_type(w), self.unit_type(t));
                    let (from, to) = (places[w], places[t]);
                    let watch = s.stats.watch.factor(uw.posture);
                    let mut g = size_up(
                        &s.terrain,
                        &s.stats.sight,
                        weather,
                        kw,
                        watch,
                        from,
                        kt,
                        to,
                        motion,
                    );
                    if !g.in_reach() {
                        continue;
                    }
                    let blocked = match lines.get(&(w, t)) {
                        Some(&(a, b, blocked)) if a == from && b == to => blocked,
                        _ => {
                            let blocked =
                                line_of_sight(&s.terrain, from, to, kw.eye_m, kt.height_m);
                            lines.insert((w, t), (from, to, blocked));
                            blocked
                        }
                    };
                    g.see(blocked);
                    if g.sees() {
                        glances.insert((w, t), g);
                    }
                }
            }
        }
        self.lines = lines;
        self.glances = glances;

        // Who saw whom, for the replay.
        for w in 0..n {
            for t in 0..n {
                if self.units[w].side == self.units[t].side {
                    continue;
                }
                let sight = self
                    .glances
                    .get(&(w, t))
                    .map_or(Sight::Nothing, |g| g.sight);
                let open = self.open_spans.get(&(w, t)).copied();
                if open.is_some_and(|i| self.spans[i].sight == sight) {
                    continue;
                }
                if let Some(i) = open {
                    self.spans[i].until = Some(now);
                    self.open_spans.remove(&(w, t));
                }
                if sight > Sight::Nothing {
                    self.open_spans.insert((w, t), self.spans.len());
                    self.spans.push(SightSpan {
                        watcher: self.units[w].id.clone(),
                        target: self.units[t].id.clone(),
                        sight,
                        from: now,
                        until: None,
                    });
                }
            }
        }

        // Each side's best sighting of each enemy unit: the surest, and
        // the nearest of equally sure ones. The side takes in the enemy
        // units in its own order, so that the labels of those it first
        // sees now, and the order of its reports, say nothing of the
        // scenario's order.
        for side in Side::BOTH {
            for k in 0..self.secret_order[&side].len() {
                let t = self.secret_order[&side][k];
                let best = (0..n)
                    .filter(|w| self.units[*w].side == side)
                    .filter_map(|w| self.glances.get(&(w, t)).map(|g| (w, g.clone())))
                    .min_by(|(_, a), (_, b)| {
                        b.sight
                            .cmp(&a.sight)
                            .then(a.distance_m.total_cmp(&b.distance_m))
                    });
                self.note_sighting(side, t, best);
            }
        }
    }

    // --- Moving ----------------------------------------------------------

    /// Ends a unit's move where its route ends.
    fn arrive(&mut self, unit: usize) {
        let u = &mut self.units[unit];
        let leg = u.legs.last().expect("a moving unit has a leg");
        let end = leg.route.end();
        let short = (!leg.route.reached).then(|| {
            let asked = *leg.route.asked.last().expect("a route goes somewhere");
            distance(distance_m(end, asked))
        });
        let order = leg.order.clone();
        u.interrupted.take_if(|i| i.order == order);
        u.at = end;
        u.moving = None;
        u.posture = u.stance.posture();
        let fell_back = std::mem::take(&mut u.falling_back);
        let leaves_by = u.leaving.take_if(|(o, _)| *o == order).map(|(_, way)| way);
        let (id, side) = (u.id.clone(), u.side);
        if let Some(way) = leaves_by
            && short.is_none()
            && u.contact.is_none()
        {
            self.leave_map(unit, order, way);
            return;
        }
        let event = Event::Arrived {
            unit: id,
            order,
            at: self.grid(end),
            short_by: short,
        };
        self.log(Visibility::Side(side), event);
        // Out of its contact on the way, it goes on now. Falling back
        // replaced any move the contact paused.
        if fell_back && self.units[unit].contact.is_none() {
            self.after_contact(unit, &[], false);
        }
    }

    /// Stops a unit where it is now. Returns the order it was carrying
    /// out, if it was moving.
    pub(super) fn stop(&mut self, unit: usize) -> Option<String> {
        let now = self.now;
        let u = &mut self.units[unit];
        u.moving?;
        let leg = u.legs.last_mut().expect("a moving unit has a leg");
        let here = leg.position(now);
        leg.route = leg.route.until(f64::from(now.seconds_since(leg.start)));
        u.at = here;
        u.moving = None;
        u.falling_back = false;
        if u.posture == Posture::Moving {
            u.posture = u.stance.posture();
        }
        Some(leg.order.clone())
    }

    /// A move that ends this very second ends before anything else
    /// happens to the unit.
    pub(super) fn arrive_if_due(&mut self, unit: usize) {
        if let Some(leg) = self.units[unit].current()
            && leg.end() <= self.now
        {
            self.arrive(unit);
        }
    }

    /// Pauses a unit's move for a contact: it stops where it is and keeps
    /// the rest of its route. A unit falling back keeps going.
    pub(super) fn pause(&mut self, unit: usize) {
        self.arrive_if_due(unit);
        let now = self.now;
        let u = &self.units[unit];
        if u.falling_back {
            return;
        }
        let Some(leg) = u.current() else {
            return;
        };
        let rest = leg.planned.after(f64::from(now.seconds_since(leg.start)));
        let order = self.stop(unit).expect("it was moving");
        let u = &mut self.units[unit];
        u.interrupted = None;
        u.waiting = Some(Waiting::Paused {
            order,
            rest,
            verdict: None,
        });
    }

    /// Starts the order waiting for a unit's contact to end, once any
    /// time it owes is paid.
    pub(super) fn start_waiting(&mut self, unit: usize) {
        if self.units[unit].waiting.is_none() {
            return;
        }
        let owed = std::mem::take(&mut self.units[unit].owed_s);
        if owed > 0 {
            let token = self.new_token();
            let due = self.now.plus_seconds(owed);
            self.units[unit].start_due = Some(Start { token, due });
            self.schedule(due, Wake::Start { unit, token });
            return;
        }
        match self.units[unit].waiting.take().expect("checked above") {
            Waiting::Paused {
                order,
                rest,
                verdict,
            } => {
                let verdict = verdict.expect("settled as the contact ended");
                self.resume(unit, order, rest, verdict);
            }
            Waiting::Pending(order) => self.order(order, true),
        }
    }

    /// Resumes a paused move along the rest of its route. `verdict` says
    /// why it goes on.
    fn resume(&mut self, unit: usize, order: String, rest: Route, verdict: Verdict) {
        if rest.length_m() < 1.0 {
            // Paused within a metre of its end, it is there. A unit on its
            // way off the map leaves it now, as on arriving.
            let leaves_by = self.units[unit].leaving.take_if(|(o, _)| *o == order);
            if let Some((_, way)) = leaves_by
                && rest.reached
            {
                self.leave_map(unit, order, way);
            }
            return;
        }
        let description = self.mover(unit).describe(&rest, &self.scenario.terrain);
        let leg = Leg {
            order: order.clone(),
            start: self.now,
            planned: rest.clone(),
            route: rest,
        };
        let leaves_by = self.units[unit]
            .leaving
            .as_ref()
            .filter(|(o, _)| *o == order)
            .map(|(_, way)| way.clone());
        let went_on = Interrupted {
            order: order.clone(),
            action: if leaves_by.is_some() {
                ActionKind::Leave
            } else {
                ActionKind::Move
            },
            to: Some(leg.route.end()),
            by: leaves_by.clone(),
            at: self.now,
            verdict: verdict.clone(),
        };
        let event = Event::OrderResumed {
            order,
            unit: self.units[unit].id.clone(),
            to: self.grid(leg.route.end()),
            distance_m: leg.route.length_m().round() as u32,
            takes: duration(leg.route.seconds()),
            arrives: clock::format(leg.end()),
            leaves_by,
            cause: verdict.cause,
            because: verdict.why,
        };
        self.log(Visibility::Side(self.units[unit].side), event);
        self.start_leg(unit, leg, &description);
        let u = &mut self.units[unit];
        u.interrupted = Some(went_on);
        u.posture = Posture::Moving;
        u.preparation = Preparation::Unprepared;
    }

    /// A unit type's way of moving in the weather of the moment.
    pub(super) fn mover(&self, unit: usize) -> Mover<'_> {
        let s = &self.scenario;
        Mover::new(&s.map, &s.stats, self.unit_type(unit), self.weather())
    }

    // --- Orders ----------------------------------------------------------

    /// Carries out an order now. `waited` is set for an order that waited
    /// for its unit's contact to end.
    fn order(&mut self, order: Order, waited: bool) {
        let unit = self
            .units
            .iter()
            .position(|u| u.id == order.unit)
            .expect("the scenario checked the unit");
        self.arrive_if_due(unit);
        let side = self.units[unit].side;
        if let Some(gone) = &self.units[unit].left {
            let event = Event::OrderReturned {
                order: order.id,
                unit: order.unit,
                reason: format!(
                    "it left the map by {} at {}",
                    gone.way,
                    clock::format(gone.at)
                ),
            };
            self.log(Visibility::Side(side), event);
            return;
        }
        // An order replaces the unit's last one, with its instructions, and
        // any order to leave the map. One that only gives new instructions
        // leaves the rest of the last one alone.
        self.units[unit].on_contact = order.on_contact.clone();
        self.units[unit].after_contact = order.after_contact;
        if order.action == Action::Instruct {
            self.instruct(unit, order);
            return;
        }
        self.units[unit].leaving = None;
        self.units[unit].interrupted = None;

        if self.units[unit].contact.is_some() || self.units[unit].falling_back {
            self.order_in_contact(unit, order);
            return;
        }
        let replaces = self.stop(unit).or_else(|| {
            self.units[unit]
                .waiting
                .take()
                .map(|w| w.order_id().to_string())
        });
        self.units[unit].waiting = None;
        self.units[unit].start_due = None;
        let here = self.units[unit].at;
        // Once the order is carried out, the unit stands as it says: a
        // move ends in holding.
        let stance = Stance::of(&order.action);
        self.units[unit].stance = stance;
        self.units[unit].posture = stance.posture();
        let Order {
            id,
            action,
            unit: name,
            ..
        } = order;
        match action {
            Action::Hold | Action::Observe | Action::Reorganize => {
                if !waited {
                    let event = self.stand_ordered(&action, id, name, here, replaces);
                    self.log(Visibility::Side(side), event);
                }
            }
            Action::Move { ref via, .. } => match self.plan(unit, here, &action) {
                Err(reason) => {
                    let event = Event::OrderReturned {
                        order: id,
                        unit: name,
                        reason,
                    };
                    self.log(Visibility::Side(side), event);
                }
                Ok(Plan { to, route, .. }) if route.length_m() < 1.0 => {
                    let short_by = (!route.reached).then(|| distance(distance_m(here, to)));
                    let event = Event::AlreadyThere {
                        order: id,
                        unit: name,
                        at: self.grid(here),
                        to: self.grid(to),
                        short_by,
                        replaces,
                    };
                    self.log(Visibility::Side(side), event);
                }
                Ok(plan) => self.set_off(unit, id, plan, via, replaces, None),
            },
            Action::Leave {
                ref by, ref via, ..
            } => match self.plan(unit, here, &action) {
                Err(reason) => {
                    let event = Event::OrderReturned {
                        order: id,
                        unit: name,
                        reason,
                    };
                    self.log(Visibility::Side(side), event);
                }
                Ok(plan) if plan.route.length_m() < 1.0 => {
                    self.leave_map(unit, id, by.clone());
                }
                Ok(plan) => {
                    self.set_off(unit, id.clone(), plan, via, replaces, Some(by));
                    self.units[unit].leaving = Some((id, by.clone()));
                }
            },
            Action::Instruct => unreachable!("new instructions were given above"),
        }
    }

    /// Gives a unit new instructions, which it has already: they take the
    /// place of those that an order waiting for its contact to end carries
    /// too. The unit goes on with everything else: its move, the order
    /// that waits, or how it stands.
    fn instruct(&mut self, unit: usize, order: Order) {
        if let Some(Waiting::Pending(waiting)) = &mut self.units[unit].waiting {
            waiting.on_contact = order.on_contact.clone();
            waiting.after_contact = order.after_contact;
        }
        let event = Event::Instructed {
            order: order.id,
            unit: order.unit,
            on_contact: order.on_contact.map(|c| self.answer_text(&c)),
            after_contact: order.after_contact,
        };
        self.log(Visibility::Side(self.units[unit].side), event);
    }

    /// An instruction for contact in words, such as `hold, and withdraw
    /// once depleted, to FE 5374 9773`.
    pub(super) fn answer_text(&self, c: &OnContact) -> String {
        let mut text = c.response.label().to_string();
        let withdraws = c.response == Response::Withdraw;
        if let Some(limit) = c.withdraw_at.filter(|_| !withdraws) {
            text += &format!(", and withdraw once {}", limit.label());
        }
        if let Some(to) = c.withdraw_to {
            text += &if withdraws || c.withdraw_at.is_some() {
                format!(", to {}", self.grid(to))
            } else {
                format!(", withdrawing to {} if it must", self.grid(to))
            };
        }
        text
    }

    /// A unit comes onto the map, by the nearest of its side's ways.
    fn enter(&mut self, unit: usize) {
        let u = &mut self.units[unit];
        u.arrives = None;
        let (id, side, at) = (u.id.clone(), u.side, u.at);
        let way = self
            .scenario
            .nearest_way(side, at)
            .map(|w| w.name.clone())
            .unwrap_or_default();
        let event = Event::EnteredMap {
            unit: id,
            at: self.grid(at),
            way,
        };
        self.log(Visibility::Side(side), event);
    }

    /// A unit leaves the map by a way: a formal withdrawal (C3). It takes
    /// no further part.
    fn leave_map(&mut self, unit: usize, order: String, way: String) {
        let now = self.now;
        let u = &mut self.units[unit];
        u.left = Some(Departure {
            at: now,
            way: way.clone(),
            order: order.clone(),
        });
        u.leaving = None;
        u.waiting = None;
        u.interrupted = None;
        u.on_contact = None;
        u.after_contact = None;
        u.owed_s = 0;
        u.start_due = None;
        let (id, side, at) = (u.id.clone(), u.side, u.at);
        let event = Event::LeftMap {
            unit: id,
            order,
            way,
            at: self.grid(at),
        };
        self.log(Visibility::Side(side), event);
    }

    /// A way as a commander reads it: its name and grid reference, or
    /// the two ends of the stretch.
    pub(super) fn way_text(&self, w: &super::scenario::Way) -> String {
        if w.from == w.to {
            format!("{} at {}", w.name, self.grid(w.from))
        } else {
            format!(
                "{}, from {} to {}",
                w.name,
                self.grid(w.from),
                self.grid(w.to)
            )
        }
    }

    /// The log entry for an order to hold, observe or reorganize where
    /// the unit stands, at `here`.
    fn stand_ordered(
        &self,
        action: &Action,
        order: String,
        unit: UnitId,
        here: Point,
        replaces: Option<String>,
    ) -> Event {
        let at = self.grid(here);
        match action {
            Action::Observe => Event::ObserveOrdered {
                order,
                unit,
                at,
                replaces,
            },
            Action::Reorganize => Event::ReorganizeOrdered {
                order,
                unit,
                at,
                replaces,
            },
            _ => Event::HoldOrdered {
                order,
                unit,
                at,
                replaces,
            },
        }
    }

    /// An order for a unit in contact, or falling back out of one: it
    /// waits for the contact to end, and replaces any order already
    /// waiting. A hold order for a unit standing in contact needs no
    /// waiting: it stays where it is.
    fn order_in_contact(&mut self, unit: usize, order: Order) {
        let side = self.units[unit].side;
        let replaces = self.units[unit]
            .waiting
            .take()
            .map(|w| w.order_id().to_string());
        self.units[unit].owed_s = 0;
        self.units[unit].start_due = None;
        self.units[unit].leaving = None;
        let falling_back = self.units[unit].falling_back;
        if order.action == Action::Hold && !falling_back {
            let u = &mut self.units[unit];
            u.stance = Stance::Hold;
            // Not yet in an exchange, it stood as its last order said.
            if matches!(u.posture, Posture::Observing | Posture::Reorganizing) {
                u.posture = Posture::Holding;
            }
            let here = u.at;
            let event = self.stand_ordered(&order.action, order.id, order.unit, here, replaces);
            self.log(Visibility::Side(side), event);
            return;
        }
        let place = if falling_back { "stops" } else { "stands" };
        let task = match &order.action {
            Action::Move { to, .. } => format!("moves to {}", self.grid(*to)),
            Action::Hold => "holds where it stops".to_string(),
            Action::Observe => format!("observes from where it {place}"),
            Action::Reorganize => format!("reorganizes where it {place}"),
            Action::Leave { by, .. } => format!("leaves the map by {by}"),
            Action::Instruct => unreachable!("new instructions never wait"),
        };
        let event = Event::OrderWaits {
            order: order.id.clone(),
            unit: order.unit.clone(),
            task,
            instruction: order.on_contact.is_some(),
            replaces,
        };
        self.units[unit].waiting = Some(Waiting::Pending(order));
        self.log(Visibility::Side(side), event);
    }

    /// Where an order to move or to leave the map takes a unit that sets
    /// off from `here` now, or why the order comes back.
    fn plan(&self, unit: usize, here: Point, action: &Action) -> Result<Plan, String> {
        let side = self.units[unit].side;
        self.scenario.plan(&self.mover(unit), side, here, action)
    }

    /// Starts a unit on a move: to leave the map by a way, when
    /// `leaves_by` names one.
    fn set_off(
        &mut self,
        unit: usize,
        order: String,
        plan: Plan,
        via: &[Point],
        replaces: Option<String>,
        leaves_by: Option<&str>,
    ) {
        let Plan {
            to,
            route,
            description,
        } = plan;
        let leg = Leg {
            order,
            start: self.now,
            planned: route.clone(),
            route,
        };
        let stops_short = (!leg.route.reached).then(|| {
            let asked = *leg.route.asked.last().expect("a route goes somewhere");
            format!(
                "It can get no nearer than {} to {}, so it stops at {}",
                distance(distance_m(leg.route.end(), asked)),
                self.grid(asked),
                self.grid(leg.route.end())
            )
        });
        let event = Event::MoveOrdered {
            order: leg.order.clone(),
            unit: self.units[unit].id.clone(),
            to: self.grid(to),
            via: via.iter().map(|p| self.grid(*p)).collect(),
            distance_m: leg.route.length_m().round() as u32,
            takes: duration(leg.route.seconds()),
            arrives: clock::format(leg.end()),
            route: description.mostly(3),
            crossings: description.crossings.iter().map(|c| c.planned()).collect(),
            stops_short,
            replaces,
            leaves_by: leaves_by.map(String::from),
        };
        let side = self.units[unit].side;
        self.log(Visibility::Side(side), event);
        self.start_leg(unit, leg, &description);
        let u = &mut self.units[unit];
        u.posture = Posture::Moving;
        u.preparation = Preparation::Unprepared;
    }

    /// Puts a unit on a leg: schedules its river crossings and its
    /// arrival.
    pub(super) fn start_leg(&mut self, unit: usize, leg: Leg, description: &Description) {
        let token = self.new_token();
        let end = leg.end();
        for c in &description.crossings {
            let at = leg.start.plus_seconds(c.at_s.round() as u32);
            self.schedule(
                at,
                Wake::Crossing {
                    unit,
                    token,
                    crossing: c.done(),
                },
            );
        }
        self.schedule(end, Wake::Arrive { unit, token });
        let u = &mut self.units[unit];
        u.legs.push(leg);
        u.moving = Some(token);
    }

    /// Ends the scenario at its end time.
    fn finish(&mut self) {
        self.finish_with(None);
    }

    /// Ends the scenario now, because a side can no longer field a force
    /// while the other holds every primary objective (C3).
    pub(super) fn finish_early(&mut self, unable: Side) {
        self.finish_with(Some(unable));
    }

    /// Ends the scenario. Units due to arrive now arrive, and may take an
    /// objective in this last moment (C1); units still moving stop where
    /// they are. Then comes the result on the objectives.
    fn finish_with(&mut self, unable: Option<Side>) {
        for unit in 0..self.units.len() {
            self.arrive_if_due(unit);
        }
        self.update_holds();
        let mut moving: BTreeMap<Side, Vec<UnitId>> = BTreeMap::new();
        for unit in 0..self.units.len() {
            if self.stop(unit).is_some() {
                let u = &self.units[unit];
                moving.entry(u.side).or_default().push(u.id.clone());
            }
        }
        for span in &mut self.spans {
            if span.until.is_none() {
                span.until = Some(self.now);
            }
        }
        let unresolved = self
            .contacts
            .values()
            .filter(|c| c.ended_at.is_none())
            .map(|c| c.id)
            .collect();
        for (side, units) in moving {
            self.log(Visibility::Side(side), Event::StillMoving { units });
        }
        self.log(Visibility::Public, Event::ScenarioEnded { unresolved });
        self.declare_result(unable);
        self.record_states();
        self.ended = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::field::scenario::{ActionKind, OnContactText};
    use crate::field::stats::Stats;
    use crate::field::testmap::{
        grid, m, nato_ways, scenario_from, stats, unit, valley, valley_scenario,
    };

    fn scenario(rest: &str) -> crate::Result<Scenario> {
        valley_scenario(rest, false, stats())
    }

    fn run(rest: &str) -> World {
        let mut world = World::from_scenario(scenario(rest).expect("the scenario loads"));
        world.run();
        world
    }

    /// Units see and fight each other, and fall back `fall_back_m`.
    fn fighting(rest: &str, fall_back_m: f64) -> World {
        let mut stats: Stats = stats();
        stats.contact.fall_back_m = fall_back_m;
        World::from_scenario(valley_scenario(rest, true, stats).expect("the scenario loads"))
    }

    fn texts(world: &World) -> Vec<String> {
        world.events().iter().map(|e| e.text.clone()).collect()
    }

    fn side_texts(world: &World, side: Side) -> Vec<String> {
        world.view(Some(side)).into_iter().map(|e| e.text).collect()
    }

    /// Fog for the whole hour: units see each other only close up.
    const FOG: &str =
        "\n[[conditions]]\nkind = \"poor_visibility\"\nfrom = \"08:00\"\nuntil = \"09:00\"\n";

    fn order(at: &str, unit: &str, action: &str, rest: &str) -> String {
        format!("\n[[orders]]\nat = \"{at}\"\nunit = \"{unit}\"\naction = \"{action}\"\n{rest}\n")
    }

    #[test]
    fn a_truck_crosses_the_bridge_and_arrives() {
        let world = run(&format!(
            "{}\n[[orders]]\nat = \"08:05\"\nunit = \"N1\"\naction = \"move\"\nto = \"{}\"\n",
            unit("N1", "nato", "truck", m(150.0, 20.0)),
            grid(m(260.0, 20.0))
        ));
        let n1 = world.unit("N1").expect("N1");
        assert!(!n1.is_moving());
        assert_eq!(n1.legs.len(), 1);
        let leg = &n1.legs[0];
        assert!(leg.route.reached);
        assert_eq!(n1.at, leg.route.end());
        assert!(distance_m(n1.at, m(260.0, 20.0)) < 1.0);

        let crossed = world
            .events()
            .iter()
            .find(|e| matches!(e.event, Event::Crossed { .. }))
            .expect("a crossing");
        assert!(
            crossed
                .text
                .starts_with("N1 crossed the Marycha by the bridge on Polna at FE"),
            "{}",
            crossed.text
        );
        let arrived = world
            .events()
            .iter()
            .find(|e| matches!(e.event, Event::Arrived { .. }))
            .expect("an arrival");
        assert_eq!(arrived.at, leg.end());
        assert!(crossed.at > leg.start && crossed.at < arrived.at);
        assert!(
            arrived.text.ends_with("completing order N1-1."),
            "{}",
            arrived.text
        );
        let ordered = &texts(&world)[3];
        assert!(
            ordered.starts_with("Order N1-1 accepted: N1 moves to FE 4826 9302, "),
            "{ordered}"
        );
        assert!(
            ordered.contains("It crosses the Marycha by the bridge on Polna."),
            "{ordered}"
        );
        assert_eq!(
            texts(&world).last().map(String::as_str),
            Some("The scenario ends.")
        );
        // The track starts where the unit stood and ends where it stopped.
        let track = n1.track(world.start());
        assert_eq!(track[0], (f64::from(world.start().seconds()), n1.start));
        assert_eq!(track.last().map(|t| t.1), Some(n1.at));
        assert!((n1.moved_m(world.end()) - leg.route.length_m()).abs() < 1e-9);
    }

    #[test]
    fn a_new_order_stops_a_moving_unit_where_it_is() {
        let world = run(&format!(
            "{}\n[[orders]]\nat = \"08:05\"\nunit = \"N1\"\naction = \"move\"\nto = \"{}\"\n\n[[orders]]\nat = \"08:05:20\"\nunit = \"N1\"\naction = \"hold\"\n",
            unit("N1", "nato", "truck", m(150.0, 20.0)),
            grid(m(260.0, 20.0))
        ));
        let n1 = world.unit("N1").expect("N1");
        assert!(!n1.is_moving());
        let leg = &n1.legs[0];
        assert!((leg.route.seconds() - 20.0).abs() < 1e-9);
        assert_eq!(n1.at, leg.route.end());
        assert!(
            distance_m(n1.at, n1.start) > 50.0,
            "it moved before it stopped"
        );
        assert!(
            texts(&world)
                .iter()
                .any(|t| t.starts_with("Order N1-2 accepted: N1 holds at FE")
                    && t.ends_with("It stops there. Replaces order N1-1.")),
            "{:#?}",
            texts(&world)
        );
        assert!(
            !world
                .events()
                .iter()
                .any(|e| matches!(e.event, Event::Arrived { .. }))
        );
    }

    #[test]
    fn each_side_sees_its_own_orders_only() {
        let world = run(&format!(
            "{}{}\n[[orders]]\nat = \"08:05\"\nunit = \"N1\"\naction = \"move\"\nto = \"{}\"\n",
            unit("N1", "nato", "infantry", m(230.0, 100.0)),
            unit("R1", "russia", "tank", m(350.0, 20.0)),
            grid(m(290.0, 100.0))
        ));
        let russia = world.view(Some(Side::Russia));
        assert!(russia.iter().all(|e| !e.text.contains("N1")));
        assert_eq!(russia[0].seq, 1);
        let nato = world.view(Some(Side::Nato));
        assert!(nato.iter().any(|e| e.text.contains("N1 arrived")));
        assert!(nato.iter().all(|e| !e.text.contains("R1")));
    }

    #[test]
    fn a_unit_sent_where_it_cannot_go_stops_short() {
        let world = run(&format!(
            "{}\n[[orders]]\nat = \"08:05\"\nunit = \"N1\"\naction = \"move\"\nto = \"{}\"\n",
            unit("N1", "nato", "truck", m(280.0, 240.0)),
            grid(m(320.0, 240.0))
        ));
        let texts = texts(&world);
        assert!(
            texts.iter().any(|t| t.contains(
                "It can get no nearer than 20 m to FE 4832 9324, so it stops at FE 4829 9324."
            )),
            "{texts:#?}"
        );
        assert!(
            texts.iter().any(|t| t
                .starts_with("N1 stopped at FE 4829 9324, 20 m short of where order N1-1 sent it")),
            "{texts:#?}"
        );
    }

    #[test]
    fn the_weather_when_an_order_starts_holds_for_the_whole_move() {
        let world = run(&format!(
            "{}\n[[conditions]]\nkind = \"heavy_rain\"\nfrom = \"08:00\"\nuntil = \"08:01\"\n\n[[orders]]\nat = \"08:00:30\"\nunit = \"N1\"\naction = \"move\"\nto = \"{}\"\n",
            unit("N1", "nato", "infantry", m(230.0, 100.0)),
            grid(m(290.0, 100.0))
        ));
        let leg = &world.unit("N1").expect("N1").legs[0];
        // 60 m at 3 km/h is 72 s, and 30% longer in heavy rain.
        assert!(
            (leg.route.seconds() - 93.6).abs() < 0.01,
            "{}",
            leg.route.seconds()
        );
        assert_eq!(clock::format(leg.end()), "D1 08:02:04");
        let texts = texts(&world);
        assert!(texts.contains(&"Heavy rain begins.".to_string()));
        assert!(texts.contains(&"Heavy rain ends.".to_string()));
    }

    #[test]
    fn units_must_start_where_they_can_stand() {
        let Err(e) = scenario(&unit("N1", "nato", "truck", m(60.0, 150.0))) else {
            panic!("a truck in the woods");
        };
        let e = e.to_string();
        assert!(
            e.starts_with("unit N1, a truck column, starts at 34U FE 48060 93150, where it cannot stand; the nearest place it can is FE 4803 9315"),
            "{e}"
        );
        let Err(e) = scenario(&format!(
            "{}\n[[orders]]\nat = \"10:00\"\nunit = \"N1\"\naction = \"hold\"\n",
            unit("N1", "nato", "truck", m(20.0, 20.0))
        )) else {
            panic!("an order after the end");
        };
        assert!(e.to_string().contains("outside the scenario's time"), "{e}");
    }

    #[test]
    fn each_side_gets_its_own_reports_of_what_it_sees() {
        // Two truck columns, with no weapons to fight with: they only
        // watch each other. R1 drives south toward N1, which stands still.
        let mut world = fighting(
            &format!(
                "{}{}{}",
                unit("N1", "nato", "truck", m(250.0, 20.0)),
                unit("R1", "russia", "truck", m(250.0, 560.0)),
                order(
                    "08:01",
                    "R1",
                    "move",
                    &format!("to = \"{}\"", grid(m(250.0, 300.0)))
                ),
            ),
            500.0,
        );
        world.run();
        assert_eq!(world.contacts().count(), 0);

        // N1 sees R1 moving at 540 m: reported, as trucks are seen to
        // 1 km and reported within 670 m.
        let nato = side_texts(&world, Side::Nato);
        let first = nato
            .iter()
            .find(|t| t.starts_with("Report: enemy 1 at FE "))
            .expect("a report of R1");
        assert!(
            first.ends_with(
                ", moving. Confidence: reported. Source: N1, 540 m to the north. May be stale after D1 08:31."
            ),
            "{first}"
        );
        assert!(
            nato.iter().any(|t| t.contains("Confidence: confirmed.")),
            "{nato:#?}"
        );
        // Each side's log names only its own units.
        assert!(nato.iter().all(|t| !t.contains("R1")), "{nato:#?}");
        let russia = side_texts(&world, Side::Russia);
        assert!(russia.iter().all(|t| !t.contains("N1")), "{russia:#?}");
        assert!(
            russia
                .iter()
                .any(|t| t.starts_with("Report: enemy 1 at FE ") && t.contains("Source: R1, ")),
            "{russia:#?}"
        );
        // The master record says who saw whom, and why.
        let master = texts(&world);
        assert!(
            master.iter().any(|t| t.starts_with("N1 sees R1 (enemy 1 to its side) at FE ")
                && t.contains(", reported: 540 m away, moving in the open; seen to 1.0 km, reported within 670 m.")),
            "{master:#?}"
        );

        // Standing still 280 m away, R1 is seen only to 500 m, so NATO's
        // last report of it is reported, in its 100 m square.
        let r1 = world.unit("R1").expect("R1").at;
        let picture = world.picture(Side::Nato).sightings();
        assert_eq!(picture.len(), 1);
        let s = picture[0];
        assert_eq!(
            (s.label.as_str(), s.sight, s.square_m),
            ("enemy 1", Sight::Reported, 100)
        );
        assert!(!s.moving && s.in_view);
        assert!(
            distance_m(s.at, r1) < 71.0,
            "{} m off",
            distance_m(s.at, r1)
        );
        assert!(
            nato.iter()
                .any(|t| t.contains(". Confidence: reported. Source: N1, 280 m to the north.")),
            "{nato:#?}"
        );
        // Who saw whom, for the replay.
        assert!(
            world
                .sight_spans()
                .iter()
                .any(|s| s.watcher == "N1" && s.target == "R1" && s.sight == Sight::Confirmed)
        );
    }

    /// N1 walks north toward R1, which holds 540 m away. R1 sees it
    /// first: a moving platoon on foot is seen to 750 m and reported
    /// within 502 m, inside R1's weapons' reach of 600 m.
    fn meeting(extra: &str, fall_back_m: f64) -> World {
        fighting(&meeting_text(extra), fall_back_m)
    }

    /// The units and orders of [`meeting`], and `extra`.
    fn meeting_text(extra: &str) -> String {
        format!(
            "{}{}{}{}{extra}",
            unit("N1", "nato", "infantry", m(250.0, 20.0)),
            unit("R1", "russia", "infantry", m(250.0, 560.0)),
            order(
                "08:00",
                "R1",
                "hold",
                "on_contact = { response = \"hold\" }"
            ),
            order(
                "08:01",
                "N1",
                "move",
                &format!(
                    "to = \"{}\"\non_contact = {{ response = \"hold\" }}",
                    grid(m(250.0, 100.0))
                )
            ),
        )
    }

    #[test]
    fn units_open_a_contact_when_an_enemy_is_seen_in_reach() {
        let mut world = meeting("", 200.0);
        world.run();
        let master = texts(&world);
        let opened = world
            .events()
            .iter()
            .find(|e| matches!(e.event, Event::ContactOpened { .. }))
            .expect("a contact");
        assert!(
            opened.text.starts_with("Contact 1 opened around FE ")
                && opened.text.contains(": R1 sees N1 ")
                && opened
                    .text
                    .contains(", reported, within its weapons' reach of 600 m.")
                && opened.text.contains("Response window 30 min;")
                && opened.text.ends_with("Caught by surprise: NATO."),
            "{}",
            opened.text
        );
        // It opened at the first look after N1 came within 502 m.
        let n1 = world.unit("N1").expect("N1");
        let r1 = world.unit("R1").expect("R1");
        let gap = distance_m(n1.at, r1.at);
        assert!((490.0..=502.5).contains(&gap), "{gap}");
        assert!(!n1.is_moving());
        assert_eq!(n1.contact, Some(1));

        // Standing instructions answer at once: the first exchange comes
        // when the contact opens, the next a window later.
        let rolls: Vec<&Entry> = world
            .events()
            .iter()
            .filter(|e| matches!(e.event, Event::ExchangeRolled { .. }))
            .collect();
        assert_eq!(rolls.len(), 2, "{master:#?}");
        assert_eq!(rolls[0].at, opened.at);
        assert_eq!(rolls[1].at, opened.at.plus_minutes(30));

        let nato = side_texts(&world, Side::Nato);
        assert!(
            nato.iter()
                .any(|t| t.starts_with("Contact 1 report: our N1 at FE ")
                    && t.contains("Observed: enemy 1 at FE ")
                    && t.ends_with("Standing instructions answer it now.")),
            "{nato:#?}"
        );
        assert!(
            nato.iter()
                .any(|t| t == "Contact 1: N1 will hold (standing instruction)."),
            "{nato:#?}"
        );
        let russia = side_texts(&world, Side::Russia);
        assert!(
            russia
                .iter()
                .any(|t| t.starts_with("Contact 1 report: our R1 at FE ")
                    && t.contains("(reported)")),
            "{russia:#?}"
        );
        assert!(
            master
                .last()
                .is_some_and(|t| t.ends_with("Contact 1 is unresolved; its last state stands.")),
            "{master:#?}"
        );
    }

    #[test]
    fn when_the_contact_ends_the_paused_move_goes_on() {
        // Fog cuts sight to 15%: the two platoons lose each other, and
        // once that lull has lasted a minute (S9), N1's move goes on.
        let mut world = meeting(
            "\n[[conditions]]\nkind = \"poor_visibility\"\nfrom = \"08:10\"\nuntil = \"09:00\"\n",
            200.0,
        );
        world.run();
        let master = texts(&world);
        assert!(
            master.contains(
                &"Contact 1 ended: no unit in it has been within reach of an enemy unit in it for 1 min."
                    .to_string()
            ),
            "{master:#?}"
        );
        let nato = side_texts(&world, Side::Nato);
        assert!(
            nato.iter()
                .any(|t| t.starts_with("N1 resumed order N1-1: ")),
            "{nato:#?}"
        );
        assert!(
            nato.iter().any(
                |t| t.starts_with("N1 arrived at FE ") && t.ends_with("completing order N1-1.")
            ),
            "{nato:#?}"
        );
        let n1 = world.unit("N1").expect("N1");
        assert_eq!(n1.contact, None);
        assert!(distance_m(n1.at, m(250.0, 100.0)) < 1.0);
        assert_eq!(
            world
                .contacts()
                .next()
                .and_then(|c| c.ended_at)
                .map(clock::format),
            Some("D1 08:11".to_string())
        );
    }

    #[test]
    fn a_paused_move_toward_a_reported_enemy_closes() {
        // With the default 500 m, the rest of N1's route passes within
        // 500 m of R1, which NATO knows of: the order closes.
        let mut world = meeting(
            "\n[[conditions]]\nkind = \"poor_visibility\"\nfrom = \"08:10\"\nuntil = \"09:00\"\n",
            500.0,
        );
        world.run();
        let nato = side_texts(&world, Side::Nato);
        assert!(
            nato.iter().any(|t| t.starts_with(
                "N1's order N1-1 was closed: the rest of its route passes within 500 m of enemy 1"
            )),
            "{nato:#?}"
        );
        assert!(!world.unit("N1").expect("N1").is_moving());
    }

    #[test]
    fn a_withdrawing_unit_falls_back_to_the_place_its_instruction_names() {
        // R1's tanks see N1 at 200 m, well within their reach, and hold.
        // N1 withdraws as told: cleanly, as no enemy presses.
        let mut world = fighting(
            &format!(
                "{}{}{}{}",
                unit("N1", "nato", "infantry", m(250.0, 250.0)),
                unit("R1", "russia", "tank", m(250.0, 450.0)),
                order(
                    "08:00",
                    "R1",
                    "hold",
                    "on_contact = { response = \"hold\" }"
                ),
                order(
                    "08:00",
                    "N1",
                    "hold",
                    &format!(
                        "on_contact = {{ response = \"withdraw\", withdraw_to = \"{}\" }}",
                        grid(m(250.0, 30.0))
                    )
                ),
            ),
            200.0,
        );
        world.advance_to(world.start().plus_minutes(20));
        let nato = side_texts(&world, Side::Nato);
        assert!(
            nato.iter()
                .any(|t| t.starts_with("Contact 1: N1 withdraws cleanly to FE ")),
            "{nato:#?}"
        );
        let order = nato
            .iter()
            .find(|t| t.starts_with("Order N1-withdraw-1: N1 withdraws to FE "))
            .expect("a withdrawal");
        assert!(
            order.ends_with(
                ": the place its instruction names, with no enemy reported within 200 m of it."
            ),
            "{order}"
        );
        let n1 = world.unit("N1").expect("N1");
        assert!(distance_m(n1.at, m(250.0, 30.0)) < 1.0);
        assert!(!n1.is_moving());
        // The tanks still see it, so the contact goes on, and N1 keeps
        // withdrawing if it comes to another exchange.
        assert_eq!(n1.contact, Some(1));
        assert_eq!(n1.posture, Posture::Holding);
        assert_eq!(
            n1.on_contact.as_ref().map(|p| p.response),
            Some(Response::Withdraw)
        );
        // Russia sees N1 go, but not its orders.
        let russia = side_texts(&world, Side::Russia);
        assert!(russia.iter().all(|t| !t.contains("N1")), "{russia:#?}");
        assert!(
            russia.iter().any(|t| t.contains(", moving. Confidence: ")),
            "{russia:#?}"
        );
    }

    #[test]
    fn a_unit_with_no_weapons_withdraws_by_default() {
        let mut world = fighting(
            &format!(
                "{}{}",
                unit("N1", "nato", "truck", m(250.0, 250.0)),
                unit("R1", "russia", "tank", m(250.0, 450.0)),
            ),
            200.0,
        );
        world.advance_to(world.start().plus_minutes(31));
        let nato = side_texts(&world, Side::Nato);
        assert!(
            nato.iter()
                .any(|t| t.starts_with("Contact 1 report: our N1 at FE ")
                    && t.ends_with("Decision needed for N1 by D1 08:30.")),
            "{nato:#?}"
        );
        assert!(
            nato.contains(&"Contact 1: N1 will withdraw (no instruction by the deadline; default for an untenable position: it has no weapons to fight with (J5)).".to_string()),
            "{nato:#?}"
        );
        assert!(
            nato.iter().any(
                |t| t.starts_with("Order N1-withdraw-1: N1 withdraws to FE ")
                    && t.contains(": away from enemy 1")
            ),
            "{nato:#?}"
        );
        let russia = side_texts(&world, Side::Russia);
        assert!(
            russia.contains(&"Contact 1: R1 will hold (no instruction by the deadline; default for a defensible position (J5)).".to_string()),
            "{russia:#?}"
        );
    }

    #[test]
    fn a_unit_falls_back_the_way_it_came() {
        // In fog, N1 walks north into R1 before either sees the other:
        // close contact at 100 m, after 280 m on the way. N1 withdraws as
        // told, back along the ground it came over.
        let mut world = fighting(
            &format!(
                "{}{}{}{}\n[[conditions]]\nkind = \"poor_visibility\"\nfrom = \"08:00\"\nuntil = \"09:00\"\n",
                unit("N1", "nato", "infantry", m(250.0, 20.0)),
                unit("R1", "russia", "infantry", m(250.0, 400.0)),
                order(
                    "08:00",
                    "R1",
                    "hold",
                    "on_contact = { response = \"hold\" }"
                ),
                order(
                    "08:01",
                    "N1",
                    "move",
                    &format!(
                        "to = \"{}\"\non_contact = {{ response = \"withdraw\" }}",
                        grid(m(250.0, 500.0))
                    )
                ),
            ),
            200.0,
        );
        world.run();
        let fall = world
            .events()
            .iter()
            .find_map(|e| match &e.event {
                Event::FallingBack { unit, to, why, .. } if unit == "N1" => Some((to, why)),
                _ => None,
            })
            .expect("N1 falls back");
        assert!(
            fall.1
                .starts_with("back the way it came, away from enemy 1"),
            "{}",
            fall.1
        );
        let frame = *world.scenario().terrain.frame();
        let to = frame.point_of(fall.0).expect("a grid reference");
        assert!(distance_m(to, m(250.0, 100.0)) < 15.0, "{}", fall.0);
    }

    #[test]
    fn a_broken_unit_holds_when_its_contact_ends() {
        // Broken in its contact, N1 does not go on toward R1: its paused
        // move closes, and it holds.
        let mut world = meeting("", 200.0);
        world.advance_to(crate::clock::parse("08:20").expect("a time"));
        let n1 = world.units.iter().position(|u| u.id == "N1").expect("N1");
        assert_eq!(world.units[n1].contact, Some(1));
        world.units[n1].strength = crate::units::Strength::Broken;
        world.run();
        let nato = side_texts(&world, Side::Nato);
        assert!(
            nato.contains(&"N1's order N1-1 was closed: it is broken.".to_string()),
            "{nato:#?}"
        );
        let n1 = world.unit("N1").expect("N1");
        assert!(!n1.is_moving());
        assert!(distance_m(n1.at, m(250.0, 100.0)) > 1.0);
    }

    #[test]
    fn a_broken_unit_holds_when_it_gets_where_it_fell_back_to() {
        // N1 withdraws from R1 in the fog, and is broken on the way, as
        // when a lost exchange makes a unit give ground and lose its last
        // strength step at once. The order that reaches it while it falls
        // back waits until it gets there, then closes: it holds.
        let mut world = fighting(
            &format!(
                "{}{}{}{}{}{FOG}",
                unit("N1", "nato", "infantry", m(250.0, 20.0)),
                unit("R1", "russia", "infantry", m(250.0, 400.0)),
                order(
                    "08:00",
                    "R1",
                    "hold",
                    "on_contact = { response = \"hold\" }"
                ),
                order(
                    "08:01",
                    "N1",
                    "move",
                    &format!(
                        "to = \"{}\"\non_contact = {{ response = \"withdraw\" }}",
                        grid(m(250.0, 500.0))
                    )
                ),
                order(
                    "08:11",
                    "N1",
                    "move",
                    &format!("to = \"{}\"", grid(m(250.0, 500.0)))
                ),
            ),
            200.0,
        );
        world.advance_to(crate::clock::parse("08:10").expect("a time"));
        let n1 = world.units.iter().position(|u| u.id == "N1").expect("N1");
        assert!(world.units[n1].falling_back, "N1 is not falling back");
        world.units[n1].strength = crate::units::Strength::Broken;
        world.run();
        let nato = side_texts(&world, Side::Nato);
        assert!(
            nato.contains(&"N1's order N1-2 was closed: it is broken.".to_string()),
            "{nato:#?}"
        );
        let n1 = world.unit("N1").expect("N1");
        assert!(!n1.is_moving());
        assert!(distance_m(n1.at, m(250.0, 100.0)) < 15.0, "{:?}", n1.at);
    }

    #[test]
    fn enemies_first_seen_together_are_labelled_in_an_order_of_the_sides_own() {
        // R1 and R2 stand side by side in N1's view from the start. Which
        // of them NATO calls enemy 1 must not follow the scenario's order,
        // or the labels would tell NATO how Russia lists its units. The
        // order comes from the seed: over many seeds, R1 comes first about
        // half the time, and the same seed always gives the same order.
        let units = format!(
            "{}{}{}",
            unit("N1", "nato", "infantry", m(250.0, 250.0)),
            unit("R1", "russia", "infantry", m(240.0, 450.0)),
            unit("R2", "russia", "infantry", m(260.0, 450.0)),
        );
        let labels = |seed: u64| {
            let mut s = valley_scenario(&units, true, stats()).expect("the scenario loads");
            s.seed = seed;
            let mut world = World::from_scenario(s);
            world.advance_to(world.start());
            let label = |id: &str| {
                world.sides[&Side::Nato]
                    .entry(id)
                    .map(|s| s.label.clone())
                    .expect("NATO sees both")
            };
            (label("R1"), label("R2"))
        };
        let mut r1_first = 0;
        for seed in 1..=40 {
            let (r1, r2) = labels(seed);
            let mut both = [r1.as_str(), r2.as_str()];
            both.sort_unstable();
            assert_eq!(both, ["enemy 1", "enemy 2"]);
            if r1 == "enemy 1" {
                r1_first += 1;
            }
            assert_eq!(labels(seed), (r1, r2), "seed {seed}");
        }
        assert!(
            (8..=32).contains(&r1_first),
            "R1 first {r1_first} times in 40"
        );
    }

    #[test]
    fn contacts_opened_together_are_numbered_in_an_order_drawn_from_the_seed() {
        // Two pairs of platoons meet at the start, far apart in the fog:
        // N1 and R1 in the west, N2 and R2 in the east. Contact numbers go
        // to both sides, so which contact is number 1 must not follow the
        // scenario's order of the units in them.
        let units = format!(
            "{}{}{}{}{FOG}",
            unit("N1", "nato", "infantry", m(60.0, 400.0)),
            unit("N2", "nato", "infantry", m(330.0, 400.0)),
            unit("R1", "russia", "infantry", m(60.0, 460.0)),
            unit("R2", "russia", "infantry", m(330.0, 460.0)),
        );
        let first = |seed: u64| {
            let mut s = valley_scenario(&units, true, stats()).expect("the scenario loads");
            s.seed = seed;
            let mut world = World::from_scenario(s);
            world.advance_to(world.start());
            let opened: Vec<Vec<UnitId>> = world
                .events()
                .iter()
                .filter_map(|e| match &e.event {
                    Event::ContactOpened { units, .. } => Some(units.clone()),
                    _ => None,
                })
                .collect();
            assert_eq!(opened.len(), 2, "{opened:?}");
            opened[0].clone()
        };
        let mut west_first = 0;
        for seed in 1..=40 {
            let units = first(seed);
            if units == ["N1", "R1"] {
                west_first += 1;
            } else {
                assert_eq!(units, ["N2", "R2"]);
            }
        }
        assert!(
            (8..=32).contains(&west_first),
            "the western contact came first {west_first} times in 40"
        );
    }

    #[test]
    fn units_look_only_on_the_beat() {
        // N1 sets off at 08:00:07, an odd second, toward R1, which holds
        // in the fog. Every report and contact NATO and Russia get comes
        // on a beat, a whole ten seconds from the start, however odd the
        // seconds at which things happen.
        let mut world = fighting(
            &format!(
                "{}{}{FOG}",
                unit("N1", "nato", "infantry", m(250.0, 580.0)),
                unit("R1", "russia", "infantry", m(250.0, 300.0)),
            ),
            200.0,
        );
        world.advance_to(world.start().plus_seconds(7));
        let mut text = OrderText::new("N1", ActionKind::Move);
        text.to = Some(grid(m(250.0, 100.0)));
        world.give(Side::Nato, text).expect("taken");
        assert_eq!(world.look_due, Some(world.start().plus_seconds(10)));
        world.run();
        let beat = |e: &Entry| {
            e.at.seconds_since(world.start())
                .is_multiple_of(LOOK_EVERY_S)
        };
        let looked = world.events().iter().filter(|e| {
            matches!(
                e.event,
                Event::Seen { .. }
                    | Event::Report { .. }
                    | Event::OutOfView { .. }
                    | Event::ContactOpened { .. }
                    | Event::ContactReport { .. }
                    | Event::Disengaged { .. }
                    | Event::ExchangeJudged { .. }
            )
        });
        let mut kinds = Vec::new();
        for e in looked {
            assert!(beat(e), "{} {}", e.time, e.text);
            let kind = std::mem::discriminant(&e.event);
            if !kinds.contains(&kind) {
                kinds.push(kind);
            }
        }
        assert!(kinds.len() >= 4, "too little happened to check");
        // N1 did move at odd seconds: it set off at 08:00:07.
        let n1 = world.unit("N1").expect("N1");
        assert_eq!(n1.legs[0].start, world.start().plus_seconds(7));
    }

    #[test]
    fn a_withdrawal_never_runs_through_the_enemy() {
        // In the fog, N1 walks south into R1 and withdraws. The place its
        // instruction names lies beyond R1, clear of it, but the way there
        // runs through it: N1 goes back the way it came instead.
        let mut world = fighting(
            &format!(
                "{}{}{}{}{FOG}",
                unit("N1", "nato", "infantry", m(250.0, 580.0)),
                unit("R1", "russia", "infantry", m(250.0, 300.0)),
                order(
                    "08:00",
                    "R1",
                    "hold",
                    "on_contact = { response = \"hold\" }"
                ),
                order(
                    "08:01",
                    "N1",
                    "move",
                    &format!(
                        "to = \"{}\"\non_contact = {{ response = \"withdraw\", withdraw_to = \"{}\" }}",
                        grid(m(250.0, 100.0)),
                        grid(m(250.0, 40.0))
                    )
                ),
            ),
            200.0,
        );
        world.run();
        let (to, why) = world
            .events()
            .iter()
            .find_map(|e| match &e.event {
                Event::FallingBack { unit, to, why, .. } if unit == "N1" => Some((to, why)),
                _ => None,
            })
            .expect("N1 withdraws");
        assert!(why.starts_with("back the way it came"), "{why}");
        let frame = *world.scenario().terrain.frame();
        let to = frame.point_of(to).expect("a grid reference");
        assert!(distance_m(to, m(250.0, 580.0)) < 15.0, "{to:?}");
    }

    /// A scenario on the valley on 1 December 2026, on Polish winter
    /// time, from the first time to the second.
    fn winter(times: (&str, &str), rest: &str, contact: bool) -> World {
        let s = scenario_from(
            valley(),
            times,
            "date = \"2026-12-01\"\nutc_offset = \"+01:00\"",
            rest,
            contact,
            stats(),
        )
        .expect("the scenario loads");
        World::from_scenario(s)
    }

    #[test]
    fn night_falls_and_everyone_hears_when() {
        let mut world = winter(
            ("D1 15:00", "D1 16:00"),
            &unit("N1", "nato", "truck", m(20.0, 20.0)),
            false,
        );
        assert_eq!(world.light(), Light::Day);
        world.advance_to(clock::parse("D1 15:09").unwrap());
        assert_eq!(world.light(), Light::Twilight);
        world.run();
        assert_eq!(world.light(), Light::Night);
        let light: Vec<(String, String)> = world
            .events()
            .iter()
            .filter(|e| matches!(e.event, Event::Calendar { .. } | Event::LightChanged { .. }))
            .map(|e| (e.time.clone(), e.text.clone()))
            .collect();
        let expected = [
            (
                "D1 15:00",
                "Day 1 is 1 December 2026, and the clock keeps UTC+01:00. Daylight until sunset at D1 15:09.",
            ),
            (
                "D1 15:09",
                "The sun sets: twilight until night falls at D1 15:52.",
            ),
            ("D1 15:52", "Night falls: dark until the end."),
        ]
        .map(|(t, e)| (t.to_string(), e.to_string()));
        assert_eq!(light, expected);
        // Both sides hear it.
        for side in Side::BOTH {
            assert!(
                side_texts(&world, side)
                    .iter()
                    .any(|t| t.starts_with("Night falls"))
            );
        }
        // A scenario without a date never says.
        let world = run(&unit("N1", "nato", "truck", m(20.0, 20.0)));
        assert!(
            !world
                .events()
                .iter()
                .any(|e| matches!(e.event, Event::Calendar { .. } | Event::LightChanged { .. }))
        );
    }

    #[test]
    fn the_dark_slows_a_move_and_shortens_sight() {
        // The same walk over open fields, ordered in daylight and at night.
        let walk = |at: &str| {
            let mut world = winter(
                ("D1 15:00", "D1 17:00"),
                &format!(
                    "{}{}",
                    unit("N1", "nato", "infantry", m(20.0, 300.0)),
                    order(
                        at,
                        "N1",
                        "move",
                        &format!("to = \"{}\"", grid(m(20.0, 580.0)))
                    )
                ),
                false,
            );
            world.run();
            world.unit("N1").expect("N1").legs[0].route.seconds()
        };
        let (day, night) = (walk("D1 15:00"), walk("D1 16:00"));
        let off_road = stats().light[&Light::Night].off_road;
        assert!(
            ((night / day) - off_road).abs() < 1e-9,
            "{day} s by day, {night} s at night"
        );

        // Two truck columns 400 m apart, standing still in the open, see
        // each other by day, within 500 m, but not in twilight, within
        // 300 m (S7, S11).
        let mut world = winter(
            ("D1 15:00", "D1 16:00"),
            &format!(
                "{}{}",
                unit("N1", "nato", "truck", m(20.0, 20.0)),
                unit("R1", "russia", "truck", m(20.0, 420.0)),
            ),
            true,
        );
        world.run();
        let spans: Vec<(&str, String, Option<String>)> = world
            .sight_spans()
            .iter()
            .map(|s| {
                (
                    s.watcher.as_str(),
                    clock::format(s.from),
                    s.until.map(clock::format),
                )
            })
            .collect();
        assert_eq!(
            spans,
            [
                ("N1", "D1 15:00".to_string(), Some("D1 15:09".to_string())),
                ("R1", "D1 15:00".to_string(), Some("D1 15:09".to_string())),
            ]
        );
    }

    #[test]
    fn a_scenario_without_contact_has_no_looks_or_dice() {
        let world = run(&format!(
            "{}{}",
            unit("N1", "nato", "tank", m(250.0, 250.0)),
            unit("R1", "russia", "tank", m(250.0, 300.0)),
        ));
        assert!(!world.has_contact());
        assert_eq!(world.contacts().count(), 0);
        assert!(world.sight_spans().is_empty());
        assert!(texts(&world)[0].ends_with("terrain map. It ends at D1 09:00."));
    }

    #[test]
    fn a_contact_outlasts_a_moment_out_of_sight() {
        // Fog for 30 s: R1 loses sight of N1, and finds it again before
        // the lull has lasted a minute (S9). The contact goes on, with no
        // new one and no extra exchange.
        let fog = "\n[[conditions]]\nkind = \"poor_visibility\"\nfrom = \"08:10\"\nuntil = \"08:10:30\"\n";
        let mut world = meeting(fog, 200.0);
        world.run();
        let contacts: Vec<&Contact> = world.contacts().collect();
        assert_eq!(contacts.len(), 1, "{:#?}", texts(&world));
        assert!(contacts[0].is_open());
        assert_eq!(contacts[0].exchanges, 2);

        // With no lull, the contact ends the moment R1 loses sight of N1,
        // and a new one opens, with an exchange at once, when it sees N1
        // again.
        let mut stats = stats();
        stats.contact.fall_back_m = 200.0;
        stats.contact.ends_after_s = 0.0;
        let mut world =
            World::from_scenario(valley_scenario(&meeting_text(fog), true, stats).expect("loads"));
        world.run();
        let contacts: Vec<&Contact> = world.contacts().collect();
        assert_eq!(contacts.len(), 2, "{:#?}", texts(&world));
        assert_eq!(
            contacts[0].ended_at.map(clock::format),
            Some("D1 08:10".to_string())
        );
        assert!(
            texts(&world).contains(
                &"Contact 1 ended: no unit in it is within reach of an enemy unit in it any more."
                    .to_string()
            ),
            "{:#?}",
            texts(&world)
        );
    }

    #[test]
    fn an_exchange_due_in_a_lull_waits_until_units_are_engaged_again() {
        let rolled = |world: &World| -> Vec<Time> {
            world
                .events()
                .iter()
                .filter(|e| matches!(e.event, Event::ExchangeRolled { .. }))
                .map(|e| e.at)
                .collect()
        };
        // In the clear, the second exchange comes a window after the
        // first.
        let mut clear = meeting("", 200.0);
        clear.run();
        let clear_rolls = rolled(&clear);
        let due = clear_rolls[1];

        // Fog from 20 s before it until 20 s after: R1 loses sight of N1,
        // so when the exchange is due nobody in the contact is within
        // reach of an enemy. It waits, and comes when R1 sees N1 again as
        // the fog lifts. The lull is too short to end the contact.
        let (from, until) = (Time::from_seconds(due.seconds() - 20), due.plus_seconds(20));
        let mut world = meeting(
            &format!(
                "\n[[conditions]]\nkind = \"poor_visibility\"\nfrom = \"{}\"\nuntil = \"{}\"\n",
                clock::format(from),
                clock::format(until)
            ),
            200.0,
        );
        world.run();
        let master = texts(&world);
        let rolls = rolled(&world);
        assert_eq!(rolls.len(), 2, "{master:#?}");
        assert_eq!(rolls[0], clear_rolls[0]);
        assert_eq!(clock::format(rolls[1]), clock::format(until), "{master:#?}");
        let waits: Vec<&String> = master
            .iter()
            .filter(|t| t.starts_with("Contact 1, exchange 2 waits"))
            .collect();
        assert_eq!(
            waits,
            ["Contact 1, exchange 2 waits: no unit in it is within reach of an enemy unit in it."],
            "{master:#?}"
        );
        let contacts: Vec<&Contact> = world.contacts().collect();
        assert_eq!(contacts.len(), 1, "{master:#?}");
        assert!(contacts[0].is_open());
        assert_eq!(contacts[0].exchanges, 2);
    }

    #[test]
    fn a_contact_lasts_until_its_units_have_fallen_back() {
        // In fog, N1 walks into R1 and withdraws back the way it came.
        // Halfway there it is out of reach, but the contact stays open
        // until it gets where it was going, so the move cannot run into a
        // new contact with R1.
        let mut world = fighting(
            &format!(
                "{}{}{}{}{FOG}",
                unit("N1", "nato", "infantry", m(250.0, 20.0)),
                unit("R1", "russia", "infantry", m(250.0, 400.0)),
                order(
                    "08:00",
                    "R1",
                    "hold",
                    "on_contact = { response = \"hold\" }"
                ),
                order(
                    "08:01",
                    "N1",
                    "move",
                    &format!(
                        "to = \"{}\"\non_contact = {{ response = \"withdraw\" }}",
                        grid(m(250.0, 500.0))
                    )
                ),
            ),
            200.0,
        );
        world.run();
        let (order, set_off) = world
            .events()
            .iter()
            .find_map(|e| match &e.event {
                Event::FallingBack { unit, order, .. } if unit == "N1" => {
                    Some((order.clone(), e.at))
                }
                _ => None,
            })
            .expect("N1 falls back");
        let got_there = world
            .events()
            .iter()
            .find_map(|e| match &e.event {
                Event::Arrived { unit, order: o, .. } if unit == "N1" && *o == order => Some(e.at),
                _ => None,
            })
            .expect("N1 gets where it falls back to");
        let contacts: Vec<&Contact> = world.contacts().collect();
        assert_eq!(contacts.len(), 1, "{:#?}", texts(&world));
        let ended = contacts[0].ended_at.expect("the contact ends");
        assert!(
            set_off < got_there && got_there <= ended,
            "fell back from {} to {}, contact ended {}",
            clock::format(set_off),
            clock::format(got_there),
            clock::format(ended)
        );
        assert_eq!(world.unit("N1").expect("N1").contact, None);
    }

    #[test]
    fn units_come_onto_the_map_and_leave_it_by_their_ways() {
        let rest = format!(
            "{}{}{}arrives = \"08:30\"\n{}{}{}",
            nato_ways(),
            unit("N1", "nato", "truck", m(150.0, 20.0)),
            unit("N2", "nato", "truck", m(399.0, 50.0)),
            order("08:05", "N1", "leave", "by = \"Polna east\""),
            order(
                "08:30",
                "N2",
                "move",
                &format!("to = \"{}\"", grid(m(350.0, 50.0)))
            ),
            order("08:40", "N1", "hold", ""),
        );
        let mut world = World::from_scenario(scenario(&rest).expect("the scenario loads"));
        let nato = side_texts(&world, Side::Nato);
        let briefing = nato
            .iter()
            .find(|t| t.starts_with("NATO: Blue force."))
            .expect("a briefing");
        assert!(
            briefing.contains("N2 coming onto the map at FE 4839 9305 at D1 08:30"),
            "{briefing}"
        );
        assert!(
            briefing.ends_with(
                "Ways on and off the map: Polna east at FE 4839 9305; the north edge, from FE 4823 9359 to FE 4839 9359."
            ),
            "{briefing}"
        );

        // N2 is off the map until it comes on at 08:30.
        world.advance_to(clock::parse("08:29").expect("a time"));
        assert!(!world.unit("N2").expect("N2").on_map());
        world.run();
        let n2 = world.unit("N2").expect("N2");
        assert!(n2.on_map());
        assert!(distance_m(n2.at, m(350.0, 50.0)) < 1.0);
        let nato = side_texts(&world, Side::Nato);
        assert!(
            nato.contains(&"N2 comes onto the map at FE 4839 9305, by Polna east.".to_string()),
            "{nato:#?}"
        );

        // N1 drives east along Polna, over the bridge, and off the map:
        // it takes no further part.
        let n1 = world.unit("N1").expect("N1");
        assert!(!n1.on_map());
        let left = n1.left.as_ref().expect("N1 left the map");
        assert_eq!(
            (left.way.as_str(), left.order.as_str()),
            ("Polna east", "N1-1")
        );
        assert!(
            nato.iter().any(|t| t.starts_with(
                "Order N1-1 accepted: N1 leaves the map by Polna east, moving to FE 4839 9305, "
            )),
            "{nato:#?}"
        );
        assert!(
            nato.contains(&"N1 left the map by Polna east at FE 4839 9305, completing order N1-1: a formal withdrawal from the scenario.".to_string()),
            "{nato:#?}"
        );
        assert!(
            nato.contains(&format!(
                "Order N1-2 for N1 returned: it left the map by Polna east at {}.",
                clock::format(left.at)
            )),
            "{nato:#?}"
        );
    }

    #[test]
    fn a_move_off_the_map_held_up_at_its_very_end_leaves_once_it_goes_on() {
        let rest = format!(
            "{}{}{}",
            nato_ways(),
            unit("N1", "nato", "truck", m(150.0, 20.0)),
            order("08:05", "N1", "leave", "by = \"Polna east\""),
        );
        let mut world = World::from_scenario(scenario(&rest).expect("the scenario loads"));
        world.advance_to(at("08:05:05"));
        let n1 = world.units.iter().position(|u| u.id == "N1").expect("N1");
        assert!(world.units[n1].is_moving());

        // Held up, as a contact holds it, with less than a metre of its
        // way off the map left: it is there.
        world.pause(n1);
        let Some(Waiting::Paused { rest, .. }) = &mut world.units[n1].waiting else {
            panic!("N1's move is held up");
        };
        *rest = rest.after(rest.seconds());
        let there = rest.end();
        world.units[n1].at = there;

        // Once it may go on, it leaves the map.
        world.after_contact(n1, &[], false);
        let left = world.units[n1].left.as_ref().expect("N1 left the map");
        assert_eq!(
            (left.way.as_str(), left.order.as_str()),
            ("Polna east", "N1-1")
        );
        assert_eq!(world.units[n1].leaving, None);
        assert_eq!(world.stuck(), Vec::<String>::new());
    }

    /// An order to move to `to`, as written.
    fn move_to(unit: &str, to: Point) -> OrderText {
        let mut text = OrderText::new(unit, ActionKind::Move);
        text.to = Some(grid(to));
        text
    }

    fn at(time: &str) -> Time {
        clock::parse(time).expect("a time")
    }

    #[test]
    fn an_order_given_while_the_world_runs_is_carried_out_at_once() {
        let units = unit("N1", "nato", "truck", m(150.0, 20.0));
        let scripted = run(&format!(
            "{units}{}",
            order(
                "08:05",
                "N1",
                "move",
                &format!("to = \"{}\"", grid(m(260.0, 20.0)))
            )
        ));

        let mut live = World::from_scenario(scenario(&units).expect("the scenario loads"));
        live.advance_to(at("08:05"));
        let before = live.events().len();
        let id = live
            .give(Side::Nato, move_to("N1", m(260.0, 20.0)))
            .expect("the order is taken");
        assert_eq!(id, "N1-1");
        // It is carried out at once: the unit sets off this second.
        let new = &live.events()[before..];
        assert_eq!(new.len(), 1);
        assert_eq!(new[0].at, at("08:05"));
        assert!(
            new[0].text.starts_with("Order N1-1 accepted: N1 moves to "),
            "{}",
            new[0].text
        );
        assert!(live.unit("N1").expect("N1").is_moving());

        // The same order in the script gives the same run.
        live.run();
        assert_eq!(texts(&live), texts(&scripted));
        assert_eq!(
            live.unit("N1").expect("N1").legs,
            scripted.unit("N1").expect("N1").legs
        );
    }

    #[test]
    fn orders_given_while_the_world_runs_get_names_of_their_own() {
        let units = unit("N1", "nato", "truck", m(150.0, 20.0));
        let rest = format!(
            "{units}{}",
            order(
                "08:30",
                "N1",
                "move",
                &format!("to = \"{}\"", grid(m(100.0, 20.0)))
            )
        );
        let mut world = World::from_scenario(scenario(&rest).expect("the scenario loads"));
        world.advance_to(at("08:05"));
        // The script already uses N1-1, so the first free name is N1-2.
        let first = world.give(Side::Nato, move_to("N1", m(390.0, 50.0)));
        assert_eq!(first.expect("taken"), "N1-2");
        // An order the commander names, while the first is under way.
        world.advance_to(at("08:05:03"));
        let mut named = move_to("N1", m(150.0, 20.0));
        named.id = Some("back home".into());
        assert_eq!(
            world.give(Side::Nato, named.clone()).expect("taken"),
            "back home"
        );
        world.advance_to(at("08:05:04"));
        let e = world.give(Side::Nato, named).expect_err("refused");
        assert_eq!(e.to_string(), "order name back home is taken");
        world.run();
        let nato = side_texts(&world, Side::Nato);
        // A new order stops the moving unit where it is and replaces the
        // last, as a scripted order does; the script's own order keeps
        // its name.
        for expected in [
            "Order back home accepted: N1 moves to FE 4815 9302, ",
            "Replaces order N1-2.",
            "Order N1-1 accepted: N1 moves to FE 4810 9302, ",
        ] {
            assert!(nato.iter().any(|t| t.contains(expected)), "{nato:#?}");
        }
    }

    #[test]
    fn an_order_the_engine_cannot_take_is_refused_and_changes_nothing() {
        let rest = format!(
            "{}{}{}arrives = \"08:30\"\n{}{}",
            nato_ways(),
            unit("N1", "nato", "truck", m(150.0, 20.0)),
            unit("N2", "nato", "truck", m(399.0, 50.0)),
            unit("R1", "russia", "tank", m(350.0, 500.0)),
            order("08:01", "N1", "leave", "by = \"Polna east\""),
        );
        let mut world = World::from_scenario(scenario(&rest).expect("the scenario loads"));
        world.advance_to(at("08:00:30"));
        let log = world.events().len();
        let refused = |world: &mut World, side: Side, text: OrderText| {
            world.give(side, text).expect_err("refused").to_string()
        };

        // Another side's unit, or one that does not exist.
        assert_eq!(
            refused(&mut world, Side::Nato, move_to("R1", m(300.0, 500.0))),
            "NATO has no unit called R1"
        );
        assert_eq!(
            refused(
                &mut world,
                Side::Russia,
                OrderText::new("N1", ActionKind::Hold)
            ),
            "Russia has no unit called N1"
        );
        assert_eq!(
            refused(
                &mut world,
                Side::Nato,
                OrderText::new("N9", ActionKind::Hold)
            ),
            "NATO has no unit called N9"
        );
        // A unit that has not come onto the map yet.
        assert_eq!(
            refused(
                &mut world,
                Side::Nato,
                OrderText::new("N2", ActionKind::Hold)
            ),
            "N2 is not on the map yet: it comes onto it at D1 08:30"
        );
        // Mistakes in the order: the scenario's own checks.
        let mut no_way = OrderText::new("N1", ActionKind::Leave);
        no_way.by = Some("the river".into());
        assert_eq!(
            refused(&mut world, Side::Nato, no_way),
            "order N1-2 leaves by \"the river\", which is not one of its side's ways: NATO's ways are \"Polna east\", \"the north edge\""
        );
        let mut off_map = OrderText::new("N1", ActionKind::Move);
        off_map.to = Some("FE 9000 9000".into());
        assert!(refused(&mut world, Side::Nato, off_map).starts_with("order N1-2: "),);
        let mut hold_with_to = move_to("N1", m(100.0, 20.0));
        hold_with_to.action = ActionKind::Hold;
        assert_eq!(
            refused(&mut world, Side::Nato, hold_with_to),
            "order N1-2 holds where the unit stands, so it takes no `to` or `via`"
        );
        let mut slow_watch = OrderText::new("N1", ActionKind::Observe);
        slow_watch.at_least_minutes = Some(30);
        assert_eq!(
            refused(&mut world, Side::Nato, slow_watch),
            "order N1-2 observes where the unit stands, so it takes no `at_least_minutes`"
        );
        let mut instruction = OrderText::new("N1", ActionKind::Hold);
        instruction.on_contact = Some(OnContactText {
            response: Response::Hold,
            withdraw_at: None,
            withdraw_to: None,
        });
        assert_eq!(
            refused(&mut world, Side::Nato, instruction),
            "order N1-2 gives an on_contact instruction, but units do not see or fight each other in this scenario"
        );
        // Nothing changed, and the refused names stay free.
        assert_eq!(world.events().len(), log);
        assert!(!world.unit("N1").expect("N1").is_moving());

        // A unit that has left the map.
        world.advance_to(at("08:10"));
        assert!(world.unit("N1").expect("N1").left.is_some());
        let e = refused(
            &mut world,
            Side::Nato,
            OrderText::new("N1", ActionKind::Hold),
        );
        assert!(
            e.starts_with("N1 left the map by Polna east at D1 08:0"),
            "{e}"
        );
        // After the end.
        world.run();
        assert_eq!(
            refused(
                &mut world,
                Side::Nato,
                OrderText::new("N1", ActionKind::Hold)
            ),
            "the scenario ended at D1 09:00"
        );
    }

    #[test]
    fn a_world_run_a_second_at_a_time_matches_a_run_in_one_go() {
        let rest = format!(
            "{}{}{}{}",
            unit("N1", "nato", "infantry", m(100.0, 100.0)),
            unit("R1", "russia", "infantry", m(330.0, 100.0)),
            order(
                "08:02",
                "N1",
                "move",
                &format!("to = \"{}\"", grid(m(300.0, 100.0)))
            ),
            order(
                "08:02",
                "R1",
                "move",
                &format!("to = \"{}\"", grid(m(120.0, 100.0)))
            ),
        );
        let mut whole = fighting(&rest, 100.0);
        whole.run();
        assert!(whole.contacts().count() > 0, "the units meet");

        let mut stepped = fighting(&rest, 100.0);
        let mut t = stepped.start();
        while !stepped.has_ended() {
            t = t.plus_seconds(1);
            stepped.advance_to(t);
        }
        assert_eq!(texts(&stepped), texts(&whole));
        assert_eq!(stepped.states(), whole.states());
    }

    #[test]
    fn orders_given_at_the_same_moments_give_the_same_run() {
        let rest = format!(
            "{}{}",
            unit("N1", "nato", "infantry", m(100.0, 100.0)),
            unit("R1", "russia", "infantry", m(330.0, 100.0)),
        );
        let mut hold = OrderText::new("R1", ActionKind::Hold);
        hold.on_contact = Some(OnContactText {
            response: Response::Withdraw,
            withdraw_at: None,
            withdraw_to: Some(grid(m(380.0, 560.0))),
        });
        // NATO's commander names an order as the engine would name one of
        // its own.
        let mut back = move_to("N1", m(100.0, 100.0));
        back.id = Some("R1-withdraw-1".into());
        let orders = [
            ("08:01:17", Side::Nato, move_to("N1", m(300.0, 100.0))),
            ("08:01:17", Side::Russia, move_to("R1", m(120.0, 100.0))),
            ("08:04:41", Side::Russia, hold),
            ("08:20:05", Side::Nato, back),
        ];

        // Given while the world runs a second at a time...
        let mut live = fighting(&rest, 100.0);
        let mut t = live.start();
        let mut given = Vec::new();
        while !live.has_ended() {
            for (time, side, text) in &orders {
                if at(time) == t {
                    given.push(live.give(*side, text.clone()));
                }
            }
            t = t.plus_seconds(1);
            live.advance_to(t);
        }
        assert!(given.iter().all(Result::is_ok), "{given:?}");
        assert!(live.contacts().count() > 0, "the units meet");
        assert!(
            texts(&live).iter().any(|t| t.starts_with(
                "Order R1-withdraw-1 accepted: N1 moves to FE 4810 9310 once its contact ends"
            )),
            "the last order waits for the contact to end: {:#?}",
            texts(&live)
        );
        // The engine's own order takes the next free name.
        assert!(
            texts(&live)
                .iter()
                .any(|t| t.starts_with("Order R1-withdraw-2: R1 withdraws to ")),
            "{:#?}",
            texts(&live)
        );

        // ...and given again with the world jumping from one order to the
        // next: the same run.
        let mut again = fighting(&rest, 100.0);
        for (time, side, text) in &orders {
            again.advance_to(at(time));
            again.give(*side, text.clone()).expect("taken");
        }
        again.run();
        assert_eq!(texts(&again), texts(&live));
        assert_eq!(again.states(), live.states());
        assert_eq!(again.sight_spans(), live.sight_spans());
    }

    #[test]
    fn a_unit_off_the_map_is_neither_seen_nor_fought() {
        // R1 waits off the map, 30 m from N1, until 08:30.
        let mut world = fighting(
            &format!(
                "\n[[sides.russia.ways]]\nname = \"Polna east\"\nat = \"{}\"\n{}{}arrives = \"08:30\"\n",
                grid(m(399.0, 50.0)),
                unit("N1", "nato", "infantry", m(370.0, 60.0)),
                unit("R1", "russia", "infantry", m(399.0, 50.0)),
            ),
            200.0,
        );
        world.advance_to(clock::parse("08:29:59").expect("a time"));
        assert_eq!(world.contacts().count(), 0);
        assert!(world.picture(Side::Nato).sightings().is_empty());
        world.advance_to(clock::parse("08:30").expect("a time"));
        let contact = world.contacts().next().expect("a contact once R1 comes");
        assert_eq!(clock::format(contact.opened_at), "D1 08:30");
    }

    // --- Observing, reorganizing and recovery ---------------------------

    /// The valley from 08:00 to `end`, where units see and fight, with
    /// N1, an infantry platoon at 250 m east and 100 m north, and R1, one
    /// 480 m north of it: too far for either to see the other standing
    /// still, as an infantry platoon sees another only within 375 m. Then
    /// `rest`, for orders.
    fn standoff(end: &str, rest: &str) -> World {
        let units = format!(
            "{}{}{rest}",
            unit("N1", "nato", "infantry", m(250.0, 100.0)),
            unit("R1", "russia", "infantry", m(250.0, 580.0)),
        );
        let s = scenario_from(valley(), ("08:00", end), "", &units, true, stats())
            .expect("the scenario loads");
        World::from_scenario(s)
    }

    fn index(world: &World, id: &str) -> usize {
        world
            .units
            .iter()
            .position(|u| u.id == id)
            .expect("the unit")
    }

    /// What a side heard of a unit getting readiness or strength back, or
    /// finishing reorganizing: each moment and entry.
    fn recovery(world: &World, side: Side) -> Vec<(String, String)> {
        world
            .view(Some(side))
            .into_iter()
            .filter(|e| {
                matches!(
                    e.event,
                    Event::ReadinessRecovered { .. }
                        | Event::StrengthRecovered { .. }
                        | Event::ReorganizeFinished { .. }
                )
            })
            .map(|e| (e.time, e.text))
            .collect()
    }

    fn pair(time: &str, text: &str) -> (String, String) {
        (time.to_string(), text.to_string())
    }

    #[test]
    fn a_shaken_unit_gets_its_readiness_back_while_it_holds() {
        let mut world = standoff("11:00", "");
        let n1 = index(&world, "N1");
        world.units[n1].readiness = Readiness::Shaken;
        world.units[n1].strength = Strength::Depleted;
        world.run();
        assert_eq!(
            recovery(&world, Side::Nato),
            vec![
                pair(
                    "D1 09:00",
                    "N1 recovers readiness: now recovering, no longer shaken."
                ),
                pair(
                    "D1 10:00",
                    "N1 recovers readiness: now steady, no longer recovering."
                ),
            ]
        );
        // Holding brings no strength back, and Russia hears nothing.
        let n1 = world.unit("N1").expect("N1");
        assert_eq!(
            (n1.readiness, n1.strength, n1.posture),
            (Readiness::Steady, Strength::Depleted, Posture::Holding)
        );
        assert!(recovery(&world, Side::Russia).is_empty());
        let states: Vec<(String, Readiness)> = world
            .states()
            .iter()
            .filter(|s| s.unit == "N1")
            .map(|s| (clock::format(s.at), s.readiness))
            .collect();
        assert_eq!(
            states,
            vec![
                ("D1 08:00".to_string(), Readiness::Shaken),
                ("D1 09:00".to_string(), Readiness::Recovering),
                ("D1 10:00".to_string(), Readiness::Steady),
            ]
        );
    }

    #[test]
    fn a_unit_that_reorganizes_gets_back_readiness_then_strength() {
        let script = order("08:00", "N1", "reorganize", "");
        let mut world = standoff("13:30", &script);
        let n1 = index(&world, "N1");
        world.units[n1].readiness = Readiness::Shaken;
        world.units[n1].strength = Strength::Depleted;
        world.advance_to(at("08:00"));
        let here = world.grid(world.units[n1].at);
        assert!(
            side_texts(&world, Side::Nato)
                .contains(&format!("Order N1-1 accepted: N1 reorganizes at {here}.")),
            "{:#?}",
            side_texts(&world, Side::Nato)
        );
        assert_eq!(world.units[n1].posture, Posture::Reorganizing);
        world.run();
        assert_eq!(
            recovery(&world, Side::Nato),
            vec![
                pair(
                    "D1 08:30",
                    "N1 recovers readiness: now recovering, no longer shaken."
                ),
                pair(
                    "D1 09:00",
                    "N1 recovers readiness: now steady, no longer recovering."
                ),
                pair(
                    "D1 11:00",
                    "N1 recovers strength: now pressured, no longer depleted."
                ),
                pair(
                    "D1 13:00",
                    "N1 recovers strength: now fresh, no longer pressured."
                ),
                pair(
                    "D1 13:00",
                    &format!("N1 has finished reorganizing: steady and fresh, it holds at {here}.")
                ),
            ]
        );
        let done = world.unit("N1").expect("N1");
        assert_eq!(
            (done.stance, done.posture),
            (Stance::Hold, Posture::Holding)
        );

        // Run a second at a time, it recovers at the same moments.
        let mut stepped = standoff("13:30", &script);
        stepped.units[n1].readiness = Readiness::Shaken;
        stepped.units[n1].strength = Strength::Depleted;
        let mut t = stepped.start();
        while !stepped.has_ended() {
            t = t.plus_seconds(1);
            stepped.advance_to(t);
        }
        assert_eq!(texts(&stepped), texts(&world));
        assert_eq!(stepped.states(), world.states());
    }

    #[test]
    fn a_unit_with_nothing_to_reorganize_holds() {
        let mut world = standoff("09:00", &order("08:10", "N1", "reorganize", ""));
        world.run();
        let n1 = world.unit("N1").expect("N1");
        let here = world.grid(n1.at);
        assert_eq!(
            recovery(&world, Side::Nato),
            vec![pair(
                "D1 08:10",
                &format!("N1 has finished reorganizing: steady and fresh, it holds at {here}.")
            )]
        );
        assert_eq!((n1.stance, n1.posture), (Stance::Hold, Posture::Holding));
    }

    #[test]
    fn moving_loses_the_step_under_way() {
        // Shaken N1 holds from 08:00, but moves 50 m at 08:30: the hour
        // it needs starts again once it gets there. Alone on the map, it
        // is never seen.
        let rest = format!(
            "{}{}",
            unit("N1", "nato", "infantry", m(250.0, 100.0)),
            order(
                "08:30",
                "N1",
                "move",
                &format!("to = \"{}\"", grid(m(250.0, 150.0))),
            )
        );
        let s = scenario_from(valley(), ("08:00", "10:00"), "", &rest, false, stats())
            .expect("the scenario loads");
        let mut world = World::from_scenario(s);
        let n1 = index(&world, "N1");
        world.units[n1].readiness = Readiness::Shaken;
        world.run();
        let arrived = world
            .events()
            .iter()
            .find(|e| matches!(e.event, Event::Arrived { .. }))
            .expect("N1 arrives")
            .at;
        assert!(arrived > at("08:30") && arrived < at("08:35"));
        let recovered: Vec<Time> = world
            .events()
            .iter()
            .filter(|e| matches!(e.event, Event::ReadinessRecovered { .. }))
            .map(|e| e.at)
            .collect();
        assert_eq!(recovered, vec![arrived.plus_minutes(60)]);
    }

    #[test]
    fn a_unit_that_observes_sees_farther_and_does_not_rest() {
        // N1 holds, then observes from 08:10, then holds again from 09:00.
        let mut world = standoff(
            "10:30",
            &format!(
                "{}{}",
                order("08:10", "N1", "observe", ""),
                order("09:00", "N1", "hold", "")
            ),
        );
        let n1 = index(&world, "N1");
        world.units[n1].readiness = Readiness::Shaken;
        world.advance_to(at("08:09"));
        assert!(world.picture(Side::Nato).sightings().is_empty());
        world.advance_to(at("08:10"));
        assert_eq!(world.units[n1].posture, Posture::Observing);
        let here = world.grid(world.units[n1].at);
        assert!(
            side_texts(&world, Side::Nato)
                .contains(&format!("Order N1-1 accepted: N1 observes from {here}.")),
        );
        // Observing, it sees R1 480 m away, if only as suspected: R1
        // stands still in the open, so N1 sees it within 562 m.
        let seen = world
            .events()
            .iter()
            .find_map(|e| match &e.event {
                Event::Seen {
                    watcher,
                    target,
                    sight,
                    ..
                } if watcher == "N1" && target == "R1" => Some((e.at, *sight)),
                _ => None,
            })
            .expect("N1 sees R1");
        assert_eq!(seen, (at("08:10"), Sight::Suspected));
        assert_eq!(
            world.contacts().count(),
            0,
            "a suspected enemy is no contact"
        );
        world.run();
        // It gets readiness back only once it holds again.
        assert_eq!(
            recovery(&world, Side::Nato),
            vec![pair(
                "D1 10:00",
                "N1 recovers readiness: now recovering, no longer shaken."
            )]
        );
    }

    #[test]
    fn a_unit_that_reorganizes_sees_less_far() {
        // As in `meeting`, with R1 shaken. Holding, it sees N1 coming 750
        // m away, and they meet. Reorganizing, it sees N1 only within 375
        // m, and N1 stops 460 m away.
        let shaken = |text: &str| {
            let mut world = fighting(text, 200.0);
            let r1 = index(&world, "R1");
            world.units[r1].readiness = Readiness::Shaken;
            world.run();
            world
        };
        assert_eq!(shaken(&meeting_text("")).contacts().count(), 1);
        let reorganizing =
            meeting_text("").replacen("action = \"hold\"", "action = \"reorganize\"", 1);
        let world = shaken(&reorganizing);
        assert_eq!(world.contacts().count(), 0);
        assert!(world.picture(Side::Russia).sightings().is_empty());
        assert_eq!(world.unit("R1").expect("R1").posture, Posture::Reorganizing);
    }

    #[test]
    fn a_unit_goes_back_to_reorganizing_once_its_contact_ends() {
        // R1, shaken, reorganizes from 08:00. N1 comes within 230 m and
        // they meet; fog from 08:10 parts them. R1 gets its readiness back
        // 30 minutes after the contact ends, not after it started
        // reorganizing.
        let rest = format!(
            "{}{}{}{}\n[[conditions]]\nkind = \"poor_visibility\"\nfrom = \"08:10\"\nuntil = \"09:00\"\n",
            unit("N1", "nato", "infantry", m(250.0, 20.0)),
            unit("R1", "russia", "infantry", m(250.0, 560.0)),
            order(
                "08:00",
                "R1",
                "reorganize",
                "on_contact = { response = \"hold\" }"
            ),
            order(
                "08:01",
                "N1",
                "move",
                &format!(
                    "to = \"{}\"\non_contact = {{ response = \"hold\" }}",
                    grid(m(250.0, 330.0))
                )
            ),
        );
        let mut world = fighting(&rest, 200.0);
        let r1 = index(&world, "R1");
        world.units[r1].readiness = Readiness::Shaken;
        world.run();
        let contact = world.contacts().next().expect("a contact");
        assert!(contact.opened_at < at("08:10"));
        let ended = contact.ended_at.expect("the contact ends");
        assert!(ended < at("08:20"));
        assert_eq!(
            recovery(&world, Side::Russia),
            vec![(
                clock::format(ended.plus_minutes(30)),
                "R1 recovers readiness: now recovering, no longer shaken.".to_string()
            )]
        );
        let r1 = world.unit("R1").expect("R1");
        assert_eq!(
            (r1.stance, r1.posture),
            (Stance::Reorganize, Posture::Reorganizing)
        );
    }

    #[test]
    fn a_broken_unit_still_reorganizes_where_it_fell_back_to() {
        // As in the test of a broken unit holding where it fell back to,
        // but the order that reaches N1 while it falls back is to
        // reorganize: it waits until N1 gets there, then starts.
        let mut world = fighting(
            &format!(
                "{}{}{}{}{}{FOG}",
                unit("N1", "nato", "infantry", m(250.0, 20.0)),
                unit("R1", "russia", "infantry", m(250.0, 400.0)),
                order(
                    "08:00",
                    "R1",
                    "hold",
                    "on_contact = { response = \"hold\" }"
                ),
                order(
                    "08:01",
                    "N1",
                    "move",
                    &format!(
                        "to = \"{}\"\non_contact = {{ response = \"withdraw\" }}",
                        grid(m(250.0, 500.0))
                    )
                ),
                order("08:11", "N1", "reorganize", ""),
            ),
            200.0,
        );
        world.advance_to(at("08:10"));
        let n1 = index(&world, "N1");
        assert!(world.units[n1].falling_back, "N1 is not falling back");
        world.units[n1].strength = Strength::Broken;
        world.run();
        let nato = side_texts(&world, Side::Nato);
        assert!(
            nato.iter().any(|t| t.starts_with(
                "Order N1-2 accepted: N1 reorganizes where it stops once its contact ends;"
            )),
            "{nato:#?}"
        );
        assert!(!nato.iter().any(|t| t.contains("was closed")), "{nato:#?}");
        let n1 = world.unit("N1").expect("N1");
        assert!(!n1.is_moving());
        assert_eq!(n1.stance, Stance::Reorganize);
        assert_eq!(n1.posture, Posture::Reorganizing);
    }
}
