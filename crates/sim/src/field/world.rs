// SPDX-License-Identifier: AGPL-3.0-or-later
//! Units moving on a terrain map, the orders that move them, and the
//! event log.
//!
//! A moving unit keeps its route and the moment it set off, so where it
//! is can be worked out at any second without ticking through the time in
//! between. The engine wakes only when something happens: an order
//! arrives, the weather changes, a unit reaches a river crossing or
//! arrives, the scenario ends.
//!
//! **Interpretations**, listed for review in `crates/README.md`:
//!
//! - A new order for a moving unit stops it where it is, and the new
//!   order starts from there at once.
//! - The weather when an order starts holds for the whole move, as with
//!   the movement aid in the sector rules.
//! - Units do not see, block or fight each other yet. Sight and contact
//!   come in the next step of the plan.

use std::collections::BTreeMap;

use olive_drab_terrain::Point;
use olive_drab_terrain::query::distance_m;
use serde::Serialize;

use super::route::{Description, Mover, Route, distance, duration};
use super::scenario::{Action, Order, Scenario, short_ref};
use crate::clock::{self, Time};
use crate::events::{Visibility, capitalized, list};
use crate::rules::ConditionKind;
use crate::units::{Side, UnitId};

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
    /// Every move it has made, in order. A move stopped by a new order,
    /// or still going when the scenario ended, is cut where it stopped.
    pub legs: Vec<Leg>,
    /// The token of the move it is making now, the last leg.
    moving: Option<u64>,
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
    /// The whole route, as planned when the order was given.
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
}

/// One entry in the log.
#[derive(Clone, Debug, Serialize)]
pub struct Entry {
    /// Position in the log, from 1.
    pub seq: u64,
    /// The moment, in seconds since 00:00 on Day 1.
    pub at: Time,
    /// The same moment as text, such as `D1 08:30`.
    pub time: String,
    pub to: Visibility,
    /// The entry in words.
    pub text: String,
    pub event: Event,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Event {
    ScenarioStarted {
        name: String,
        map: String,
        ends: String,
    },
    SideBriefed {
        side: Side,
        name: String,
        /// Each unit and where it stands, such as `N1 at FE 5374 9773`.
        units: Vec<String>,
    },
    ConditionStarted {
        condition: ConditionKind,
    },
    ConditionEnded {
        condition: ConditionKind,
    },
    MoveOrdered {
        order: String,
        unit: UnitId,
        to: String,
        via: Vec<String>,
        distance_m: u32,
        takes: String,
        arrives: String,
        /// The ground it mostly covers, such as `2.1 km on road 653`.
        route: String,
        /// Each river or lake it crosses and how, in order.
        crossings: Vec<String>,
        /// Where it stops, when that is short of where it was sent.
        stops_short: Option<String>,
        replaces: Option<String>,
    },
    HoldOrdered {
        order: String,
        unit: UnitId,
        at: String,
        replaces: Option<String>,
    },
    /// A move order for a unit already where it was sent, or already as
    /// near as it can get.
    AlreadyThere {
        order: String,
        unit: UnitId,
        at: String,
        to: String,
        /// How far it is from where it was sent, when that is as near
        /// as it can get.
        short_by: Option<String>,
        replaces: Option<String>,
    },
    OrderReturned {
        order: String,
        unit: UnitId,
        reason: String,
    },
    Crossed {
        unit: UnitId,
        order: String,
        /// Such as `crossed the Marycha by the bridge on road 653`.
        crossing: String,
        at: String,
    },
    Arrived {
        unit: UnitId,
        order: String,
        at: String,
        /// How far short of where it was sent, when it could get no
        /// nearer.
        short_by: Option<String>,
    },
    ScenarioEnded {
        /// Units still moving.
        moving: Vec<UnitId>,
    },
}

impl Event {
    /// The unit the event is about, if it is about one.
    pub fn unit(&self) -> Option<&str> {
        match self {
            Event::MoveOrdered { unit, .. }
            | Event::HoldOrdered { unit, .. }
            | Event::AlreadyThere { unit, .. }
            | Event::OrderReturned { unit, .. }
            | Event::Crossed { unit, .. }
            | Event::Arrived { unit, .. } => Some(unit),
            _ => None,
        }
    }

