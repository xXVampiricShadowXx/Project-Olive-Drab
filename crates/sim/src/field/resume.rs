// SPDX-License-Identifier: AGPL-3.0-or-later
//! **What becomes of a move that a contact held up**, once its unit is out
//! of the contact and has got where it was falling back to.
//!
//! An order to move, or to leave the map, can say what its unit does then
//! ([`AfterContact`]):
//!
//! - **Go on:** the move goes on, whatever enemy the rest of its route
//!   passes, and after a probe too.
//! - **Wait:** the move closes, and the unit waits for its next order. One
//!   paused within a metre of its end is done.
//!
//! An order that doesn't say leaves it to the engine, as a placeholder.
//! The move closes if the unit was not attacking and the rest of its route
//! passes within `fall_back_m` (S9) of an enemy unit its side knows of, at
//! "suspected" or better, or of an enemy unit that was in the contact with
//! it. The move of a unit that probed closes as it probes. Any other move
//! goes on.
//!
//! Whatever its order says, a broken unit stays where it is, a move closes
//! when the unit's attack is beaten off, and a unit that gives ground or
//! withdraws gives its move up: falling back takes its place.
//!
//! An order that came during the contact starts once the contact ends. A
//! broken unit stays where it is, so an order that would move it closes; an
//! order to hold, observe or reorganize still starts. With no order
//! waiting, the unit goes back to holding, observing or reorganizing, as
//! before the contact.
//!
//! **What the unit's commander is told.** The log says why a move closed or
//! went on, and [`Unit::interrupted`] keeps it until the unit's next order.
//! While a move waits, [`World::outlook`] says what would become of it if
//! the contact ended now. That goes by the side's own reports; the engine
//! judges by where the enemy units of the contact really are, so the two
//! can differ.

use olive_drab_terrain::Point;
use olive_drab_terrain::query::distance_m;
use serde::{Deserialize, Serialize};

use super::log::Event;
use super::picture::label_order;
use super::retreat::{Known, along};
use super::route::{Route, distance};
use super::scenario::{Action, ActionKind, AfterContact, Order};
use super::situation::WaitingOrder;
use super::world::{Unit, Waiting, World};
use crate::clock::Time;
use crate::events::Visibility;
use crate::judgment::Sight;
use crate::orders::Response;
use crate::units::Strength;

/// Why a move that a contact held up closed, or went on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Cause {
    /// It closed: the unit is broken.
    Broken,
    /// It closed: the unit probed instead.
    Probed,
    /// It closed: the unit attacked, and was beaten off.
    BeatenOff,
    /// It closed: the unit gave ground.
    GaveGround,
    /// It closed: the unit withdrew.
    Withdrew,
    /// It closed: the rest of its route passes near an enemy unit.
    NearEnemy,
    /// It closed: its order says to wait.
    ToldToWait,
    /// It went on: its order says so.
    ToldToGoOn,
    /// It went on: the unit was attacking.
    Attacking,
    /// It went on: no enemy unit its side knows of is near the rest of its
    /// route.
    WayClear,
    /// It is done: the contact paused it at its end.
    There,
}

/// Whether a move goes on, and why.
#[derive(Clone, Debug, PartialEq)]
pub struct Verdict {
    pub goes_on: bool,
    pub cause: Cause,
    /// The cause in words, such as `its order says to wait`.
    pub why: String,
}

impl Verdict {
    fn new(goes_on: bool, cause: Cause, why: impl Into<String>) -> Verdict {
        Verdict {
            goes_on,
            cause,
            why: why.into(),
        }
    }

    /// The move of a broken unit closes.
    fn broken() -> Verdict {
        Verdict::new(false, Cause::Broken, "it is broken")
    }

    /// The move of a unit that probed closes, unless its order says to go
    /// on after a contact.
    pub(super) fn probed() -> Verdict {
        Verdict::new(false, Cause::Probed, "the probe took the place of its move")
    }

