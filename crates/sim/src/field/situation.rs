// SPDX-License-Identifier: AGPL-3.0-or-later
//! A side's own fight, as its commander may know it: each open contact its
//! units are in, and what its units wait to do.
//!
//! The log tells all of this as it happens. This module puts together what
//! holds now, for a client to show beside the map without working anything
//! out itself.
//!
//! Like the log's reports, it says nothing a side doesn't know:
//!
//! - The enemy units in a contact are those the side was told of, by its
//!   own labels: all of those in it when a unit of its own came into it,
//!   then, at each exchange, those engaged with its own. One that joins or
//!   leaves unseen changes nothing before the next exchange.
//! - A side's unit near a contact is judged by where the side's *reports*
//!   put the enemy units in it, and by what that unit itself sees.
//! - The dice and which side had the edge are public. What an exchange did
//!   to a unit is for the unit's own side.

use olive_drab_terrain::Point;
use olive_drab_terrain::query::distance_m;
use serde::{Deserialize, Serialize};

use super::log::ContactId;
use super::picture::label_order;
use super::plain::fared;
use super::scenario::{Action, ActionKind};
use super::world::{Unit, Waiting, World};
use crate::clock::Time;
use crate::dice::Relationship;
use crate::judgment::Sight;
use crate::orders::Response;
use crate::units::{Side, Strength, UnitId};

/// A unit no farther than this beyond its weapons' reach from an enemy unit
/// in a contact is near the contact, in metres.
pub const NEAR_M: f64 = 1_000.0;

/// An open contact that units of a side's are in, as the side knows it.
#[derive(Clone, Debug, PartialEq)]
pub struct SideContact {
    pub id: ContactId,
    pub opened_at: Time,
    /// When the next exchange resolves, or `None` while one that is due
    /// waits for units in the contact to be within reach again, and once
    /// the world has ended.
    pub next_exchange: Option<Time>,
    /// The enemy units the side takes to be in it, by its own labels.
    pub enemies: Vec<String>,
    /// The last exchange, once one was resolved.
    pub last: Option<SideExchange>,
    /// The side's units near it that are not in it.
    pub near: Vec<Near>,
}

/// An exchange, as one side knows it.
#[derive(Clone, Debug, PartialEq)]
pub struct SideExchange {
    /// Its number in the contact, from 1.
    pub number: u32,
    pub at: Time,
    pub nato_roll: u8,
    pub russia_roll: u8,
    pub relationship: Relationship,
    /// The side's units in it, in the scenario's order.
    pub units: Vec<SideResult>,
}

/// What a side's own unit did in an exchange, and what came of it.
#[derive(Clone, Debug, PartialEq)]
pub struct SideResult {
    pub unit: UnitId,
    pub response: Response,
    /// Each consequence, as the log words it.
    pub effects: Vec<String>,
    /// What it did and what came of it in plain words that follow its name,
    /// such as `withdrew under pressure: now shaken` ([`super::plain`]).
    pub plain: String,
    /// Why it found nowhere to fall back to, as far as the side knows, if
    /// it didn't.
    pub no_way_out: Option<String>,
}

/// A side's own unit near a contact it is not in.
#[derive(Clone, Debug, PartialEq)]
pub struct Near {
    pub unit: UnitId,
    /// The enemy unit in the contact that the side's reports put nearest
    /// it, by the side's label.
    pub enemy: String,
    pub apart: Apart,
}

/// Why a unit near a contact is not in it (J1): it joins once it comes so
/// close to an enemy unit in it that the ground they cover touches, or
/// once either sees the other, at "reported" or better, within its
/// weapons' reach.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Apart {
    /// It is broken, and broken units keep out of contacts.
    Broken,
    /// It has no weapons to fight with.
    Unarmed,
    /// The enemy is beyond its weapons' reach.
    OutOfReach,
    /// The enemy is within reach, but it doesn't see it.
    Unseen,
    /// The enemy is within reach, but it only suspects it is there.
    Unsure,
}