    /// The event in words.
    pub fn describe(&self) -> String {
        match self {
            Event::ScenarioStarted { name, map, ends } => {
                format!("Scenario \"{name}\" starts on the {map} terrain map. It ends at {ends}.")
            }
            Event::SideBriefed { side, name, units } => {
                format!("{side}: {name}. Units {}.", list(units))
            }
            Event::ConditionStarted { condition } => {
                format!("{} begins.", capitalized(condition.label()))
            }
            Event::ConditionEnded { condition } => {
                format!("{} ends.", capitalized(condition.label()))
            }
            Event::MoveOrdered {
                order,
                unit,
                to,
                via,
                distance_m,
                takes,
                arrives,
                route,
                crossings,
                stops_short,
                replaces,
            } => {
                let mut text = format!("Order {order} accepted: {unit} moves to {to}");
                if !via.is_empty() {
                    text += &format!(" by way of {}", via.join(", then "));
                }
                text += &format!(
                    ", {} in {takes}, arriving at {arrives}.",
                    distance(f64::from(*distance_m))
                );
                if !route.is_empty() {
                    text += &format!(" Route: {route}.");
                }
                if !crossings.is_empty() {
                    text += &format!(" It {}.", crossings.join(", then "));
                }
                if let Some(s) = stops_short {
                    text += &format!(" {s}.");
                }
                if let Some(r) = replaces {
                    text += &format!(" Replaces order {r}.");
                }
                text
            }
            Event::HoldOrdered {
                order,
                unit,
                at,
                replaces,
            } => {
                let mut text = format!("Order {order} accepted: {unit} holds at {at}.");
                if let Some(r) = replaces {
                    text += &format!(" It stops there. Replaces order {r}.");
                }
                text
            }
            Event::AlreadyThere {
                order,
                unit,
                at,
                to,
                short_by,
                replaces,
            } => {
                let mut text = match short_by {
                    None => format!("Order {order} accepted: {unit} is already at {to}."),
                    Some(short) => format!(
                        "Order {order} accepted: {unit} stays at {at}, {short} from {to}: it can get no nearer."
                    ),
                };
                if let Some(r) = replaces {
                    text += &format!(" Replaces order {r}.");
                }
                text
            }
            Event::OrderReturned {
                order,
                unit,
                reason,
            } => format!("Order {order} for {unit} returned: {reason}."),
            Event::Crossed {
                unit, crossing, at, ..
            } => format!("{unit} {crossing} at {at}."),
            Event::Arrived {
                unit,
                order,
                at,
                short_by,
            } => match short_by {
                None => format!("{unit} arrived at {at}, completing order {order}."),
                Some(short) => format!(
                    "{unit} stopped at {at}, {short} short of where order {order} sent it: it can get no nearer."
                ),
            },
            Event::ScenarioEnded { moving } => {
                if moving.is_empty() {
                    "The scenario ends.".to_string()
                } else {
                    format!("The scenario ends. Still moving: {}.", moving.join(", "))
                }
            }
        }
    }
}

#[derive(Clone, Debug)]
enum Wake {
    End,
    Condition {
        kind: ConditionKind,
        starts: bool,
    },
    Script(usize),
    Crossing {
        unit: usize,
        token: u64,
        crossing: String,
    },
    Arrive {
        unit: usize,
        token: u64,
    },
}

/// A scenario on a terrain map, running.
pub struct World {
    scenario: Scenario,
    now: Time,
    units: Vec<Unit>,
    queue: BTreeMap<(Time, u64), Wake>,
    queue_seq: u64,
    next_token: u64,
    log: Vec<Entry>,
    ended: bool,
}

impl World {
    /// Sets up a scenario: places the units and schedules the script.
    pub fn from_scenario(scenario: Scenario) -> World {
        let units = scenario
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
            })
            .collect();
        let mut world = World {
            now: scenario.start,
            units,
            queue: BTreeMap::new(),
            queue_seq: 0,
            next_token: 0,
            log: Vec::new(),
            ended: false,
            scenario,
        };

