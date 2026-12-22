// SPDX-License-Identifier: AGPL-3.0-or-later
//! What an order would do, before it is given.
//!
//! A commander who makes an order up wants to know what the unit would do
//! with it: which way it would go and when it would get there, which
//! reported enemy it would pass, whether it could take the objective at the
//! end, where it would fall back to, what it would recover and when, or why
//! the order would come back. An order and its preview are worked out by the
//! same code, [`Scenario::plan`], [`super::retreat`] and
//! [`super::recovery`], so they agree unless something changes in between.
//!
//! Finding a route across the map takes a second or so, and a world that
//! runs has no second to spare. So a preview comes in two steps.
//! [`World::draft`] checks the order and takes what the answer needs from
//! the world, in a moment. [`Draft::preview`] then works the answer out, on
//! another thread if need be, while the world runs on.
//!
//! **What a side is told.** A preview goes by what the unit's side knows:
//! its own units, the public state of the objectives, and its own reports of
//! the enemy, where they put it. So it can be wrong where the reports are.
//!
//! **Where the unit would fall back from.** In a contact, from where it
//! stands; otherwise from where the order takes it. Out of contact nobody
//! knows yet which enemy it would fight there, so it gets away from every
//! enemy unit reported within [`ABOUT`] times `fall_back_m` (S9) of that
//! place.

use std::sync::Arc;

use olive_drab_terrain::Point;
use olive_drab_terrain::query::distance_m;

use super::control::{CannotTake, Objective};
use super::log::ContactId;
use super::recovery::Recovery;
use super::retreat::{Known, Retreat, along};
use super::route::{Description, Mover, Route, distance};
use super::scenario::{Action, Order, OrderText, Scenario, short_ref};
use super::stats::Weather;
use super::world::{Stance, World};
use crate::clock::Time;
use crate::judgment::Sight;
use crate::units::{Side, Strength, UnitId};

/// An enemy unit is about a place when its report puts it no farther from
/// it than this many times `fall_back_m` (S9).
pub const ABOUT: f64 = 3.0;

/// The move an order to move or to leave the map comes to.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Plan {
    /// Where the order sends the unit.
    pub(super) to: Point,
    pub(super) route: Route,
    pub(super) description: Description,
}

impl Scenario {
    /// Where an order to move or to leave the map takes a unit of a side
    /// that sets off from `here`, by a `mover` of its type, or why the
    /// order comes back.
    pub(super) fn plan(
        &self,
        mover: &Mover<'_>,
        side: Side,
        here: Point,
        action: &Action,
    ) -> Result<Plan, String> {
        let (to, via, at_least_minutes, way) = match action {
            Action::Move {
                to,
                via,
                at_least_minutes,
            } => (*to, via, at_least_minutes, None),
            Action::Leave {
                by,
                via,
                at_least_minutes,
            } => {
                let way = self.ways[&side]
                    .iter()
                    .find(|w| w.name == *by)
                    .expect("the scenario checked the way");
                (way.nearest(here), via, at_least_minutes, Some(by))
            }
            Action::Hold | Action::Observe | Action::Reorganize | Action::Instruct => {
                unreachable!("the unit goes nowhere")
            }
        };
        let mut route = mover.route(here, via, to)?;
        if let Some(way) = way
            && !route.reached
        {
            return Err(format!(
                "it can get no nearer than {} to {way}, at {}, so it cannot leave the map there",
                distance(distance_m(route.end(), to)),
                short_ref(&self.terrain, to)
            ));
        }
        if let Some(minutes) = at_least_minutes {
            route.slow_to(f64::from(*minutes) * 60.0);
        }
        let description = mover.describe(&route, &self.terrain);
        Ok(Plan {
            to,
            route,
            description,
        })
    }
}