/// An order of a unit's that waits to start: for its contact to end, for
/// the unit to get where it is falling back to, or for the time the
/// contact cost it to pass.
#[derive(Clone, Debug, PartialEq)]
pub struct WaitingOrder {
    pub order: String,
    pub action: ActionKind,
    /// Where a move goes.
    pub to: Option<Point>,
    /// The way an order to leave the map takes.
    pub by: Option<String>,
    /// Whether it is a move the contact paused, rather than an order that
    /// came during the contact.
    pub paused: bool,
    /// Seconds it starts late once nothing else holds it up: time the
    /// contact cost it (J4).
    pub owes_s: u32,
    /// When it starts, once only the time it owes holds it up.
    pub starts: Option<Time>,
}

impl Unit {
    /// The order of its that waits to start, if there is one.
    pub fn waiting_order(&self) -> Option<WaitingOrder> {
        let (action, to, by, paused) = match self.waiting.as_ref()? {
            Waiting::Paused { order, rest, .. } => {
                let leaves_by = self
                    .leaving
                    .as_ref()
                    .filter(|(o, _)| o == order)
                    .map(|(_, way)| way.clone());
                let action = if leaves_by.is_some() {
                    ActionKind::Leave
                } else {
                    ActionKind::Move
                };
                (action, Some(rest.end()), leaves_by, true)
            }
            Waiting::Pending(order) => match &order.action {
                Action::Move { to, .. } => (ActionKind::Move, Some(*to), None, false),
                Action::Hold => (ActionKind::Hold, None, None, false),
                Action::Observe => (ActionKind::Observe, None, None, false),
                Action::Reorganize => (ActionKind::Reorganize, None, None, false),
                Action::Leave { by, .. } => (ActionKind::Leave, None, Some(by.clone()), false),
                Action::Instruct => unreachable!("new instructions never wait"),
            },
        };
        Some(WaitingOrder {
            order: self.waiting.as_ref()?.order_id().to_string(),
            action,
            to,
            by,
            paused,
            owes_s: self.owed_s,
            // A new contact holds it up again.
            starts: self
                .start_due
                .filter(|_| self.contact.is_none() && !self.falling_back)
                .map(|s| s.due),
        })
    }
}

impl World {
    /// The open contacts a side's units are in, as the side knows them, in
    /// the order of their numbers.
    pub fn contacts_of(&self, side: Side) -> Vec<SideContact> {
        self.contacts
            .values()
            .filter(|c| c.is_open() && c.members.iter().any(|&u| self.units[u].side == side))
            .map(|c| {
                let told: Vec<usize> = c
                    .told
                    .get(&side)
                    .map(|told| told.iter().copied().collect())
                    .unwrap_or_default();
                let mut enemies: Vec<String> =
                    told.iter().map(|&e| self.label_for(side, e)).collect();
                enemies.sort_by_key(|label| label_order(label));
                SideContact {
                    id: c.id,
                    opened_at: c.opened_at,
                    next_exchange: (!c.exchange_waits && !self.has_ended())
                        .then_some(c.next_exchange),
                    enemies,
                    last: c.last.as_ref().map(|last| SideExchange {
                        number: last.number,
                        at: last.at,
                        nato_roll: last.nato_roll,
                        russia_roll: last.russia_roll,
                        relationship: last.relationship,
                        units: last
                            .units
                            .iter()
                            .filter(|by| self.units[by.unit].side == side)
                            .map(|by| SideResult {
                                unit: self.units[by.unit].id.clone(),
                                response: by.response,
                                effects: by.effects.clone(),
                                plain: fared(by.response, by.by, &by.came, false),
                                no_way_out: by.no_way_out.clone(),
                            })
                            .collect(),
                    }),
                    near: self.near(side, &told),
                }
            })
            .collect()
    }

