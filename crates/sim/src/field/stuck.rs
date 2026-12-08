// SPDX-License-Identifier: AGPL-3.0-or-later
//! Whether a world is stuck: a check on the engine, not a rule.
//!
//! A world that runs for days with nobody watching must never stop
//! moving on. The engine only wakes when something is due, so whatever a
//! unit or a contact is in the middle of needs something due that takes
//! it on:
//!
//! - a unit coming onto the map later, its arrival on the map;
//! - a unit on the move, the end of its move;
//! - an open contact, its next exchange, which ends the contact once its
//!   lull has lasted;
//! - an order waiting for a contact to end, a contact to wait for, a move
//!   back out of one, or the moment its time cost (J4) is paid;
//! - a unit resting out of contact, its next step of recovery (S13);
//! - a unit leaving the map, its way there;
//! - units that must keep looking about, their next look;
//! - the scenario, its end.
//!
//! A world is **stuck** when one of these has nothing due, or something
//! was due and never happened: then it stays as it is for ever, however
//! long the world runs, such as a unit on the move that never gets there,
//! a contact that never ends or an order that never starts.
//! [`World::stuck`] lists each such thing in words. A world that has
//! ended is never stuck.
//!
//! Nothing here changes the world. The tests run whole worlds and check
//! it as they go, as does a live world each time it writes a check into
//! its journal.

use super::world::{LOOK_EVERY_S, Wake, World};
use crate::clock::{self, Time};