/// An order a side's commander may give now, and all that its preview needs
/// of the world.
#[derive(Clone)]
pub struct Draft {
    scenario: Arc<Scenario>,
    side: Side,
    order: Order,
    /// The unit's type.
    kind: String,
    weather: Weather,
    starts: Starts,
    /// Where the unit is once the order starts, and the ground it has
    /// covered by then.
    here: Point,
    came: Vec<Point>,
    /// The enemy units its side takes to be in its contact, while it
    /// stands in one.
    fighting: Option<Vec<Known>>,
    /// Every enemy unit its side knows of.
    known: Vec<Known>,
    /// The other units of its side on the map.
    friends: Vec<(UnitId, Point)>,
    objectives: Vec<Objective>,
    /// What would keep it from taking an objective, wherever it is.
    cannot_take: Option<CannotTake>,
    recovery: Option<Recovery>,
}

/// When an order starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Starts {
    /// At once.
    Now,
    /// Once the unit's contact ends.
    AfterContact(ContactId),
    /// Once the unit is out of its contact and has got where it is falling
    /// back to, which it does at this moment.
    OnceBack(Time),
}

/// What an order would do, as far as the unit's side knows.
#[derive(Clone, Debug, PartialEq)]
pub struct Preview {
    pub starts: Starts,
    /// Where the unit sets off from, or stands.
    pub from: Point,
    pub goes: Goes,
    /// The objectives the unit would stand on once it is where the order
    /// takes it, each by its place in [`super::control::Control::objectives`].
    pub objectives: Vec<usize>,
    /// Why it couldn't take them, if it couldn't.
    pub cannot_take: Option<CannotTake>,
    /// Where it would fall back to. `None` when the question doesn't arise:
    /// in a scenario without contact, once it has left the map, and while it
    /// is falling back already.
    pub fall_back: Option<FallBack>,
    /// For an order to stand, what the unit could count on to recover by
    /// it. `None` when it has nothing to recover, and while it is in a
    /// contact that it isn't falling back from, since nobody knows when
    /// that ends.
    pub recovery: Option<Recovery>,
}

/// Where an order takes its unit.
#[derive(Clone, Debug, PartialEq)]
pub enum Goes {
    /// Nowhere: it is an order to stand, or only gives new instructions.
    Nowhere,
    /// Nowhere: the order comes back, for this reason.
    ComesBack(String),
    /// Nowhere: the unit is there already or, by so many metres, as near as
    /// it can get.
    There {
        short_by_m: Option<f64>,
    },
    Moves(Way),
}

/// The way a move would take.
#[derive(Clone, Debug, PartialEq)]
pub struct Way {
    pub route: Route,
    /// The ground it mostly covers, such as `2.1 km on road 653`.
    pub ground: String,
    /// Each river or lake it crosses and how, in order, such as `crosses
    /// the Marycha by the bridge on road 653`.
    pub crossings: Vec<String>,
    /// How far from where the order sends it the unit stops, in metres, when
    /// it can get no nearer.
    pub short_by_m: Option<f64>,
    /// The enemy units its side knows of that it passes within `fall_back_m`
    /// of (S9), in the order it passes them.
    pub passes: Vec<Passing>,
}

/// An enemy unit that a route passes, where its report puts it.
#[derive(Clone, Debug, PartialEq)]
pub struct Passing {
    /// The side's label for it.
    pub enemy: String,
    /// How near the route comes to it, in metres.
    pub m: f64,
}

/// Where a unit would fall back to.
#[derive(Clone, Debug, PartialEq)]
pub struct FallBack {
    pub from: Point,
    /// The route it would take, unless nowhere is safe.
    pub route: Option<Route>,
    /// Why it would go there, or why nowhere is safe, in words.
    pub why: String,
}