    /// A side's units out of contact that are near one of `enemies`, as
    /// the side's reports place them, and why each isn't fighting it.
    fn near(&self, side: Side, enemies: &[usize]) -> Vec<Near> {
        let reported: Vec<(usize, String, Point)> = enemies
            .iter()
            .filter_map(|&e| {
                let s = self.sides[&side].entry(&self.units[e].id)?;
                (self.aged(s) >= Sight::Suspected).then(|| (e, s.label.clone(), s.at))
            })
            .collect();
        self.units
            .iter()
            .enumerate()
            .filter(|(_, u)| u.side == side && u.on_map() && u.contact.is_none() && !u.falling_back)
            .filter_map(|(u, unit)| {
                let here = unit.position(self.now);
                let (d, enemy, label) = reported
                    .iter()
                    .map(|(e, label, at)| (distance_m(here, *at), *e, label))
                    .min_by(|a, b| {
                        a.0.total_cmp(&b.0)
                            .then_with(|| label_order(a.2).cmp(&label_order(b.2)))
                    })?;
                let reach = self.unit_type(u).weapon_m;
                (d <= reach + NEAR_M).then(|| Near {
                    unit: unit.id.clone(),
                    enemy: label.clone(),
                    apart: self.apart(u, enemy, d),
                })
            })
            .collect()
    }