impl World {
    /// Everything stuck in the world now, each in words, such as `N3 is on
    /// the move, but nothing ends its move`. Empty for a world that is not
    /// stuck, or that has ended.
    ///
    /// Ask between moments: after [`World::advance_to`] or
    /// [`World::give`], once everything due has happened.
    pub fn stuck(&self) -> Vec<String> {
        if self.has_ended() {
            return Vec::new();
        }
        let now = self.now;
        let mut stuck = Vec::new();
        // Whether a wake `wanted` is due, at `at` if given.
        let due = |at: Option<Time>, wanted: &dyn Fn(&Wake) -> bool| -> bool {
            self.queue
                .iter()
                .any(|((t, _), wake)| at.is_none_or(|at| *t == at) && wanted(wake))
        };

        if let Some((&(at, _), _)) = self.queue.first_key_value()
            && at < now
        {
            stuck.push(format!(
                "something was due at {}, before the clock's {}, and never happened",
                clock::format(at),
                clock::format(now)
            ));
        }
        if !due(None, &|w| matches!(w, Wake::End)) {
            stuck.push("nothing ends the scenario".to_string());
        }
        if self.scenario.contact.is_some()
            && self.needs_look()
            && now.plus_seconds(LOOK_EVERY_S) < self.scenario.end
            && !self
                .look_due
                .is_some_and(|at| due(Some(at), &|w| matches!(w, Wake::Look)))
        {
            stuck.push("units must keep looking about, but no look is due".to_string());
        }

        for (i, u) in self.units.iter().enumerate() {
            let id = &u.id;
            if let Some(at) = u.arrives
                && !due(Some(at), &|w| matches!(w, Wake::Enter(unit) if *unit == i))
            {
                stuck.push(format!(
                    "{id} is due on the map at {}, but nothing brings it on",
                    clock::format(at)
                ));
            }
            if !u.on_map() {
                continue;
            }
            if let Some(token) = u.moving {
                let ends = u.current().map(|leg| leg.end());
                let arrives = ends.is_some()
                    && due(
                        ends,
                        &|w| matches!(w, Wake::Arrive { unit, token: t } if *unit == i && *t == token),
                    );
                if !arrives {
                    stuck.push(format!("{id} is on the move, but nothing ends its move"));
                }
            }
            if let Some(c) = u.contact {
                match self.contacts.get(&c) {
                    Some(contact) if !contact.is_open() => {
                        stuck.push(format!("{id} is in contact {c}, which has ended"))
                    }
                    Some(contact) if !contact.members.contains(&i) => stuck.push(format!(
                        "{id} is in contact {c}, which does not count it among its units"
                    )),
                    Some(_) => {}
                    None => stuck.push(format!("{id} is in contact {c}, which never opened")),
                }
            }
            if u.falling_back && !u.is_moving() {
                stuck.push(format!("{id} is falling back, but not on the move"));
            }
            if let Some(waiting) = &u.waiting {
                let starts = u.start_token.is_some_and(|token| {
                    due(None, &|w| {
                        matches!(w, Wake::Start { unit, token: t } if *unit == i && *t == token)
                    })
                });
                if u.contact.is_none() && !u.falling_back && !starts {
                    stuck.push(format!(
                        "{id}'s order {} waits for a contact to end, but {id} is in none, and nothing starts the order",
                        waiting.order_id()
                    ));
                }
            }
            if let Some((order, _)) = &u.leaving
                && !u.is_moving()
                && u.waiting.is_none()
            {
                stuck.push(format!(
                    "{id} is leaving the map by order {order}, but is not on its way"
                ));
            }
            if let Some(stance) = self.rests(i) {
                let next = u.rest.as_ref().filter(|r| r.stance == stance).is_some_and(|r| {
                    due(None, &|w| {
                        matches!(w, Wake::Recover { unit, token } if *unit == i && *token == r.token)
                    })
                });
                if !next {
                    stuck.push(format!(
                        "{id} rests, but nothing brings its next step of recovery"
                    ));
                }
            }
        }

        for c in self.contacts.values().filter(|c| c.is_open()) {
            let number = c.exchanges + 1;
            let next = due(
                Some(c.next_exchange),
                &|w| matches!(w, Wake::Exchange { contact, number: n } if *contact == c.id && *n == number),
            );
            if !next {
                stuck.push(format!(
                    "contact {} is open, but no exchange is due in it",
                    c.id
                ));
            }
        }
        stuck
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::field::log::{ContactId, Event};
    use crate::field::testmap::{m, nato_ways, stats, unit, valley_scenario};
    use crate::rules::ConditionKind;
    use crate::units::Readiness;

    fn at(time: &str) -> Time {
        clock::parse(time).expect("a time")
    }

    /// The valley from 08:00 to 09:00: N1 sets off north up it at 08:00,
    /// past R1, which holds north of the lake. With `contact`, they see
    /// each other at once and fight; without, they pass unseen.
    fn valley(contact: bool) -> World {
        let on_contact = if contact {
            "on_contact = { response = \"hold\" }"
        } else {
            ""
        };
        let orders = format!(
            r#"
[[orders]]
at = "08:00"
unit = "N1"
action = "move"
to = "FE 4825 9355"
{on_contact}

[[orders]]
at = "08:00"
unit = "R1"
action = "hold"
{on_contact}
"#
        );
        let rest = format!(
            "{}{}{orders}",
            unit("N1", "nato", "infantry", m(250.0, 20.0)),
            unit("R1", "russia", "infantry", m(330.0, 450.0)),
        );
        let scenario = valley_scenario(&rest, contact, stats()).expect("the scenario loads");
        World::from_scenario(scenario)
    }

    /// The valley without contact at `time`: N1 is on its way.
    fn quiet_at(time: &str) -> World {
        let mut world = valley(false);
        world.advance_to(at(time));
        world
    }

    /// The valley with contact once a contact has opened, and its number.
    fn in_contact() -> (World, ContactId) {
        let mut world = valley(true);
        let mut t = at("08:00");
        loop {
            world.advance_to(t);
            let open = world.contacts().find(|c| c.is_open()).map(|c| c.id);
            if let Some(id) = open {
                return (world, id);
            }
            assert!(!world.has_ended(), "the units never met");
            t = t.plus_seconds(10);
        }
    }

    fn index(world: &World, id: &str) -> usize {
        world
            .units
            .iter()
            .position(|u| u.id == id)
            .expect("the unit")
    }

    #[test]
    fn a_world_that_runs_is_never_stuck() {
        for contact in [true, false] {
            let mut world = valley(contact);
            assert_eq!(world.stuck(), Vec::<String>::new(), "before it starts");
            let mut t = at("08:00");
            while !world.has_ended() {
                world.advance_to(t);
                assert_eq!(
                    world.stuck(),
                    Vec::<String>::new(),
                    "at {}",
                    clock::format(t)
                );
                t = t.plus_seconds(17);
            }
            assert_eq!(world.contacts().count() > 0, contact);
        }
    }

    #[test]
    fn whatever_has_nothing_due_is_stuck() {
        let world = quiet_at("08:01");
        assert!(world.units[index(&world, "N1")].is_moving());
        assert_eq!(world.stuck(), Vec::<String>::new());

        let mut world = quiet_at("08:01");
        world.queue.retain(|_, w| !matches!(w, Wake::Arrive { .. }));
        assert_eq!(
            world.stuck(),
            ["N1 is on the move, but nothing ends its move"]
        );

        let mut world = quiet_at("08:01");
        world.queue.retain(|_, w| !matches!(w, Wake::End));
        assert_eq!(world.stuck(), ["nothing ends the scenario"]);

        let mut world = quiet_at("08:01");
        let rain = Wake::Condition {
            kind: ConditionKind::HeavyRain,
            starts: true,
        };
        world.schedule(at("07:59"), rain);
        assert_eq!(
            world.stuck(),
            ["something was due at D1 07:59, before the clock's D1 08:01, and never happened"]
        );
    }

    #[test]
    fn a_contact_or_a_unit_in_one_with_nothing_due_is_stuck() {
        let (world, id) = in_contact();
        assert_eq!(world.stuck(), Vec::<String>::new());

        let (mut world, _) = in_contact();
        world
            .queue
            .retain(|_, w| !matches!(w, Wake::Exchange { .. }));
        assert_eq!(
            world.stuck(),
            [format!(
                "contact {id} is open, but no exchange is due in it"
            )]
        );

        let (mut world, _) = in_contact();
        world.queue.retain(|_, w| !matches!(w, Wake::Look));
        assert_eq!(
            world.stuck(),
            ["units must keep looking about, but no look is due"]
        );

        let (mut world, _) = in_contact();
        let now = world.now();
        world.contacts.get_mut(&id).expect("the contact").ended_at = Some(now);
        let stuck = world.stuck();
        for unit in ["N1", "R1"] {
            let text = format!("{unit} is in contact {id}, which has ended");
            assert!(stuck.contains(&text), "{stuck:?}");
        }

        // N1's move waits for the contact to end. Out of it, with
        // nothing to start the move, N1 would wait for ever.
        let (mut world, _) = in_contact();
        let n1 = index(&world, "N1");
        assert!(world.units[n1].waiting.is_some(), "N1's move waits");
        world.units[n1].contact = None;
        let stuck = world.stuck();
        let text = "N1's order N1-1 waits for a contact to end, but N1 is in none, and nothing starts the order";
        assert!(stuck.contains(&text.to_string()), "{stuck:?}");
    }

    #[test]
    fn a_resting_unit_with_no_step_due_is_stuck() {
        // R1 starts shaken, and rests as it holds.
        let rested = || {
            let mut world = valley(false);
            let r1 = index(&world, "R1");
            world.units[r1].readiness = Readiness::Shaken;
            world.advance_to(at("08:00"));
            assert!(world.units[r1].rest.is_some(), "R1 rests");
            world
        };
        assert_eq!(rested().stuck(), Vec::<String>::new());

        let mut world = rested();
        world
            .queue
            .retain(|_, w| !matches!(w, Wake::Recover { .. }));
        assert_eq!(
            world.stuck(),
            ["R1 rests, but nothing brings its next step of recovery"]
        );
    }

    #[test]
    fn a_unit_due_on_the_map_with_nothing_to_bring_it_is_stuck() {
        let mut world = quiet_at("08:01");
        let r1 = index(&world, "R1");
        world.units[r1].arrives = Some(at("08:30"));
        assert_eq!(
            world.stuck(),
            ["R1 is due on the map at D1 08:30, but nothing brings it on"]
        );
        world.schedule(at("08:30"), Wake::Enter(r1));
        assert_eq!(world.stuck(), Vec::<String>::new());
    }

    #[test]
    fn a_world_that_has_ended_is_not_stuck() {
        let mut world = valley(true);
        world.run();
        assert!(world.has_ended());
        world.queue.clear();
        assert_eq!(world.stuck(), Vec::<String>::new());
    }

    #[test]
    fn a_unit_that_falls_back_on_its_way_off_the_map_is_not_stuck() {
        // N1 drives east along Polna to leave the valley, meets R1 by the
        // road, and withdraws: falling back replaces its move off the map.
        let rest = format!(
            "{}{}{}{}",
            nato_ways(),
            unit("N1", "nato", "infantry", m(100.0, 50.0)),
            unit("R1", "russia", "infantry", m(330.0, 60.0)),
            r#"
[[orders]]
at = "08:00"
unit = "N1"
action = "leave"
by = "Polna east"
on_contact = { response = "withdraw" }
"#,
        );
        let scenario = valley_scenario(&rest, true, stats()).expect("the scenario loads");
        let mut world = World::from_scenario(scenario);
        let mut t = at("08:00");
        while !world.has_ended() {
            world.advance_to(t);
            assert_eq!(
                world.stuck(),
                Vec::<String>::new(),
                "at {}",
                clock::format(t)
            );
            t = t.plus_seconds(10);
        }
        let replaced = world.events().iter().find_map(|e| match &e.event {
            Event::FallingBack { unit, replaces, .. } if unit == "N1" => Some(replaces.clone()),
            _ => None,
        });
        assert_eq!(replaced, Some(Some("N1-1".to_string())));
        assert!(world.unit("N1").expect("N1").on_map());
    }
}