    /// The move of a unit whose attack was beaten off closes.
    pub(super) fn beaten_off() -> Verdict {
        Verdict::new(false, Cause::BeatenOff, "its attack was beaten off")
    }

    /// The move of a unit that falls back closes.
    pub(super) fn fell_back(withdrawal: bool) -> Verdict {
        if withdrawal {
            Verdict::new(false, Cause::Withdrew, "it withdrew")
        } else {
            Verdict::new(false, Cause::GaveGround, "it gave ground")
        }
    }
}

/// What became of an order that a contact held up.
#[derive(Clone, Debug, PartialEq)]
pub struct Interrupted {
    pub order: String,
    pub action: ActionKind,
    /// Where a move goes.
    pub to: Option<Point>,
    /// The way an order to leave the map takes.
    pub by: Option<String>,
    /// When it was settled.
    pub at: Time,
    pub verdict: Verdict,
}

impl WaitingOrder {
    /// The order once it is settled, at `at`.
    pub(super) fn settled(self, at: Time, verdict: Verdict) -> Interrupted {
        Interrupted {
            order: self.order,
            action: self.action,
            to: self.to,
            by: self.by,
            at,
            verdict,
        }
    }
}

/// Whether an order moves its unit, rather than have it stand.
fn moves(order: &Order) -> bool {
    matches!(order.action, Action::Move { .. } | Action::Leave { .. })
}

impl World {
    /// What a unit does once it is out of its contact, and has got where
    /// it was falling back to: the order waiting for that starts, or
    /// closes. `fought` are the enemy units that were in the contact, and
    /// `attacking` says whether the unit's last response was to attack.
    pub(super) fn after_contact(&mut self, u: usize, fought: &[usize], attacking: bool) {
        let unit = &self.units[u];
        let verdict = match &unit.waiting {
            None => return,
            Some(Waiting::Pending(order)) => {
                (unit.strength == Strength::Broken && moves(order)).then(Verdict::broken)
            }
            Some(Waiting::Paused { rest, .. }) => {
                let side = unit.side;
                let mut enemies = self.known_enemies(side, Sight::Suspected);
                for &e in fought {
                    enemies.push((self.label_for(side, e), self.units[e].position(self.now)));
                }
                Some(self.judge(unit, rest, attacking, enemies))
            }
        };
        if let Some(verdict) = verdict {
            if !verdict.goes_on {
                self.close_waiting(u, verdict);
                return;
            }
            if let Some(Waiting::Paused { verdict: kept, .. }) = &mut self.units[u].waiting {
                *kept = Some(verdict);
            }
        }
        self.start_waiting(u);
    }

    /// Whether the rest of a move that a contact paused goes on once the
    /// unit is out of the contact, with these `enemies` about.
    fn judge(
        &self,
        unit: &Unit,
        rest: &Route,
        attacking: bool,
        mut enemies: Vec<Known>,
    ) -> Verdict {
        if unit.strength == Strength::Broken {
            return Verdict::broken();
        }
        match unit.after_contact {
            Some(AfterContact::Wait) if rest.length_m() < 1.0 => {
                return Verdict::new(true, Cause::There, "it is there already");
            }
            Some(AfterContact::Wait) => {
                return Verdict::new(false, Cause::ToldToWait, "its order says to wait");
            }
            Some(AfterContact::GoOn) => {
                return Verdict::new(true, Cause::ToldToGoOn, "its order says to go on");
            }
            None if attacking => {
                return Verdict::new(true, Cause::Attacking, "it was attacking");
            }
            None => {}
        }
        let reach = self.scenario.stats.contact.fall_back_m;
        // The first by label, never by the scenario's order.
        enemies.sort_by_key(|(label, _)| label_order(label));
        let near = enemies.iter().find(|(label, e)| {
            !label.is_empty() && along(rest).any(|p| distance_m(p, *e) <= reach)
        });
        match near {
            Some((label, _)) => Verdict::new(
                false,
                Cause::NearEnemy,
                format!(
                    "the rest of its route passes within {} of {label}, which its side knows of",
                    distance(reach)
                ),
            ),
            None => Verdict::new(
                true,
                Cause::WayClear,
                format!(
                    "no enemy its side knows of is within {} of the rest of its route",
                    distance(reach)
                ),
            ),
        }
    }