    /// Why a unit isn't fighting an enemy unit that its side's reports put
    /// `d` metres from it.
    fn apart(&self, unit: usize, enemy: usize, d: f64) -> Apart {
        let kind = self.unit_type(unit);
        let sees = self.glances.get(&(unit, enemy)).map(|g| g.sight);
        if self.units[unit].strength == Strength::Broken {
            Apart::Broken
        } else if !kind.is_armed() {
            Apart::Unarmed
        } else if d > kind.weapon_m {
            Apart::OutOfReach
        } else {
            match sees {
                None | Some(Sight::Nothing) => Apart::Unseen,
                Some(Sight::Suspected) => Apart::Unsure,
                // Seen well, it would be fighting it were it within reach:
                // the report's square puts it a little nearer than it is.
                Some(Sight::Reported | Sight::Confirmed) => Apart::OutOfReach,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::field::log::Event;
    use crate::field::scenario::{ActionKind, OnContactText, OrderText};
    use crate::field::testmap::{grid, m, stats, unit, valley_scenario};
    use crate::units::Readiness;

    fn world(units: &str) -> World {
        World::from_scenario(valley_scenario(units, true, stats()).expect("the scenario loads"))
    }

    fn order(unit: &str, action: ActionKind, to: Option<Point>) -> OrderText {
        let mut order = OrderText::new(unit, action);
        order.to = to.map(grid);
        order
    }

    /// The same order, with an instruction to answer contact.
    fn answering(mut order: OrderText, response: Response) -> OrderText {
        order.on_contact = Some(OnContactText {
            response,
            withdraw_at: None,
            withdraw_to: None,
        });
        order
    }

    /// Runs the world in steps of the look's beat until `done`.
    fn until(world: &mut World, what: &str, done: impl Fn(&World) -> bool) {
        while !done(world) {
            assert!(!world.has_ended(), "never: {what}");
            world.advance_to(world.now().plus_seconds(10));
        }
    }

    /// The one contact a side knows of.
    fn only(world: &World, side: Side) -> SideContact {
        let mut contacts = world.contacts_of(side);
        assert_eq!(contacts.len(), 1, "{contacts:?}");
        contacts.remove(0)
    }

    /// N1, `y` metres north, fights R1, 390 m north of it, across the
    /// open valley, `x` metres east. R1 started it by moving 20 m south.
    fn fight([x, y]: [f64; 2], extra: &str) -> World {
        let mut world = world(&format!(
            "{}{}{extra}",
            unit("N1", "nato", "infantry", m(x, y)),
            unit("R1", "russia", "infantry", m(x, y + 390.0)),
        ));
        world
            .give(
                Side::Russia,
                order("R1", ActionKind::Move, Some(m(x, y + 370.0))),
            )
            .expect("taken");
        until(&mut world, "a contact", |w| w.contacts().count() > 0);
        world
    }

    #[test]
    fn a_side_learns_of_an_enemy_that_joins_unseen_at_the_next_exchange() {
        // R2 stands behind the woods to the west.
        let r2 = unit("R2", "russia", "infantry", m(20.0, 150.0));
        let mut world = fight([270.0, 100.0], &r2);
        let contact = only(&world, Side::Nato);
        assert_eq!(contact.enemies, ["enemy 1"]);
        assert_eq!(contact.last, None);
        let first = contact.next_exchange.expect("an exchange is due");

        // It comes through the woods to their edge, sees N1 in the open
        // from there and joins. N1 doesn't see it.
        world
            .give(
                Side::Russia,
                order("R2", ActionKind::Move, Some(m(117.0, 150.0))),
            )
            .expect("taken");
        let joined = |w: &World| w.unit("R2").expect("R2").contact.is_some();
        until(&mut world, "R2 joins", joined);
        assert!(world.now() < first, "before the first exchange");
        assert_eq!(only(&world, Side::Nato), contact, "NATO isn't told");
        assert_eq!(only(&world, Side::Russia).enemies, ["enemy 1"]);

        // At the exchange NATO is told of it, in the log and here.
        world.advance_to(first);
        let after = only(&world, Side::Nato);
        assert_eq!(after.enemies, ["enemy 1", "enemy 2"]);
        assert_eq!(after.last.as_ref().map(|l| l.number), Some(1));
        assert!(after.next_exchange > contact.next_exchange);
        let told = world.view(Some(Side::Nato)).into_iter().any(|e| {
            e.at == first && matches!(&e.event, Event::Report { label, .. } if label == "enemy 2")
        });
        assert!(told, "the log says so at the same moment");
    }

    #[test]
    fn a_side_gets_the_dice_and_what_became_of_its_own_units() {
        let mut world = fight([270.0, 100.0], "");
        let attack = answering(order("R1", ActionKind::Hold, None), Response::Attack);
        world.give(Side::Russia, attack).expect("taken");
        until(&mut world, "an exchange", |w| {
            w.contacts().any(|c| c.exchanges > 0)
        });
        let mut any = false;
        for side in Side::BOTH {
            let last = only(&world, side).last.expect("an exchange");
            let own = if side == Side::Nato { "N1" } else { "R1" };
            let units: Vec<&str> = last.units.iter().map(|u| u.unit.as_str()).collect();
            assert_eq!(units, [own], "{side} hears of its own unit alone");

            // It is what the side's log says.
            let mut effects = Vec::new();
            for e in world.view(Some(side)) {
                match &e.event {
                    Event::ExchangeRolled {
                        number,
                        nato_roll,
                        russia_roll,
                        relationship,
                        ..
                    } => {
                        assert_eq!((last.number, last.at), (*number, e.at));
                        assert_eq!(
                            (last.nato_roll, last.russia_roll),
                            (*nato_roll, *russia_roll)
                        );
                        assert_eq!(last.relationship, *relationship);
                    }
                    Event::ResponseChosen { response, .. } => {
                        assert_eq!(last.units[0].response, *response)
                    }
                    Event::Consequence { effect, .. } => effects.push(effect.clone()),
                    _ => {}
                }
            }
            assert_eq!(last.units[0].effects, effects);
            any |= !effects.is_empty();
        }
        assert!(any, "the attack changed nothing");
    }

    #[test]
    fn a_side_hears_why_its_units_near_a_contact_are_not_in_it() {
        // Trucks and a platoon behind the ridge, and a platoon in the
        // valley's far corner.
        let mut world = fight(
            [390.0, 200.0],
            &format!(
                "{}{}{}",
                unit("N2", "nato", "truck", m(60.0, 450.0)),
                unit("N3", "nato", "infantry", m(100.0, 500.0)),
                unit("N4", "nato", "infantry", m(5.0, 5.0)),
            ),
        );
        let near = |w: &World| -> Vec<(String, String, Apart)> {
            only(w, Side::Nato)
                .near
                .into_iter()
                .map(|n| (n.unit, n.enemy, n.apart))
                .collect()
        };
        let row = |unit: &str, apart: Apart| (unit.to_string(), "enemy 1".to_string(), apart);
        assert_eq!(
            near(&world),
            [
                row("N2", Apart::Unarmed),
                row("N3", Apart::Unseen),
                row("N4", Apart::OutOfReach),
            ]
        );
        // Russia has no unit near it that is not in it.
        assert!(only(&world, Side::Russia).near.is_empty());

        // N3 breaks, N4 comes within reach, and a glance makes it suspect
        // something is there.
        let place = |id: &str| world.units.iter().position(|u| u.id == id).expect("a unit");
        let (n1, n3, n4, r1) = (place("N1"), place("N3"), place("N4"), place("R1"));
        world.units[n3].strength = Strength::Broken;
        world.units[n4].at = m(30.0, 200.0);
        assert_eq!(near(&world)[2], row("N4", Apart::Unseen));
        let mut glance = world.glances[&(n1, r1)].clone();
        glance.sight = Sight::Suspected;
        world.glances.insert((n4, r1), glance);
        assert_eq!(
            near(&world)[1..],
            [row("N3", Apart::Broken), row("N4", Apart::Unsure)]
        );
    }

    #[test]
    fn a_unit_says_which_order_waits_for_its_contact_to_end() {
        let mut world = fight([270.0, 100.0], "");
        // The contact paused R1's move.
        let waiting = |w: &World, id: &str| w.unit(id).expect("the unit").waiting_order();
        let paused = waiting(&world, "R1").expect("R1's move waits");
        assert_eq!((paused.action, paused.paused), (ActionKind::Move, true));
        let to = paused.to.expect("a move goes somewhere");
        assert!(distance_m(to, m(270.0, 470.0)) < 1.0, "{to:?}");
        assert_eq!((paused.owes_s, paused.starts), (0, None));
        assert_eq!(waiting(&world, "N1"), None);

        // An order given in the contact waits for its end too.
        world
            .give(
                Side::Nato,
                answering(
                    order("N1", ActionKind::Move, Some(m(270.0, 20.0))),
                    Response::Hold,
                ),
            )
            .expect("taken");
        let pending = waiting(&world, "N1").expect("N1's order waits");
        assert_eq!((pending.action, pending.paused), (ActionKind::Move, false));
        assert_eq!(pending.order, "N1-1");

        // Once the contact ends, it starts, late by what it owes. R1 is
        // broken, so no new contact comes in between.
        let place = |id: &str| world.units.iter().position(|u| u.id == id).expect("a unit");
        let (n1, r1) = (place("N1"), place("R1"));
        world.units[n1].owed_s = 900;
        world.units[r1].strength = Strength::Broken;
        let id = only(&world, Side::Nato).id;
        world.end_contact(id, "the test ends it");
        let due = world.now().plus_seconds(900);
        let late = waiting(&world, "N1").expect("it still waits");
        assert_eq!(late.starts, Some(due), "{late:?}");
        assert!(world.contacts_of(Side::Nato).is_empty());
        world.advance_to(due);
        assert_eq!(waiting(&world, "N1"), None);
        assert!(world.unit("N1").expect("N1").is_moving());
    }

    #[test]
    fn a_world_that_has_ended_foresees_nothing() {
        let mut world = fight([270.0, 100.0], "");
        let n1 = world.units.iter().position(|u| u.id == "N1").expect("N1");
        world.units[n1].readiness = Readiness::Shaken;
        // The next exchange, what N1 recovers, and what becomes of R1's
        // move, which the contact paused.
        let foreseen = |w: &World| {
            let unit = |id: &str| w.unit(id).expect("the unit");
            [
                only(w, Side::Nato).next_exchange.is_some(),
                w.recovery(unit("N1")).is_some(),
                w.outlook(unit("R1")).is_some(),
            ]
        };
        assert_eq!(foreseen(&world), [true; 3]);
        world.finish_early(Side::Russia);
        assert!(world.has_ended());
        assert_eq!(foreseen(&world), [false; 3], "the contact is still open");
    }
}