impl World {
    /// Checks an order that a side's commander may give now, and takes what
    /// its preview needs. Nothing changes in the world. An order that the
    /// engine would refuse ([`World::give`]) is refused here for the same
    /// reason.
    pub fn draft(&self, side: Side, text: OrderText) -> crate::Result<Draft> {
        let (unit, order) = self.read(side, text)?;
        let u = &self.units[unit];
        let falling_back = u.current().filter(|_| u.falling_back);
        let starts = match (&order.action, falling_back, u.contact) {
            (Action::Instruct, ..) => Starts::Now,
            (_, Some(leg), _) => Starts::OnceBack(leg.end()),
            (Action::Hold, None, _) | (_, None, None) => Starts::Now,
            (_, None, Some(contact)) => Starts::AfterContact(contact),
        };
        // New instructions leave a move be: the unit gets where it is
        // going. So does one that falls back, before the order starts.
        let until = match (&order.action, falling_back) {
            (Action::Instruct, _) => u.current(),
            (_, leg) => leg,
        }
        .map_or(self.now, |leg| leg.end().max(self.now));
        let stands = matches!(
            order.action,
            Action::Hold | Action::Observe | Action::Reorganize
        );
        // It rests once it is out of its contact: nobody knows when that is,
        // unless it is falling back from it.
        let rests = stands && (u.contact.is_none() || falling_back.is_some());
        let recovery = rests
            .then(|| self.would_recover(u, Stance::of(&order.action), until))
            .flatten();
        let in_play = self.objectives_in_play();
        Ok(Draft {
            scenario: Arc::clone(&self.scenario),
            side,
            kind: u.kind.clone(),
            weather: self.weather(),
            starts,
            here: u.position(until),
            came: u.came(until),
            fighting: (u.contact.is_some() && falling_back.is_none())
                .then(|| self.fighting_as_known(u)),
            known: self.known_enemies(side, Sight::Suspected),
            friends: self.friends_of(unit),
            objectives: if in_play {
                self.control().objectives.clone()
            } else {
                Vec::new()
            },
            cannot_take: if !self.unit_type(unit).holds_ground {
                Some(CannotTake::HoldsNoGround)
            } else if u.strength == Strength::Broken {
                Some(CannotTake::Broken)
            } else {
                None
            },
            recovery,
            order,
        })
    }
}

impl Draft {
    /// The scenario of the world it was drawn up in.
    pub fn scenario(&self) -> &Scenario {
        &self.scenario
    }

    /// What the order would do. This can take a second or two for a long
    /// route.
    pub fn preview(&self) -> Preview {
        let s = &*self.scenario;
        let kind = s
            .stats
            .unit_type(&self.kind)
            .expect("the scenario checked the unit type");
        let mover = Mover::new(&s.map, &s.stats, kind, self.weather);
        let goes = match &self.order.action {
            action @ (Action::Move { .. } | Action::Leave { .. }) => {
                match s.plan(&mover, self.side, self.here, action) {
                    Err(reason) => Goes::ComesBack(reason),
                    Ok(plan) => self.goes(plan),
                }
            }
            _ => Goes::Nowhere,
        };
        let route = match &goes {
            Goes::Moves(way) => Some(&way.route),
            _ => None,
        };
        let end = route.map_or(self.here, Route::end);
        let leaves = matches!(self.order.action, Action::Leave { .. })
            && !matches!(goes, Goes::ComesBack(_));
        let hold_m = s.stats.control.hold_m;
        let objectives: Vec<usize> = self
            .objectives
            .iter()
            .enumerate()
            .filter(|(_, o)| !leaves && distance_m(o.at, end) <= hold_m)
            .map(|(i, _)| i)
            .collect();
        Preview {
            starts: self.starts,
            from: self.here,
            cannot_take: self.cannot_take.filter(|_| !objectives.is_empty()),
            objectives,
            fall_back: self.fall_back(&mover, route, leaves),
            recovery: self.recovery.clone(),
            goes,
        }
    }

    /// Where a plan takes the unit.
    fn goes(&self, plan: Plan) -> Goes {
        let Plan {
            to,
            route,
            description,
        } = plan;
        let short_by_m = (!route.reached).then(|| distance_m(route.end(), to));
        if route.length_m() < 1.0 {
            return Goes::There { short_by_m };
        }
        let near = self.scenario.stats.contact.fall_back_m;
        let points: Vec<Point> = along(&route).collect();
        let mut passes: Vec<(usize, Passing)> = self
            .known
            .iter()
            .filter_map(|(enemy, at)| {
                let first = points.iter().position(|p| distance_m(*p, *at) <= near)?;
                let m = points
                    .iter()
                    .map(|p| distance_m(*p, *at))
                    .fold(f64::INFINITY, f64::min);
                let enemy = enemy.clone();
                Some((first, Passing { enemy, m }))
            })
            .collect();
        passes.sort_by_key(|(first, _)| *first);
        Goes::Moves(Way {
            ground: description.mostly(3),
            crossings: description.crossings.iter().map(|c| c.planned()).collect(),
            short_by_m,
            passes: passes.into_iter().map(|(_, p)| p).collect(),
            route,
        })
    }