    /// What would become of a unit's waiting order if its contact ended
    /// now, as far as its side knows; or, once only the time it owes holds
    /// it up, why it goes on. `None` when it simply starts, as an order
    /// that came during the contact does, when no order waits, and once the
    /// world has ended.
    pub fn outlook(&self, unit: &Unit) -> Option<Verdict> {
        if self.has_ended() {
            return None;
        }
        match unit.waiting.as_ref()? {
            Waiting::Pending(order) => {
                (unit.strength == Strength::Broken && moves(order)).then(Verdict::broken)
            }
            Waiting::Paused { verdict, .. } if unit.contact.is_none() => verdict.clone(),
            Waiting::Paused { rest, .. } => {
                let mut enemies = self.known_enemies(unit.side, Sight::Suspected);
                enemies.extend(self.fighting_as_known(unit));
                let attacking = matches!(
                    unit.last_response,
                    Some(Response::Attack | Response::Commit)
                );
                Some(self.judge(unit, rest, attacking, enemies))
            }
        }
    }

    /// Closes the order waiting for a unit's contact to end: the unit
    /// holds where it is.
    pub(super) fn close_waiting(&mut self, u: usize, verdict: Verdict) {
        let unit = &self.units[u];
        let Some(waiting) = unit.waiting_order() else {
            return;
        };
        let event = Event::OrderClosed {
            order: waiting.order.clone(),
            unit: unit.id.clone(),
            reason: verdict.why.clone(),
            cause: verdict.cause,
            to: waiting.to.map(|p| self.grid(p)),
        };
        let side = unit.side;
        let now = self.now;
        let unit = &mut self.units[u];
        unit.waiting = None;
        unit.owed_s = 0;
        // A move closed on its way off the map no longer takes it off.
        unit.leaving.take_if(|(order, _)| *order == waiting.order);
        unit.interrupted = Some(waiting.settled(now, verdict));
        self.log(Visibility::Side(side), event);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock;
    use crate::field::scenario::{OnContactText, OrderText};
    use crate::field::stats::Stats;
    use crate::field::testmap::{grid, m, stats, unit, valley_scenario};
    use crate::units::Side;

    fn at(time: &str) -> Time {
        clock::parse(time).expect("a time")
    }

    /// N1 moves north from 08:01, 80 m, or all the way to R1, and meets R1,
    /// which holds. `instructions` ends N1's order. Fog parts them at
    /// 08:10, and once that has lasted a minute (S9), the contact ends.
    fn meeting(instructions: &str, fall_back_m: f64) -> World {
        let mut stats: Stats = stats();
        stats.contact.fall_back_m = fall_back_m;
        let rest = format!(
            "{}{}\n[[orders]]\nat = \"08:00\"\nunit = \"R1\"\naction = \"hold\"\non_contact = {{ response = \"hold\" }}\n\n[[orders]]\nat = \"08:01\"\nunit = \"N1\"\naction = \"move\"\nto = \"{}\"\n{instructions}\n\n[[conditions]]\nkind = \"poor_visibility\"\nfrom = \"08:10\"\nuntil = \"09:00\"\n",
            unit("N1", "nato", "infantry", m(250.0, 20.0)),
            unit("R1", "russia", "infantry", m(250.0, 560.0)),
            grid(m(250.0, 100.0)),
        );
        World::from_scenario(valley_scenario(&rest, true, stats).expect("the scenario loads"))
    }

    fn n1(world: &World) -> &Unit {
        world.unit("N1").expect("N1")
    }

    /// Whether N1's move N1-1 closed or went on, why, and what the log
    /// says.
    fn settled(world: &World) -> (bool, Cause, String) {
        world
            .events()
            .iter()
            .find_map(|e| match &e.event {
                Event::OrderClosed { order, cause, .. } if order == "N1-1" => {
                    Some((false, *cause, e.text.clone()))
                }
                Event::OrderResumed { order, cause, .. } if order == "N1-1" => {
                    Some((true, *cause, e.text.clone()))
                }
                _ => None,
            })
            .expect("N1's move closed or went on")
    }

    const HOLD: &str = "on_contact = { response = \"hold\" }";

    #[test]
    fn a_move_told_to_go_on_passes_an_enemy_its_side_knows_of() {
        // Left to the engine, the move closes: it passes within 500 m of
        // R1.
        let mut world = meeting(HOLD, 500.0);
        world.run();
        let (went_on, cause, text) = settled(&world);
        assert_eq!((went_on, cause), (false, Cause::NearEnemy), "{text}");
        let kept = n1(&world).interrupted.clone().expect("kept");
        assert_eq!((kept.order.as_str(), kept.at), ("N1-1", at("08:11")));
        assert_eq!(kept.action, ActionKind::Move);
        assert!(distance_m(kept.to.expect("a place"), m(250.0, 100.0)) < 1.0);
        assert_eq!(kept.verdict.cause, Cause::NearEnemy);

        // Told to go on, it does.
        let mut world = meeting(&format!("{HOLD}\nafter_contact = \"go_on\""), 500.0);
        world.advance_to(at("08:09"));
        assert!(n1(&world).contact.is_some());
        let outlook = world.outlook(n1(&world)).expect("its move waits");
        assert_eq!((outlook.goes_on, outlook.cause), (true, Cause::ToldToGoOn));
        world.advance_to(at("08:11:10"));
        let (went_on, cause, text) = settled(&world);
        assert_eq!((went_on, cause), (true, Cause::ToldToGoOn), "{text}");
        assert!(n1(&world).is_moving());
        let kept = n1(&world).interrupted.clone().expect("kept");
        assert_eq!(kept.verdict.cause, Cause::ToldToGoOn);

        // Once the move is done, there is nothing left to say of it.
        world.run();
        assert!(distance_m(n1(&world).at, m(250.0, 100.0)) < 1.0);
        assert_eq!(n1(&world).interrupted, None);
    }

    #[test]
    fn a_move_told_to_wait_closes_until_the_next_order() {
        // Left to the engine, the move goes on: with 200 m to fall back,
        // it passes no enemy.
        let mut world = meeting(HOLD, 200.0);
        world.run();
        let (went_on, cause, text) = settled(&world);
        assert_eq!((went_on, cause), (true, Cause::WayClear), "{text}");

        let mut world = meeting(&format!("{HOLD}\nafter_contact = \"wait\""), 200.0);
        world.advance_to(at("08:09"));
        let outlook = world.outlook(n1(&world)).expect("its move waits");
        assert_eq!((outlook.goes_on, outlook.cause), (false, Cause::ToldToWait));
        world.advance_to(at("08:30"));
        let (went_on, cause, text) = settled(&world);
        assert_eq!((went_on, cause), (false, Cause::ToldToWait));
        assert_eq!(text, "N1's order N1-1 was closed: its order says to wait.");
        assert!(!n1(&world).is_moving());
        assert_eq!(world.stuck(), Vec::<String>::new());

        // What became of it stays with the unit until its next order; new
        // instructions alone are not one that moves it.
        let mut order = OrderText::new("N1", ActionKind::Instruct);
        order.after_contact = Some(AfterContact::GoOn);
        world.give(Side::Nato, order).expect("taken");
        assert!(n1(&world).interrupted.is_some());
        world
            .give(Side::Nato, OrderText::new("N1", ActionKind::Hold))
            .expect("taken");
        assert_eq!(n1(&world).interrupted, None);
    }

    #[test]
    fn a_move_paused_at_its_very_end_is_done_when_told_to_wait() {
        let mut world = meeting(&format!("{HOLD}\nafter_contact = \"wait\""), 200.0);
        world.advance_to(at("08:09"));
        let u = world.units.iter().position(|u| u.id == "N1").expect("N1");
        let Some(Waiting::Paused { rest, .. }) = &mut world.units[u].waiting else {
            panic!("N1's move is held up");
        };
        *rest = rest.after(rest.seconds());
        let there = rest.end();
        world.units[u].at = there;
        let outlook = world.outlook(n1(&world)).expect("its move waits");
        assert_eq!((outlook.goes_on, outlook.cause), (true, Cause::There));
        world.run();
        assert_eq!(n1(&world).interrupted, None);
        assert_eq!(n1(&world).waiting, None);
        assert_eq!(n1(&world).at, there);
        assert_eq!(world.stuck(), Vec::<String>::new());
    }

    #[test]
    fn a_probe_ends_a_move_unless_its_order_says_to_go_on() {
        let probe = "on_contact = { response = \"probe\" }";
        // The probe takes the place of the move at the first exchange.
        let mut world = meeting(probe, 200.0);
        world.advance_to(at("08:09"));
        assert_eq!(
            settled(&world),
            (
                false,
                Cause::Probed,
                "N1's order N1-1 was closed: the probe took the place of its move.".to_string()
            )
        );
        let kept = n1(&world).interrupted.clone().expect("kept");
        assert_eq!(kept.verdict.cause, Cause::Probed);
        for (after, goes_on) in [("go_on", true), ("wait", false)] {
            let mut world = meeting(&format!("{probe}\nafter_contact = \"{after}\""), 200.0);
            world.advance_to(at("08:09"));
            assert_eq!(n1(&world).waiting.is_some(), goes_on, "{after}");
            world.run();
            assert_eq!(settled(&world).0, goes_on, "{after}");
        }
    }

    #[test]
    fn a_broken_unit_stops_whatever_its_order_says() {
        let mut world = meeting(&format!("{HOLD}\nafter_contact = \"go_on\""), 200.0);
        world.advance_to(at("08:09"));
        let u = world.units.iter().position(|u| u.id == "N1").expect("N1");
        world.units[u].strength = Strength::Broken;
        let outlook = world.outlook(n1(&world)).expect("its move waits");
        assert_eq!((outlook.goes_on, outlook.cause), (false, Cause::Broken));
        world.run();
        let (went_on, cause, _) = settled(&world);
        assert_eq!((went_on, cause), (false, Cause::Broken));
    }

    #[test]
    fn a_unit_that_withdraws_gives_its_move_up() {
        let withdraw = "on_contact = { response = \"withdraw\" }\nafter_contact = \"go_on\"";
        let mut world = meeting(withdraw, 200.0);
        world.run();
        let fell_back = world.events().iter().any(|e| {
            matches!(&e.event, Event::FallingBack { unit, withdrawal: true, .. } if unit == "N1")
        });
        assert!(fell_back, "N1 withdraws");
        let kept = n1(&world).interrupted.clone().expect("kept");
        assert_eq!(kept.order, "N1-1");
        assert_eq!(
            (kept.verdict.goes_on, kept.verdict.cause),
            (false, Cause::Withdrew)
        );
        assert_eq!(kept.verdict.why, "it withdrew");
        assert!(distance_m(kept.to.expect("a place"), m(250.0, 100.0)) < 1.0);
        assert!(!n1(&world).is_moving());
    }

    #[test]
    fn new_instructions_leave_the_unit_doing_what_it_does() {
        let mut world = meeting("", 200.0);
        world.advance_to(at("08:01:30"));
        assert!(n1(&world).is_moving());
        assert_eq!(n1(&world).on_contact, None);
        let mut instruct = OrderText::new("N1", ActionKind::Instruct);
        instruct.on_contact = Some(OnContactText {
            response: Response::Hold,
            withdraw_at: Some(Strength::Depleted),
            withdraw_to: Some(grid(m(250.0, 20.0))),
        });
        instruct.after_contact = Some(AfterContact::Wait);
        let id = world
            .give(Side::Nato, instruct.clone())
            .expect("the order is taken");
        assert_eq!(id, "N1-2");
        let entry = world.events().last().expect("an entry").clone();
        assert!(
            entry.text.starts_with(
                "Order N1-2 accepted: N1 goes on with what it is doing, under new instructions. In contact it will hold, and withdraw once depleted, to FE "
            ),
            "{}",
            entry.text
        );
        assert!(
            entry
                .text
                .ends_with(". After a contact it waits for its next order."),
            "{}",
            entry.text
        );
        // It moves on, and answers contact as it was told last.
        assert!(n1(&world).is_moving());
        assert_eq!(
            n1(&world).on_contact.as_ref().map(|c| c.response),
            Some(Response::Hold)
        );
        world.run();
        let (went_on, cause, _) = settled(&world);
        assert_eq!((went_on, cause), (false, Cause::ToldToWait));

        // In its contact, its paused move stays, now to go on.
        let mut world = meeting("on_contact = { response = \"hold\" }", 500.0);
        world.advance_to(at("08:09"));
        let mut instruct = OrderText::new("N1", ActionKind::Instruct);
        instruct.after_contact = Some(AfterContact::GoOn);
        world
            .give(Side::Nato, instruct.clone())
            .expect("the order is taken");
        assert_eq!(n1(&world).on_contact, None);
        assert_eq!(
            world.events().last().expect("an entry").text,
            "Order N1-2 accepted: N1 goes on with what it is doing, under new instructions. It has no instruction for contact. After a contact its move goes on."
        );
        world.run();
        let (went_on, cause, _) = settled(&world);
        assert_eq!((went_on, cause), (true, Cause::ToldToGoOn));

        // An order that waits for the contact to end starts under them.
        let mut world = meeting("on_contact = { response = \"hold\" }", 500.0);
        world.advance_to(at("08:09"));
        let mut order = OrderText::new("N1", ActionKind::Move);
        order.to = Some(grid(m(250.0, 60.0)));
        world.give(Side::Nato, order).expect("taken");
        world.give(Side::Nato, instruct).expect("taken");
        let waiting = n1(&world).waiting_order().expect("N1-2 waits");
        assert_eq!((waiting.order.as_str(), waiting.paused), ("N1-2", false));
        // It simply starts, so there is no outlook to give.
        assert_eq!(world.outlook(n1(&world)), None);
        world.advance_to(at("08:12"));
        assert_eq!(n1(&world).after_contact, Some(AfterContact::GoOn));
        assert!(n1(&world).waiting.is_none());
        assert!(
            world.events().iter().any(|e| {
                matches!(&e.event, Event::MoveOrdered { order, .. } if order == "N1-2")
            })
        );
    }

    #[test]
    fn new_instructions_name_no_place_and_need_contact() {
        let mut world = meeting("", 200.0);
        world.advance_to(at("08:00:30"));
        let refused = |world: &mut World, change: fn(&mut OrderText)| {
            let mut order = OrderText::new("N1", ActionKind::Instruct);
            change(&mut order);
            let before = world.events().len();
            let error = world.give(Side::Nato, order).expect_err("refused");
            assert_eq!(world.events().len(), before);
            error.to_string()
        };
        for (change, said) in [
            (
                (|o| o.to = Some("FE 4810 9310".into())) as fn(&mut OrderText),
                "to",
            ),
            (|o| o.via = vec!["FE 4810 9310".into()], "via"),
            (|o| o.at_least_minutes = Some(5), "at_least_minutes"),
        ] {
            let error = refused(&mut world, change);
            assert!(error.contains(said), "{said}: {error}");
        }
        // A stand has no move for a contact to pause.
        let mut hold = OrderText::new("N1", ActionKind::Hold);
        hold.after_contact = Some(AfterContact::GoOn);
        let error = world.give(Side::Nato, hold).expect_err("refused");
        assert!(error.to_string().contains("after_contact"), "{error}");
    }
}