        // The end comes first at its moment, then the weather, then
        // orders.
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
        for side in Side::BOTH {
            let units = world
                .units
                .iter()
                .filter(|u| u.side == side)
                .map(|u| format!("{} at {}", u.id, world.grid(u.at)))
                .collect();
            let briefing = Event::SideBriefed {
                side,
                name: world.scenario.sides[&side].clone(),
                units,
            };
            world.log(Visibility::Side(side), briefing);
        }
        world
    }

    /// Runs the scenario to its end.
    pub fn run(&mut self) {
        self.advance_to(self.scenario.end);
    }

    /// Processes everything scheduled up to and including the moment `t`.
    pub fn advance_to(&mut self, t: Time) {
        while !self.ended {
            let Some((&(at, _), _)) = self.queue.first_key_value() else {
                break;
            };
            if at > t {
                break;
            }
            self.now = at;
            let (_, wake) = self.queue.pop_first().expect("checked above");
            self.handle(wake);
        }
        if !self.ended && t > self.now {
            self.now = t.min(self.scenario.end);
        }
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

    pub fn units(&self) -> impl Iterator<Item = &Unit> {
        self.units.iter()
    }

    pub fn unit(&self, id: &str) -> Option<&Unit> {
        self.units.iter().find(|u| u.id == id)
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

    fn schedule(&mut self, at: Time, wake: Wake) {
        self.queue.insert((at, self.queue_seq), wake);
        self.queue_seq += 1;
    }

    fn log(&mut self, to: Visibility, event: Event) {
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
            Wake::Script(i) => {
                let order = self.scenario.orders[i].order.clone();
                self.order(order);
            }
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
        }
    }

    /// The weather now: the worst slowing of all conditions in force.
    fn weather(&self) -> super::stats::Weather {
        let now = self.now;
        self.scenario.stats.weather_of(
            self.scenario
                .conditions
                .iter()
                .filter(|c| c.active_at(now))
                .map(|c| c.kind),
        )
    }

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
        u.at = end;
        u.moving = None;
        let (id, side) = (u.id.clone(), u.side);
        let event = Event::Arrived {
            unit: id,
            order,
            at: self.grid(end),
            short_by: short,
        };
        self.log(Visibility::Side(side), event);
    }

    /// Stops a unit where it is now. Returns the order it was carrying
    /// out, if it was moving.
    fn stop(&mut self, unit: usize) -> Option<String> {
        let now = self.now;
        let u = &mut self.units[unit];
        u.moving?;
        let leg = u.legs.last_mut().expect("a moving unit has a leg");
        let here = leg.position(now);
        leg.route = leg.route.until(f64::from(now.seconds_since(leg.start)));
        u.at = here;
        u.moving = None;
        Some(leg.order.clone())
    }

    fn order(&mut self, order: Order) {
        let unit = self
            .units
            .iter()
            .position(|u| u.id == order.unit)
            .expect("the scenario checked the unit");
        // A move that ends this very second ends before the new order.
        if let Some(leg) = self.units[unit].current()
            && leg.end() <= self.now
        {
            self.arrive(unit);
        }
        let side = self.units[unit].side;
        let replaces = self.stop(unit);
        let here = self.units[unit].at;
        let Order {
            id,
            action,
            unit: name,
            ..
        } = order;
        match action {
            Action::Hold => {
                let event = Event::HoldOrdered {
                    order: id,
                    unit: name,
                    at: self.grid(here),
                    replaces,
                };
                self.log(Visibility::Side(side), event);
            }
            Action::Move {
                to,
                via,
                at_least_minutes,
            } => match self.plan(unit, here, &via, to, at_least_minutes) {
                Err(reason) => {
                    let event = Event::OrderReturned {
                        order: id,
                        unit: name,
                        reason,
                    };
                    self.log(Visibility::Side(side), event);
                }
                Ok((route, _)) if route.length_m() < 1.0 => {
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
                Ok((route, description)) => {
                    let leg = Leg {
                        order: id,
                        start: self.now,
                        planned: route.clone(),
                        route,
                    };
                    self.set_off(unit, leg, to, &via, &description, replaces);
                }
            },
        }
    }

    /// Finds a unit's route in the weather of the moment.
    fn plan(
        &self,
        unit: usize,
        here: Point,
        via: &[Point],
        to: Point,
        at_least_minutes: Option<u32>,
    ) -> Result<(Route, Description), String> {
        let s = &self.scenario;
        let kind = s
            .stats
            .unit_type(&self.units[unit].kind)
            .expect("the scenario checked the unit type");
        let mover = Mover::new(&s.map, &s.stats, kind, self.weather());
        let mut route = mover.route(here, via, to)?;
        if let Some(minutes) = at_least_minutes {
            route.slow_to(f64::from(minutes) * 60.0);
        }
        let description = mover.describe(&route, &s.terrain);
        Ok((route, description))
    }

    /// Starts a unit on a move.
    fn set_off(
        &mut self,
        unit: usize,
        leg: Leg,
        to: Point,
        via: &[Point],
        description: &Description,
        replaces: Option<String>,
    ) {
        self.next_token += 1;
        let token = self.next_token;
        let end = leg.end();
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
            arrives: clock::format(end),
            route: description.mostly(3),
            crossings: description.crossings.iter().map(|c| c.planned()).collect(),
            stops_short,
            replaces,
        };
        let side = self.units[unit].side;
        self.log(Visibility::Side(side), event);

        for c in &description.crossings {
            let at = self.now.plus_seconds(c.at_s.round() as u32);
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

    /// Ends the scenario. Units still moving stop where they are.
    fn finish(&mut self) {
        let mut moving = Vec::new();
        for unit in 0..self.units.len() {
            if let Some(leg) = self.units[unit].current()
                && leg.end() <= self.now
            {
                self.arrive(unit);
            }
            if self.stop(unit).is_some() {
                moving.push(self.units[unit].id.clone());
            }
        }
        self.log(Visibility::Public, Event::ScenarioEnded { moving });
        self.ended = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::field::testmap::{m, stats, valley};

    /// A point's grid reference to the metre.
    fn grid(p: Point) -> String {
        valley().frame().grid_ref(p, 5)
    }

    fn unit(id: &str, side: &str, kind: &str, at: Point) -> String {
        format!(
            "[[units]]\nid = \"{id}\"\nname = \"{id} of the test\"\nside = \"{side}\"\ntype = \"{kind}\"\nat = \"{}\"\n",
            grid(at)
        )
    }

    fn scenario(rest: &str) -> crate::Result<Scenario> {
        let text = format!(
            "name = \"Valley test\"\nterrain = \"unused\"\nstats = \"unused\"\nstart = \"08:00\"\nend = \"09:00\"\n\n[sides.nato]\nname = \"Blue force\"\n\n[sides.russia]\nname = \"Red force\"\n\n{rest}"
        );
        Scenario::parse_on(&text, valley(), stats())
    }

    fn run(rest: &str) -> World {
        let mut world = World::from_scenario(scenario(rest).expect("the scenario loads"));
        world.run();
        world
    }

    fn texts(world: &World) -> Vec<String> {
        world.events().iter().map(|e| e.text.clone()).collect()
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
}