    /// Where the unit would fall back to: from where it stands in its
    /// contact, or from the end of the `route` the order sends it on.
    fn fall_back(
        &self,
        mover: &Mover<'_>,
        route: Option<&Route>,
        leaves: bool,
    ) -> Option<FallBack> {
        let s = &*self.scenario;
        if s.contact.is_none() || matches!(self.starts, Starts::OnceBack(_)) {
            return None;
        }
        let reach = s.stats.contact.fall_back_m;
        let friends = self.friends.clone();
        let retreat = match &self.fighting {
            Some(fighting) => Retreat::new(
                self.here,
                self.came.clone(),
                fighting.clone(),
                self.known.clone(),
                friends,
            ),
            None if leaves => return None,
            None => {
                let mut came = self.came.clone();
                came.extend(route.into_iter().flat_map(|r| r.points.iter().copied()));
                let end = route.map_or(self.here, Route::end);
                Retreat {
                    here: end,
                    came,
                    from: self
                        .known
                        .iter()
                        .filter(|(_, at)| distance_m(end, *at) <= ABOUT * reach)
                        .cloned()
                        .collect(),
                    enemies: self.known.clone(),
                    friends,
                }
            }
        };
        let told = self.order.on_contact.as_ref().and_then(|c| c.withdraw_to);
        let from = retreat.here;
        Some(match retreat.way_out(mover, &s.terrain, reach, told) {
            Ok(way) => FallBack {
                from,
                route: Some(way.route),
                why: way.why,
            },
            Err(no_way) => FallBack {
                from,
                route: None,
                why: no_way.reason(reach, |p| short_ref(&s.terrain, p)),
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use olive_drab_terrain::Tier;

    use super::*;
    use crate::clock;
    use crate::field::log::Event;
    use crate::field::scenario::{ActionKind, OnContactText};
    use crate::field::testmap::{
        grid, m, nato_ways, scenario_from, scenario_on, stats, unit, valley, with_sites,
    };
    use crate::orders::Response;
    use crate::units::Readiness;

    fn at(time: &str) -> Time {
        clock::parse(time).expect("a time")
    }

    /// Units see and fight each other from 08:00 to 20:00, and fall back
    /// 200 m.
    fn world(rest: &str) -> World {
        let mut stats = stats();
        stats.contact.fall_back_m = 200.0;
        let day = ("08:00", "20:00");
        World::from_scenario(
            scenario_from(valley(), day, "", rest, true, stats).expect("the scenario loads"),
        )
    }

    fn order(unit: &str, action: ActionKind) -> OrderText {
        OrderText::new(unit, action)
    }

    fn move_to(unit: &str, to: Point) -> OrderText {
        let mut text = order(unit, ActionKind::Move);
        text.to = Some(grid(to));
        text
    }

    fn preview(world: &World, side: Side, text: &OrderText) -> Preview {
        world
            .draft(side, text.clone())
            .expect("the order can be given")
            .preview()
    }

    fn way(preview: &Preview) -> &Way {
        match &preview.goes {
            Goes::Moves(way) => way,
            other => panic!("it goes nowhere: {other:?}"),
        }
    }

    /// Runs the world a second at a time until `done`.
    fn until(world: &mut World, what: &str, done: impl Fn(&World) -> bool) {
        while !done(world) {
            assert!(!world.has_ended(), "never: {what}");
            world.advance_to(world.now().plus_seconds(1));
        }
    }

    #[test]
    fn a_move_goes_the_way_its_preview_said() {
        let mut world = world(&format!(
            "{}{}",
            nato_ways(),
            unit("N1", "nato", "truck", m(150.0, 20.0))
        ));
        world.advance_to(at("08:05"));
        let mut text = move_to("N1", m(260.0, 20.0));
        text.via = vec![grid(m(180.0, 80.0))];
        text.at_least_minutes = Some(4);
        let before = (world.events().len(), world.now());
        let here = world.unit("N1").expect("N1").at;
        let shown = preview(&world, Side::Nato, &text);
        assert_eq!((world.events().len(), world.now()), before);
        assert_eq!((shown.starts, shown.from), (Starts::Now, here));
        let way = way(&shown).clone();
        assert_eq!(
            way.crossings,
            ["crosses the Marycha by the bridge on Polna"]
        );
        assert_eq!((way.short_by_m, way.passes.len()), (None, 0));
        assert!((way.route.seconds() - 240.0).abs() < 1.0);

        world.give(Side::Nato, text).expect("taken");
        let leg = world.unit("N1").expect("N1").current().expect("it moves");
        assert_eq!(leg.planned, way.route);
        let said = &world.events().last().expect("an entry").text;
        assert!(said.contains(&way.ground), "{said}\n{}", way.ground);
        assert!(said.contains(&way.crossings[0]), "{said}");

        // A moving unit sets off from where it is by then.
        world.advance_to(at("08:06"));
        let here = world.unit("N1").expect("N1").position(world.now());
        let leave = {
            let mut text = order("N1", ActionKind::Leave);
            text.by = Some("Polna east".into());
            text
        };
        let shown = preview(&world, Side::Nato, &leave);
        assert_eq!(shown.from, here);
        assert_eq!(shown.fall_back, None, "it is off the map by then");
        let end = shown.goes.clone();
        world.give(Side::Nato, leave).expect("taken");
        let leg = world.unit("N1").expect("N1").current().expect("it moves");
        assert!(matches!(end, Goes::Moves(w) if w.route == leg.planned));
    }

    #[test]
    fn a_preview_says_why_an_order_would_come_back_or_change_nothing() {
        let mut world = world(&format!(
            "{}{}{}{}",
            nato_ways(),
            unit("N1", "nato", "truck", m(150.0, 20.0)),
            unit("N2", "nato", "infantry", m(20.0, 580.0)),
            unit("N3", "nato", "patrol-boat", m(340.0, 240.0)),
        ));
        world.advance_to(at("08:05"));
        // Refused as `give` refuses it, and nothing changes.
        for text in [
            order("N9", ActionKind::Hold),
            order("R1", ActionKind::Hold),
            order("N1", ActionKind::Move),
            {
                let mut text = move_to("N1", m(260.0, 20.0));
                text.to = Some("somewhere".into());
                text
            },
        ] {
            let before = world.events().len();
            let refused = world
                .draft(Side::Nato, text.clone())
                .map(|_| ())
                .expect_err("refused");
            let given = world.give(Side::Nato, text).expect_err("refused");
            assert_eq!(refused.to_string(), given.to_string());
            assert_eq!(world.events().len(), before);
        }

        // Taken, but it comes back: a boat on the lake can't get to the
        // road.
        let mut text = order("N3", ActionKind::Leave);
        text.by = Some("Polna east".into());
        let shown = preview(&world, Side::Nato, &text);
        world.give(Side::Nato, text).expect("taken");
        let reason = match &world.events().last().expect("an entry").event {
            Event::OrderReturned { reason, .. } => reason.clone(),
            other => panic!("it did not come back: {other:?}"),
        };
        assert_eq!(shown.goes, Goes::ComesBack(reason));

        // It is there already.
        let shown = preview(&world, Side::Nato, &move_to("N1", m(150.0, 20.0)));
        assert_eq!(shown.goes, Goes::There { short_by_m: None });

        // It stops short of a place in the lake.
        let shown = preview(&world, Side::Nato, &move_to("N2", m(340.0, 240.0)));
        let short = way(&shown).short_by_m.expect("it stops short");
        assert!((30.0..60.0).contains(&short), "{short}");
    }

    /// N1 comes from the west over the bridge, and meets R1, which holds
    /// 500 m to the north.
    fn meeting() -> World {
        let mut world = world(&format!(
            "{}{}\n[[orders]]\nat = \"08:00\"\nunit = \"R1\"\naction = \"hold\"\non_contact = {{ response = \"hold\" }}\n",
            unit("N1", "nato", "infantry", m(60.0, 20.0)),
            unit("R1", "russia", "infantry", m(250.0, 560.0)),
        ));
        world
            .give(Side::Nato, move_to("N1", m(250.0, 100.0)))
            .expect("taken");
        until(&mut world, "N1's contact", |w| {
            w.unit("N1").expect("N1").contact.is_some()
        });
        world
    }

    #[test]
    fn in_a_contact_a_preview_starts_after_it_and_withdraws_from_where_it_stands() {
        let mut world = meeting();
        let contact = world.unit("N1").expect("N1").contact.expect("a contact");
        let here = world.unit("N1").expect("N1").position(world.now());
        let mut text = move_to("N1", m(250.0, 300.0));
        text.on_contact = Some(OnContactText {
            response: Response::Withdraw,
            withdraw_at: None,
            withdraw_to: None,
        });
        let shown = preview(&world, Side::Nato, &text);
        assert_eq!(shown.starts, Starts::AfterContact(contact));
        assert_eq!(shown.from, here);
        // NATO's report puts R1 more than 200 m from its way.
        assert_eq!(way(&shown).passes, []);
        let back = shown.fall_back.clone().expect("it could fall back");
        assert_eq!(back.from, here);
        assert_eq!(back.why, "back the way it came, away from enemy 1");
        let route = back.route.expect("there is a way");

        // A hold starts at once, and falls back the same way.
        let mut hold = order("N1", ActionKind::Hold);
        hold.on_contact = text.on_contact.clone();
        let held = preview(&world, Side::Nato, &hold);
        assert_eq!(held.starts, Starts::Now);
        assert_eq!(held.goes, Goes::Nowhere);
        assert_eq!(held.fall_back, shown.fall_back);

        // And so it does, at the next exchange.
        world.give(Side::Nato, hold).expect("taken");
        until(&mut world, "N1 falls back", |w| {
            w.unit("N1").expect("N1").falling_back
        });
        let n1 = world.unit("N1").expect("N1");
        let leg = n1.current().expect("it moves");
        assert_eq!(leg.planned, route);

        // Until it is there, orders wait, and there is nowhere further to
        // fall back to.
        let shown = preview(&world, Side::Nato, &move_to("N1", m(300.0, 20.0)));
        assert_eq!(shown.starts, Starts::OnceBack(leg.end()));
        assert_eq!(shown.from, leg.position(leg.end()));
        assert_eq!(shown.fall_back, None);
    }

    #[test]
    fn a_preview_says_which_reported_enemy_a_route_passes() {
        // N1 is behind the woods, out of every fight. N2 sees R2.
        let mut world = world(&format!(
            "{}{}{}{}",
            unit("N1", "nato", "infantry", m(20.0, 150.0)),
            unit("N2", "nato", "infantry", m(380.0, 60.0)),
            unit("R2", "russia", "truck", m(380.0, 160.0)),
            unit("R3", "russia", "truck", m(380.0, 580.0)),
        ));
        until(&mut world, "NATO sees R2", |w| {
            !w.known_enemies(Side::Nato, Sight::Suspected).is_empty()
        });
        let known = world.known_enemies(Side::Nato, Sight::Suspected);
        let shown = preview(&world, Side::Nato, &move_to("N1", m(300.0, 60.0)));
        let passes = &way(&shown).passes;
        let near: Vec<&str> = known
            .iter()
            .filter(|(_, p)| distance_m(*p, m(300.0, 60.0)) <= 200.0)
            .map(|(label, _)| label.as_str())
            .collect();
        assert!(!near.is_empty());
        let passed: Vec<&str> = passes.iter().map(|p| p.enemy.as_str()).collect();
        assert_eq!(passed, near);
        for p in passes {
            let (_, at) = known
                .iter()
                .find(|(label, _)| *label == p.enemy)
                .expect("known");
            assert!(p.m <= distance_m(*at, m(300.0, 60.0)) + 0.1, "{p:?}");
        }
        // Where it ends, it would get away from the same enemies.
        let back = shown.fall_back.clone().expect("it could fall back");
        assert_eq!(back.from, way(&shown).route.end());
        assert!(back.why.contains("away from enemy"), "{}", back.why);
    }

    #[test]
    fn a_preview_says_whether_the_unit_could_take_the_objective_at_its_end() {
        let sites = with_sites(&[
            ("Farm", "farm", Tier::Secondary, m(300.0, 450.0)),
            ("Barn", "barn", Tier::Tertiary, m(300.0, 400.0)),
            ("Mill", "mill", Tier::Secondary, m(60.0, 450.0)),
        ]);
        let units = format!(
            "{}{}{}",
            unit("N1", "nato", "infantry", m(250.0, 300.0)),
            unit("N2", "nato", "tank", m(250.0, 100.0)),
            unit("R1", "russia", "infantry", m(20.0, 20.0)),
        );
        let mut world = World::from_scenario(
            scenario_on(sites, &units, true, stats()).expect("the scenario loads"),
        );
        world.advance_to(at("08:01"));
        let names = |shown: &Preview| -> Vec<String> {
            shown
                .objectives
                .iter()
                .map(|&i| world.control().objectives[i].name.clone())
                .collect()
        };
        let shown = preview(&world, Side::Nato, &move_to("N1", m(300.0, 440.0)));
        assert_eq!(names(&shown), ["Farm", "Barn"]);
        assert_eq!(shown.cannot_take, None);
        // Tanks hold no ground, wherever they stand.
        let shown = preview(&world, Side::Nato, &move_to("N2", m(300.0, 440.0)));
        assert_eq!(names(&shown), ["Farm", "Barn"]);
        assert_eq!(shown.cannot_take, Some(CannotTake::HoldsNoGround));
        let shown = preview(&world, Side::Nato, &order("N2", ActionKind::Hold));
        assert_eq!((names(&shown), shown.cannot_take), (vec![], None));
    }

    #[test]
    fn new_instructions_preview_the_move_under_way() {
        let mut world = world(&format!(
            "{}{}",
            unit("N1", "nato", "infantry", m(250.0, 20.0)),
            unit("R1", "russia", "infantry", m(20.0, 560.0)),
        ));
        world.advance_to(at("08:01"));
        let to = m(250.0, 100.0);
        world.give(Side::Nato, move_to("N1", to)).expect("taken");
        world.advance_to(world.now().plus_seconds(10));
        assert!(world.unit("N1").expect("N1").is_moving());
        let mut instruct = order("N1", ActionKind::Instruct);
        instruct.on_contact = Some(OnContactText {
            response: Response::Withdraw,
            withdraw_at: None,
            withdraw_to: Some(grid(m(380.0, 20.0))),
        });
        let shown = preview(&world, Side::Nato, &instruct);
        assert_eq!((shown.starts, &shown.goes), (Starts::Now, &Goes::Nowhere));
        assert!(distance_m(shown.from, to) < 1.0, "{:?}", shown.from);
        let back = shown.fall_back.expect("it could fall back");
        assert!(
            back.why.starts_with("the place its instruction names"),
            "{}",
            back.why
        );
        let end = back.route.expect("there is a way").end();
        assert!(distance_m(end, m(380.0, 20.0)) < 1.0);
    }

    /// What N1 can count on to recover, as things are.
    fn outlook(world: &World) -> Option<Recovery> {
        world.recovery(world.unit("N1").expect("N1"))
    }

    #[test]
    fn a_preview_says_what_an_order_to_stand_would_bring_back() {
        let mut world = world(&unit("N1", "nato", "infantry", m(250.0, 100.0)));
        world.advance_to(at("08:00"));
        let reorganize = order("N1", ActionKind::Reorganize);
        let shown = preview(&world, Side::Nato, &reorganize);
        assert_eq!(shown.recovery, None, "steady and fresh");

        world.units[0].readiness = Readiness::Shaken;
        world.units[0].strength = Strength::Depleted;
        for (time, text) in [
            // It rests as it holds. To hold on changes nothing, and to
            // reorganize starts the step under way again.
            ("08:10", order("N1", ActionKind::Hold)),
            ("08:20", reorganize.clone()),
            ("08:30", reorganize.clone()),
            ("08:40", order("N1", ActionKind::Observe)),
            ("08:50", order("N1", ActionKind::Hold)),
            // Steady again, it gets nothing more back by holding.
            ("11:00", order("N1", ActionKind::Hold)),
            ("11:10", reorganize.clone()),
        ] {
            world.advance_to(at(time));
            let shown = preview(&world, Side::Nato, &text).recovery;
            assert!(shown.is_some(), "nothing said at {time}");
            world.give(Side::Nato, text).expect("taken");
            assert_eq!(shown, outlook(&world), "at {time}");
        }

        // A move brings nothing back, until an order to stand ends it.
        let away = move_to("N1", m(250.0, 300.0));
        assert_eq!(preview(&world, Side::Nato, &away).recovery, None);
        world.give(Side::Nato, away).expect("taken");
        world.advance_to(world.now().plus_seconds(20));
        assert!(world.unit("N1").expect("N1").is_moving());
        let shown = preview(&world, Side::Nato, &reorganize).recovery;
        assert!(shown.as_ref().is_some_and(|r| r.steps.len() == 2));
        world.give(Side::Nato, reorganize).expect("taken");
        assert_eq!(shown, outlook(&world));
    }

    #[test]
    fn a_unit_in_a_contact_counts_on_nothing_until_it_falls_back() {
        let mut world = meeting();
        let n1 = world.units.iter().position(|u| u.id == "N1").expect("N1");
        world.units[n1].readiness = Readiness::Shaken;
        let mut hold = order("N1", ActionKind::Hold);
        hold.on_contact = Some(OnContactText {
            response: Response::Withdraw,
            withdraw_at: None,
            withdraw_to: None,
        });
        let reorganize = order("N1", ActionKind::Reorganize);
        for text in [&hold, &reorganize] {
            assert_eq!(preview(&world, Side::Nato, text).recovery, None);
        }

        // Falling back, it rests from when it is there.
        world.give(Side::Nato, hold).expect("taken");
        until(&mut world, "N1 falls back", |w| w.units[n1].falling_back);
        let back = world.units[n1].current().expect("it moves").end();
        let shown = preview(&world, Side::Nato, &reorganize);
        assert_eq!(shown.starts, Starts::OnceBack(back));
        let shown = shown.recovery.expect("something to recover");
        assert_eq!(shown.steps[0].at, back.plus_minutes(30));
        world.give(Side::Nato, reorganize).expect("taken");
        until(&mut world, "N1 rests", |w| w.units[n1].rest.is_some());
        // That is right to the minute a contact takes to end.
        let real = outlook(&world).expect("something to recover");
        assert_eq!(real.steps.len(), shown.steps.len());
        for (real, shown) in real.steps.iter().zip(&shown.steps) {
            assert_eq!(
                (real.readiness, real.strength),
                (shown.readiness, shown.strength)
            );
            assert!(
                (0..=60).contains(&real.at.seconds_since(shown.at)),
                "{real:?}"
            );
        }
    }

    #[test]
    fn a_preview_tells_a_side_only_what_it_knows() {
        // The same valley with and without R2, which stands on N1's way
        // behind the woods, unseen.
        let text = {
            let mut text = move_to("N1", m(20.0, 260.0));
            text.on_contact = Some(OnContactText {
                response: Response::Withdraw,
                withdraw_at: None,
                withdraw_to: None,
            });
            text
        };
        let units = unit("N1", "nato", "infantry", m(180.0, 20.0));
        let mut shown = Vec::new();
        for extra in ["", &unit("R2", "russia", "truck", m(20.0, 230.0))] {
            let mut world = world(&format!("{units}{extra}"));
            world.advance_to(at("08:00:30"));
            assert!(
                world.known_enemies(Side::Nato, Sight::Suspected).is_empty(),
                "NATO knows of R2"
            );
            shown.push(preview(&world, Side::Nato, &text));
        }
        assert_eq!(shown[0], shown[1]);
        assert!(way(&shown[0]).passes.is_empty());
    }

    #[test]
    fn without_contact_there_is_nothing_to_fall_back_from() {
        let world = World::from_scenario(
            scenario_on(
                valley(),
                &unit("N1", "nato", "truck", m(150.0, 20.0)),
                false,
                stats(),
            )
            .expect("the scenario loads"),
        );
        let shown = preview(&world, Side::Nato, &move_to("N1", m(260.0, 20.0)));
        assert_eq!(shown.fall_back, None);
        assert_eq!(shown.objectives, Vec::<usize>::new());
        assert!(way(&shown).route.reached);
    }
}
