// SPDX-License-Identifier: AGPL-3.0-or-later
//! Contact on a terrain map: when it starts, its exchanges, and falling
//! back out of it.
//!
//! The procedure is the sector engine's ([`crate::contact`]), from
//! `docs/reference/prototype/contact-and-combat.md`: each commander gets a
//! contact report and a response deadline, 15 minutes for close contact
//! and 30 for routine contact; standing instructions answer early; a unit
//! with no instruction by the deadline gets the default response (J5);
//! each exchange follows the transparent resolution sequence, with the
//! band (J3), one die per side and graduated consequences (J4). Those are
//! kept as they are; what they read off the ground now comes from where
//! the units really are. Only J1, when a contact starts, and J6, where a
//! unit falls back to, are rebuilt for the map.
//!
//! **J1 on the map (placeholder): when units are in contact.** A contact
//! opens, or grows, when
//!
//! 1. units of both sides come so close that the ground they cover
//!    touches: closer than half their two `footprint_m` (S6) added up.
//!    That is close contact, with the 15-minute window;
//! 2. an armed unit sees an enemy unit, at "reported" or better, within
//!    its weapons' reach (`weapon_m`, S8). That is routine contact, with
//!    the 30-minute window.
//!
//! A side whose picture, as the contact opens, puts none of the enemy's
//! units in it within 1 km of where they are, at "suspected" or better,
//! is caught by surprise. Broken units never start or hold a contact.
//!
//! Two enemy units in one contact stay engaged while they are no farther
//! apart than their two `footprint_m` added up, twice the distance that
//! opens a close contact, or while one of them sees the other within its
//! weapons' reach, at "suspected" or better. A unit fighting in a contact
//! gives itself away as a moving one does. So a contact holds a little
//! beyond the distance that opened it, and a unit falling back must get
//! clear before it ends. A unit no longer engaged with any enemy unit in
//! its contact leaves it, unless it is falling back. When no two of its
//! units are engaged, the contact is in a lull: nobody leaves it, and it
//! ends once the lull has lasted `ends_after_s` (S9) and none of its units
//! that is not broken is still falling back. So a moment out of sight,
//! such as a unit falling back past a house, does not end the fight, and
//! the same units do not open a new contact, with a fresh exchange,
//! seconds later. Units engaged again end the lull. Units out of each
//! other's reach do not fight, so an exchange due in a lull waits, a look
//! at a time, until units in the contact are engaged again.
//!
//! **Orders in contact.** Every unit in a new contact stops where it is,
//! and the rest of its move waits until the unit leaves the contact (see
//! "Leaving a contact" below for when it goes on). An order that arrives
//! during the contact waits for it to end instead, and its instruction
//! for contact applies at once. A time cost (J4) holds up whichever
//! order starts next.
//!
//! **Reports in a contact.** As in the sector engine, each side's
//! contact report shows every enemy unit in the contact at "suspected" or
//! better, since the side knows something is there. Before each exchange,
//! an enemy unit engaged with the side's own that its picture no longer
//! puts within 1 km of where it is, at "suspected" or better, because the
//! report has aged or the enemy has moved, is reported again from the
//! contact as suspected.
//!
//! **What the band reads.** For each side: the strength points of its
//! units that count (all but those held in reserve, withdrawing, or with
//! no weapons); whether one of them stands among trees or buildings
//! (cover); and whether a pressing enemy has a river or lake on the
//! straight line to one of them (a crossing). "Shares the enemy's sector"
//! in the consequences (J4) means that the ground the two units cover
//! touches.
//!
//! **J6 on the map (placeholder): where a unit falls back to.** A unit
//! that gives ground or withdraws moves about `fall_back_m` (S9) away
//! from the enemy:
//!
//! 1. to the place its instruction names (`withdraw_to`), when its side
//!    knows of no enemy within `fall_back_m` of it;
//! 2. otherwise back the way it came, to the place `fall_back_m` back
//!    along the ground it has covered, if it has come at least half that
//!    far: it knows that ground, and the enemy most likely lies ahead;
//! 3. otherwise, or when the way back fails the tests below, to the best
//!    of 16 places `fall_back_m` away, one every 22.5 degrees, or as near
//!    as the map's edge allows. The best ends among trees or buildings,
//!    then nearest a unit of its own side that stands farther from the
//!    enemy than it does, then farthest from the enemy.
//!
//! Every place but the first must be reachable by a route at most twice
//! `fall_back_m` long that ends at least half that far from where the
//! unit starts, and farther than it is now from every enemy unit in its
//! contact, where those really are: as the sector engine keeps a unit
//! falling back out of its contact's sectors, the unit knows where its
//! own fight is, whatever its side's picture says of the units in it. On
//! the way, the route keeps at least `fall_back_m` from those units and
//! from every enemy unit its side knows of, where its picture puts it (a
//! suspected report puts it in the middle of a 1 km square); from one
//! already nearer than that, it comes no more than [`NEARER_SLACK_M`]
//! nearer. The place its instruction names must have none of them within
//! `fall_back_m`, and so must the end of the route there, which may be
//! longer; on the way, that route keeps away from them in the same way.
//!
//! **Leaving a contact.** Once a unit is out of its contact, and has got
//! where it was falling back to, the order waiting for the contact to end
//! starts, with two exceptions. A broken unit stays where it is, and an
//! order that would move it closes, whether it is a paused move or an
//! order that came during the contact; an order to hold, observe or
//! reorganize still starts. And a paused move closes if the unit was not
//! attacking and the rest of its route passes within `fall_back_m` of an
//! enemy unit its side knows of, at "suspected" or better, or of an enemy
//! unit that was in the contact with it. With no order waiting, the unit
//! goes back to holding, observing or reorganizing, as before the
//! contact.
//!
//! With nowhere to go, a unit that withdraws stays engaged, and one that
//! gives ground loses one strength step instead, as in the sector engine.
//! A unit falling back stays in its contact until it gets there, and the
//! contact does not end while it falls back, so the move cannot start a
//! new contact with the same enemy at once.

use std::collections::{BTreeMap, BTreeSet};

use olive_drab_terrain::Point;
use olive_drab_terrain::query::distance_m;

use super::log::{ContactId, Event};
use super::picture::label_order;
use super::route::{Description, Route, distance, duration};
use super::scenario::{Action, OnContact, Order};
use super::sight::hiding_at;
use super::stats::Hiding;
use super::world::{LOOK_EVERY_S, Leg, Waiting, Wake, World};
use crate::clock::{self, Time};
use crate::dice::{Category, Relationship, mix};
use crate::events::Visibility;
use crate::judgment::{BandSide, Class, ConsequenceCase, Effect, Sight};
use crate::orders::Response;
use crate::units::{Posture, Preparation, Readiness, Side, Strength, UnitId};

/// A route falling back may come this many metres nearer an enemy that
/// is already within `fall_back_m` than the unit was when it set off, at
/// most: room for a road's bends.
pub const NEARER_SLACK_M: f64 = 50.0;

/// Why a contact ends.
const OUT_OF_REACH: &str = "no unit in it is within reach of an enemy unit in it any more";

/// One contact, open or ended.
#[derive(Clone, Debug)]
pub struct Contact {
    pub id: ContactId,
    /// The units in it now, by their place in the scenario.
    pub(super) members: BTreeSet<usize>,
    /// Every unit that has been in it, in the order they came in.
    pub units: Vec<UnitId>,
    pub opened_at: Time,
    /// When it ended, or merged into another contact.
    pub ended_at: Option<Time>,
    /// Where it opened: the middle of its first units.
    pub at: Point,
    /// The response window in minutes: 15 for close contact, 30
    /// otherwise.
    pub window: u32,
    /// Exchanges resolved so far.
    pub exchanges: u32,
    /// When the next exchange resolves.
    pub next_exchange: Time,
    /// Sides caught by surprise. Counts in the first exchange only.
    pub surprised: BTreeSet<Side>,
    /// Since when no two of its units on opposite sides have been
    /// engaged, while that lasts. The contact ends once it has lasted
    /// `ends_after_s` (S9).
    pub(super) lull_since: Option<Time>,
    /// Whether the exchange due is waiting for units in it to be engaged
    /// again.
    pub(super) exchange_waits: bool,
    /// The enemy units each side has been told are in it: all of them
    /// when a unit of its own came into it, then, at each exchange, those
    /// engaged with its own.
    pub(super) told: BTreeMap<Side, BTreeSet<usize>>,
    /// The last exchange resolved.
    pub(super) last: Option<Fought>,
}

impl Contact {
    pub fn is_open(&self) -> bool {
        self.ended_at.is_none()
    }
}

/// An exchange, once resolved: the dice, and what each unit in it did and
/// what came of it.
#[derive(Clone, Debug)]
pub(super) struct Fought {
    pub(super) number: u32,
    pub(super) at: Time,
    pub(super) nato_roll: u8,
    pub(super) russia_roll: u8,
    pub(super) relationship: Relationship,
    pub(super) units: Vec<FoughtBy>,
}

/// One unit's part in an exchange.
#[derive(Clone, Debug)]
pub(super) struct FoughtBy {
    /// Its place in the scenario.
    pub(super) unit: usize,
    pub(super) response: Response,
    /// Each consequence for it, as the log words it.
    pub(super) effects: Vec<String>,
}

/// A situation that calls for a contact.
struct Trigger {
    units: BTreeSet<usize>,
    close: bool,
    why: Vec<String>,
}

/// Rules from the text that override a chosen response, and one for the
/// map: a unit with no weapons cannot press.
fn forced_response(
    plan: Option<&OnContact>,
    response: Response,
    strength: Strength,
    armed: bool,
) -> Option<(Response, String)> {
    if strength == Strength::Broken && response != Response::Withdraw {
        return Some((Response::Withdraw, "a broken unit must withdraw".into()));
    }
    if let Some(limit) = plan.and_then(|p| p.withdraw_at)
        && strength >= limit
        && response != Response::Withdraw
    {
        return Some((
            Response::Withdraw,
            format!("its instruction says withdraw once {}", limit.label()),
        ));
    }
    if strength >= Strength::Depleted && matches!(response, Response::Attack | Response::Commit) {
        return Some((
            Response::Hold,
            "a depleted unit must reorganize before another deliberate attack".into(),
        ));
    }
    if !armed && response.presses() {
        return Some((Response::Hold, "it has no weapons to press with".into()));
    }
    None
}

/// "a" or "an", for the word that follows.
fn article(word: &str) -> &'static str {
    match word.chars().next() {
        Some('a' | 'e' | 'i' | 'o' | 'u') => "an",
        _ => "a",
    }
}

/// An effect in words, on the map.
fn label(effect: Effect) -> String {
    match effect {
        Effect::GiveGround => "gives ground".into(),
        other => other.label(),
    }
}

/// The middle of some points.
fn middle(points: impl IntoIterator<Item = Point>) -> Point {
    let (mut x, mut y, mut n) = (0_i64, 0_i64, 0_i64);
    for p in points {
        x += i64::from(p[0]);
        y += i64::from(p[1]);
        n += 1;
    }
    if n == 0 {
        return [0, 0];
    }
    [(x / n) as i32, (y / n) as i32]
}

/// Points along a route: each bend, and every 25 m between.
fn along(route: &Route) -> impl Iterator<Item = Point> + '_ {
    let first = route.points.first().copied();
    first
        .into_iter()
        .chain(route.points.windows(2).flat_map(|w| {
            let (a, b) = (w[0], w[1]);
            let steps = (distance_m(a, b) / 25.0).ceil().max(1.0) as i32;
            (1..=steps).map(move |k| {
                let f = f64::from(k) / f64::from(steps);
                [
                    a[0] + (f64::from(b[0] - a[0]) * f).round() as i32,
                    a[1] + (f64::from(b[1] - a[1]) * f).round() as i32,
                ]
            })
        }))
}

/// Whether a route keeps at least `reach` from each of `enemies`, or,
/// from one nearer than that where it begins, comes no more than
/// [`NEARER_SLACK_M`] nearer. `start` holds the distances to them where
/// it begins.
fn keeps_away(route: &Route, enemies: &[(String, Point)], start: &[f64], reach: f64) -> bool {
    along(route).all(|p| {
        enemies
            .iter()
            .zip(start)
            .all(|((_, e), s)| distance_m(p, *e) >= (s - NEARER_SLACK_M).min(reach))
    })
}

impl World {
    /// Where every unit is now.
    pub(super) fn places(&self) -> Vec<Point> {
        self.units.iter().map(|u| u.position(self.now)).collect()
    }

    /// Why two enemy units are in close contact: the ground they cover
    /// touches.
    fn touching(&self, a: usize, b: usize, places: &[Point]) -> Option<String> {
        let d = distance_m(places[a], places[b]);
        let reach = (self.unit_type(a).footprint_m + self.unit_type(b).footprint_m) / 2.0;
        (d <= reach).then(|| {
            format!(
                "{} and {} are {} apart, so the ground they cover touches",
                self.units[a].id,
                self.units[b].id,
                distance(d)
            )
        })
    }

    /// Why two enemy units in one contact are still at close quarters: no
    /// farther apart than their two footprints added up.
    fn still_close(&self, a: usize, b: usize, places: &[Point]) -> Option<String> {
        let d = distance_m(places[a], places[b]);
        let reach = self.unit_type(a).footprint_m + self.unit_type(b).footprint_m;
        (d <= reach).then(|| {
            format!(
                "{} and {} are {} apart, within the {} that keeps them at close quarters",
                self.units[a].id,
                self.units[b].id,
                distance(d),
                distance(reach)
            )
        })
    }

    /// Why `w` can fight `t`: it has weapons, and sees `t` at `at_least`
    /// or better within their reach.
    fn in_range(&self, w: usize, t: usize, at_least: Sight) -> Option<String> {
        let kind = self.unit_type(w);
        let g = self.glances.get(&(w, t))?;
        (kind.is_armed() && g.sight >= at_least && g.distance_m <= kind.weapon_m).then(|| {
            format!(
                "{} sees {} {} away, {}, within its weapons' reach of {}",
                self.units[w].id,
                self.units[t].id,
                distance(g.distance_m),
                g.sight.label(),
                distance(kind.weapon_m)
            )
        })
    }

    /// Why two enemy units are engaged with each other, or `None`.
    fn engaged(&self, a: usize, b: usize, places: &[Point]) -> Option<String> {
        let (ua, ub) = (&self.units[a], &self.units[b]);
        if ua.strength == Strength::Broken
            || ub.strength == Strength::Broken
            || !ua.on_map()
            || !ub.on_map()
        {
            return None;
        }
        self.still_close(a, b, places)
            .or_else(|| self.in_range(a, b, Sight::Suspected))
            .or_else(|| self.in_range(b, a, Sight::Suspected))
    }

    /// Why a contact goes on: two of its units on opposite sides are still
    /// engaged. `None` once no two are.
    pub(super) fn contact_holds(&self, id: ContactId) -> Option<String> {
        let c = self.contacts.get(&id).filter(|c| c.is_open())?;
        let places = self.places();
        for &a in &c.members {
            for &b in c.members.range(a + 1..) {
                if self.units[a].side != self.units[b].side
                    && let Some(why) = self.engaged(a, b, &places)
                {
                    return Some(why);
                }
            }
        }
        None
    }

    /// J1 on the map: finds every pair of enemy units that should be in
    /// contact, and opens, joins or merges contacts for them.
    pub(super) fn check_contacts(&mut self) {
        let places = self.places();
        let n = self.units.len();
        let mut triggers: Vec<Trigger> = Vec::new();
        for a in 0..n {
            for b in a + 1..n {
                let (ua, ub) = (&self.units[a], &self.units[b]);
                if ua.side == ub.side
                    || ua.strength == Strength::Broken
                    || ub.strength == Strength::Broken
                    || !ua.on_map()
                    || !ub.on_map()
                    || (ua.contact.is_some() && ua.contact == ub.contact)
                {
                    continue;
                }
                let (close, why) = if let Some(why) = self.touching(a, b, &places) {
                    (true, why)
                } else if let Some(why) = self
                    .in_range(a, b, Sight::Reported)
                    .or_else(|| self.in_range(b, a, Sight::Reported))
                {
                    (false, why)
                } else {
                    continue;
                };
                // Pairs that share a unit make one trigger.
                let mut merged = Trigger {
                    units: BTreeSet::new(),
                    close: false,
                    why: Vec::new(),
                };
                let mut kept = Vec::new();
                for t in triggers {
                    if t.units.contains(&a) || t.units.contains(&b) {
                        merged.units.extend(t.units);
                        merged.close |= t.close;
                        merged.why.extend(t.why);
                    } else {
                        kept.push(t);
                    }
                }
                merged.units.extend([a, b]);
                merged.close |= close;
                merged.why.push(why);
                kept.push(merged);
                triggers = kept;
            }
        }

        // Contacts that open at the same look are numbered in an order
        // drawn from the seed. In the scenario's order of their units,
        // their numbers, which both sides see, would tell each side
        // something of how the other lists its units.
        let seed = self.scenario.seed;
        triggers.sort_by_key(|t| {
            t.units
                .iter()
                .fold(mix(seed ^ 0x434f_4e54), |key, &u| mix(key ^ u as u64))
        });

        // Each side gets one report per contact for everything this check
        // brought in, even when a contact opened and grew at once.
        let mut newcomers = Vec::new();
        for trigger in triggers {
            newcomers.extend(self.trigger(trigger));
        }
        let mut by_contact: BTreeMap<ContactId, Vec<usize>> = BTreeMap::new();
        for u in newcomers {
            if let Some(id) = self.units[u].contact {
                by_contact.entry(id).or_default().push(u);
            }
        }
        for (id, units) in by_contact {
            self.send_contact_reports(id, &units);
        }
    }

    /// Opens, joins or merges contacts for one trigger. Returns the units
    /// newly brought into contact, who need a contact report.
    fn trigger(&mut self, t: Trigger) -> Vec<usize> {
        let existing: BTreeSet<ContactId> = t
            .units
            .iter()
            .filter_map(|&u| self.units[u].contact)
            .collect();
        let fresh: Vec<usize> = t
            .units
            .iter()
            .copied()
            .filter(|&u| self.units[u].contact.is_none())
            .collect();
        let why = t.why.join("; ");
        let id = match existing.first() {
            None => {
                self.open_contact(&t.units, t.close, &why);
                return fresh;
            }
            Some(&keep) => {
                for &other in existing.iter().skip(1) {
                    self.merge_contacts(keep, other);
                }
                keep
            }
        };
        if t.close {
            let close_window = self.rules().timing.contact.close_contact_window;
            if let Some(c) = self.contacts.get_mut(&id) {
                c.window = c.window.min(close_window);
            }
        }
        if !fresh.is_empty() {
            self.join_contact(id, &fresh, &why);
        }
        fresh
    }

    fn open_contact(&mut self, units: &BTreeSet<usize>, close: bool, why: &str) {
        let now = self.now;
        let id = self.next_contact;
        self.next_contact += 1;
        let times = &self.rules().timing.contact;
        let window = if close {
            times.close_contact_window
        } else {
            times.routine_window
        };

        // Surprise is judged from each side's picture, after this look.
        let surprised: BTreeSet<Side> = Side::BOTH
            .into_iter()
            .filter(|&side| {
                !units
                    .iter()
                    .filter(|&&u| self.units[u].side != side)
                    .any(|&enemy| self.side_knows_unit(side, enemy))
            })
            .collect();

        let all_planned = units.iter().all(|&u| self.units[u].on_contact.is_some());
        let first = if all_planned {
            now
        } else {
            now.plus_minutes(window)
        };
        let at = middle(units.iter().map(|&u| self.units[u].position(now)));
        let ids: Vec<UnitId> = units.iter().map(|&u| self.units[u].id.clone()).collect();
        self.contacts.insert(
            id,
            Contact {
                id,
                members: units.clone(),
                units: ids.clone(),
                opened_at: now,
                ended_at: None,
                at,
                window,
                exchanges: 0,
                next_exchange: first,
                surprised: surprised.clone(),
                lull_since: None,
                exchange_waits: false,
                told: BTreeMap::new(),
                last: None,
            },
        );
        for &u in units {
            self.units[u].contact = Some(id);
            self.pause(u);
        }
        let event = Event::ContactOpened {
            contact: id,
            units: ids,
            around: self.grid(at),
            trigger: why.to_string(),
            window,
            first_exchange: clock::format(first),
            surprised: surprised.into_iter().collect(),
        };
        self.log(Visibility::Master, event);
        self.schedule(
            first,
            Wake::Exchange {
                contact: id,
                number: 1,
            },
        );
    }

    fn join_contact(&mut self, id: ContactId, fresh: &[usize], why: &str) {
        let ids: Vec<UnitId> = fresh.iter().map(|&u| self.units[u].id.clone()).collect();
        if let Some(c) = self.contacts.get_mut(&id) {
            c.members.extend(fresh.iter().copied());
            for unit in &ids {
                if !c.units.contains(unit) {
                    c.units.push(unit.clone());
                }
            }
        }
        for &u in fresh {
            self.units[u].contact = Some(id);
            self.pause(u);
        }
        self.log(
            Visibility::Master,
            Event::ContactJoined {
                contact: id,
                units: ids,
                trigger: why.to_string(),
            },
        );
    }

    fn merge_contacts(&mut self, keep: ContactId, other: ContactId) {
        let now = self.now;
        let Some(o) = self.contacts.get_mut(&other) else {
            return;
        };
        let members = std::mem::take(&mut o.members);
        let told = std::mem::take(&mut o.told);
        let ids = o.units.clone();
        let (window, next) = (o.window, o.next_exchange);
        o.ended_at = Some(now);
        for &u in &members {
            self.units[u].contact = Some(keep);
        }
        let mut reschedule = None;
        if let Some(k) = self.contacts.get_mut(&keep) {
            k.members.extend(members);
            for unit in &ids {
                if !k.units.contains(unit) {
                    k.units.push(unit.clone());
                }
            }
            for (side, enemies) in told {
                k.told.entry(side).or_default().extend(enemies);
            }
            k.window = k.window.min(window);
            k.lull_since = None;
            if next < k.next_exchange {
                k.next_exchange = next;
                reschedule = Some((next, k.exchanges + 1));
            }
        }
        if let Some((at, number)) = reschedule {
            self.schedule(
                at,
                Wake::Exchange {
                    contact: keep,
                    number,
                },
            );
        }
        self.log(
            Visibility::Master,
            Event::ContactJoined {
                contact: keep,
                units: ids,
                trigger: format!("contact {other} merged into it"),
            },
        );
    }

    /// Sends a contact report to each side with a unit among `newcomers`.
    /// The report lists what the side knows of the enemy's units in the
    /// contact: at least "suspected", since it knows something is there.
    fn send_contact_reports(&mut self, id: ContactId, newcomers: &[usize]) {
        let Some(c) = self.contacts.get(&id) else {
            return;
        };
        let members: Vec<usize> = c.members.iter().copied().collect();
        let next_exchange = clock::format(c.next_exchange);
        let immediate = c.next_exchange == self.now;
        let source = format!("contact {id}");
        for side in Side::BOTH {
            if !newcomers.iter().any(|&u| self.units[u].side == side) {
                continue;
            }
            let mut observed = Vec::new();
            let mut enemies: Vec<usize> = members
                .iter()
                .copied()
                .filter(|&u| self.units[u].side != side)
                .collect();
            self.in_secret_order(side, &mut enemies);
            self.tell(side, id, &enemies);
            for enemy in enemies {
                let enemy_id = self.units[enemy].id.clone();
                let known = self.sides[&side]
                    .entry(&enemy_id)
                    .is_some_and(|s| s.in_view && self.aged(s) >= Sight::Suspected);
                if !known {
                    self.report(side, enemy, Sight::Suspected, &source, false, None);
                }
                let s = self.sides[&side].entry(&enemy_id).expect("reported above");
                observed.push((
                    label_order(&s.label),
                    format!("{} at {} ({})", s.label, s.grid, self.aged(s).label()),
                ));
            }
            observed.sort();
            let observed = observed.into_iter().map(|(_, text)| text).collect();
            let own: Vec<usize> = members
                .iter()
                .copied()
                .filter(|&u| self.units[u].side == side)
                .collect();
            let own_units = own
                .iter()
                .map(|&u| {
                    let unit = &self.units[u];
                    format!("{} at {}", unit.id, self.grid(unit.position(self.now)))
                })
                .collect();
            let awaiting = own
                .iter()
                .filter(|&&u| self.units[u].on_contact.is_none())
                .map(|&u| self.units[u].id.clone())
                .collect();
            self.log(
                Visibility::Side(side),
                Event::ContactReport {
                    contact: id,
                    own_units,
                    observed,
                    next_exchange: next_exchange.clone(),
                    immediate,
                    awaiting,
                },
            );
        }
    }

    /// A side learns which enemy units are in a contact of its own: from
    /// now on it takes these to be in it, and no others. A unit fights in
    /// one contact at a time, so the side takes them to be in no other.
    fn tell(&mut self, side: Side, id: ContactId, enemies: &[usize]) {
        for c in self.contacts.values_mut() {
            let told = c.told.entry(side).or_default();
            if c.id == id {
                *told = enemies.iter().copied().collect();
            } else {
                told.retain(|e| !enemies.contains(e));
            }
        }
    }

    /// After each moment: a unit no longer engaged with any enemy unit in
    /// its contact leaves it, unless it is falling back, and a contact in
    /// which no two units have been engaged for `ends_after_s` ends.
    /// While that lull lasts, every unit stays in it.
    pub(super) fn check_disengagement(&mut self) {
        let open: Vec<ContactId> = self
            .contacts
            .values()
            .filter(|c| c.is_open())
            .map(|c| c.id)
            .collect();
        let places = self.places();
        for id in open {
            if !self.note_lull(id) {
                if self.lull_over(id) {
                    let reason = self.out_of_reach(id);
                    self.end_contact(id, &reason);
                }
                continue;
            }
            let members: Vec<usize> = self.contacts[&id].members.iter().copied().collect();
            let out: Vec<usize> = members
                .iter()
                .copied()
                .filter(|&u| {
                    !self.units[u].falling_back
                        && !members.iter().any(|&e| {
                            self.units[e].side != self.units[u].side
                                && self.engaged(u, e, &places).is_some()
                        })
                })
                .collect();
            for u in out {
                let event = Event::ContactLeft {
                    contact: id,
                    unit: self.units[u].id.clone(),
                };
                self.log(Visibility::Side(self.units[u].side), event);
                self.release(u);
            }
        }
    }

    /// A scheduled exchange, due at `due`, comes up on the beat. Units out
    /// of each other's reach do not fight: in a lull, the exchange waits
    /// until units in the contact are engaged again, or the lull is over
    /// and the contact ends.
    pub(super) fn run_exchange(&mut self, id: ContactId, number: u32, due: Time) {
        let Some(c) = self.contacts.get(&id) else {
            return;
        };
        if !c.is_open() || c.exchanges + 1 != number || c.next_exchange != due {
            return; // A stale wake: the contact ended, merged or moved its exchange.
        }
        if !self.note_lull(id) {
            if self.lull_over(id) {
                let reason = self.out_of_reach(id);
                self.end_contact(id, &reason);
            } else {
                self.put_off_exchange(id, number);
            }
            return;
        }
        if let Some(c) = self.contacts.get_mut(&id) {
            c.exchange_waits = false;
        }
        self.refresh_contact_reports(id);
        self.resolve_exchange(id);
    }

    /// Puts a due exchange off to the next look, when units in the
    /// contact may be engaged again. The first time, the log says so.
    fn put_off_exchange(&mut self, id: ContactId, number: u32) {
        let at = self.now.plus_seconds(LOOK_EVERY_S);
        let c = self.contacts.get_mut(&id).expect("an open contact");
        c.next_exchange = at;
        let first = !std::mem::replace(&mut c.exchange_waits, true);
        if first {
            self.log(
                Visibility::Public,
                Event::ExchangeWaits {
                    contact: id,
                    number,
                },
            );
        }
        self.schedule(
            at,
            Wake::Exchange {
                contact: id,
                number,
            },
        );
    }

    /// Before each exchange: a side knows that the enemy units engaged
    /// with its own are there. One its picture no longer puts within
    /// 1 km of where it is, at "suspected" or better, because the report
    /// has aged or the enemy has moved, is reported again from the
    /// contact as suspected, as when the contact opened.
    fn refresh_contact_reports(&mut self, id: ContactId) {
        let places = self.places();
        let members: Vec<usize> = self.contacts[&id].members.iter().copied().collect();
        let source = format!("contact {id}");
        for side in Side::BOTH {
            let mut enemies: Vec<usize> = members
                .iter()
                .copied()
                .filter(|&e| {
                    self.units[e].side != side
                        && members.iter().any(|&own| {
                            self.units[own].side == side && self.engaged(own, e, &places).is_some()
                        })
                })
                .collect();
            self.in_secret_order(side, &mut enemies);
            self.tell(side, id, &enemies);
            for enemy in enemies {
                if !self.side_knows_unit(side, enemy) {
                    self.report(side, enemy, Sight::Suspected, &source, true, None);
                }
            }
        }
    }

    /// Strength points of a side's armed units among `members`.
    fn side_points(&self, members: &[usize], side: Side) -> u32 {
        members
            .iter()
            .filter(|&&u| self.units[u].side == side && self.unit_type(u).is_armed())
            .map(|&u| {
                self.rules()
                    .judgment
                    .strength_points(self.units[u].strength)
            })
            .sum()
    }

    /// Whether a river or lake lies on the straight line between two
    /// points, away from either end.
    fn water_between(&self, a: Point, b: Point) -> bool {
        let terrain = &self.scenario.terrain;
        let cell = f64::from(terrain.frame().cell_m);
        terrain.profile(a, b).is_some_and(|p| {
            p.samples
                .iter()
                .any(|s| s.cover.is_water() && s.along_m > cell && s.along_m < p.length_m - cell)
        })
    }

    /// One exchange of the transparent resolution sequence.
    fn resolve_exchange(&mut self, id: ContactId) {
        let now = self.now;
        let (number, surprised) = {
            let c = self.contacts.get_mut(&id).expect("an open contact");
            c.exchanges += 1;
            (c.exchanges, c.surprised.clone())
        };
        // The units in the scenario's order. Never by callsign: what a
        // unit's name is must change nothing in the fight, or a side
        // could learn something of the enemy's names from how its own
        // units fare.
        let members: Vec<usize> = self.contacts[&id].members.iter().copied().collect();
        let places = self.places();
        let armed: Vec<bool> = (0..self.units.len())
            .map(|u| self.unit_type(u).is_armed())
            .collect();

        // 1-2. Freeze the snapshot and confirm each unit's response.
        let mut responses: BTreeMap<usize, Response> = BTreeMap::new();
        for &u in &members {
            let unit = &self.units[u];
            let plan = unit.on_contact.clone();
            let (mut response, mut source) = match &plan {
                Some(p) => (p.response, "standing instruction".to_string()),
                None if !armed[u] => (
                    Response::Withdraw,
                    "no instruction by the deadline; default for an untenable position: it has no weapons to fight with (J5)"
                        .to_string(),
                ),
                None => {
                    let own = self.side_points(&members, unit.side);
                    let enemy = self.side_points(&members, unit.side.other());
                    let (r, why) = self.rules().judgment.default_response(
                        unit.strength,
                        unit.readiness,
                        own,
                        enemy,
                    );
                    (
                        r,
                        format!(
                            "no instruction by the deadline; default for {} {why} (J5)",
                            article(why)
                        ),
                    )
                }
            };
            if let Some((forced, why)) =
                forced_response(plan.as_ref(), response, unit.strength, armed[u])
            {
                response = forced;
                source = why;
            }
            responses.insert(u, response);
            let event = Event::ResponseChosen {
                contact: id,
                unit: unit.id.clone(),
                response,
                source,
            };
            self.log(Visibility::Side(unit.side), event);
        }

        // A Reserve unit stays out while others of its side are committed.
        let held: BTreeSet<usize> = members
            .iter()
            .copied()
            .filter(|&u| {
                let side = self.units[u].side;
                responses[&u] == Response::Reserve
                    && members.iter().any(|&m| {
                        self.units[m].side == side
                            && !matches!(responses[&m], Response::Reserve | Response::Withdraw)
                    })
            })
            .collect();
        let counted =
            |u: usize| !held.contains(&u) && responses[&u] != Response::Withdraw && armed[u];

        // 3-4. Set the comparison and choose the band (J3).
        let call = {
            let rules = self.rules();
            let terrain = &self.scenario.terrain;
            let band_side = |side: Side| -> BandSide {
                let own: Vec<usize> = members
                    .iter()
                    .copied()
                    .filter(|&u| self.units[u].side == side && counted(u))
                    .collect();
                let behind_crossing = members
                    .iter()
                    .copied()
                    .filter(|&e| {
                        self.units[e].side != side
                            && counted(e)
                            && Class::of(responses[&e]).presses()
                    })
                    .any(|e| {
                        own.iter()
                            .any(|&u| self.water_between(places[e], places[u]))
                    });
                BandSide {
                    points: own
                        .iter()
                        .map(|&u| rules.judgment.strength_points(self.units[u].strength))
                        .sum(),
                    presses: own.iter().any(|&u| Class::of(responses[&u]).presses()),
                    preparation: own
                        .iter()
                        .map(|&u| self.units[u].preparation)
                        .max()
                        .unwrap_or(Preparation::Unprepared),
                    in_cover: own
                        .iter()
                        .any(|&u| hiding_at(terrain, places[u]) != Hiding::Open),
                    behind_crossing,
                    surprised: number == 1 && surprised.contains(&side),
                    shaken: own
                        .iter()
                        .any(|&u| self.units[u].readiness == Readiness::Shaken),
                }
            };
            rules
                .judgment
                .band(&band_side(Side::Nato), &band_side(Side::Russia))
        };

        // 5. Roll one die per side; read it through the band.
        let nato_roll = self.dice.d6(id, number, Side::Nato);
        let russia_roll = self.dice.d6(id, number, Side::Russia);
        let (nato, russia) = {
            let bands = &self.rules().timing.dice;
            (
                Category::from_roll(nato_roll, bands).shifted(call.band_for(Side::Nato)),
                Category::from_roll(russia_roll, bands).shifted(call.band_for(Side::Russia)),
            )
        };

        // 6. Compare the results.
        let relationship = Relationship::compare(nato, russia);
        self.log(
            Visibility::Master,
            Event::ExchangeJudged {
                contact: id,
                number,
                band: call,
                nato,
                russia,
                relationship,
            },
        );
        self.log(
            Visibility::Public,
            Event::ExchangeRolled {
                contact: id,
                number,
                nato_roll,
                russia_roll,
                relationship,
            },
        );
        let c = self.contacts.get_mut(&id).expect("an open contact");
        c.last = Some(Fought {
            number,
            at: now,
            nato_roll,
            russia_roll,
            relationship,
            units: responses
                .iter()
                .map(|(&unit, &response)| FoughtBy {
                    unit,
                    response,
                    effects: Vec::new(),
                })
                .collect(),
        });
        self.note_fire_on_protected_sites(id, number, &members, &places);

        // 7. Apply graduated consequences (J4), unit by unit in order.
        let strongest = |side: Side| -> Option<Class> {
            members
                .iter()
                .filter(|&&u| self.units[u].side == side && !held.contains(&u))
                .map(|u| Class::of(responses[u]))
                .max()
        };
        let mut plans = Vec::new();
        for &u in &members {
            let side = self.units[u].side;
            let case = ConsequenceCase {
                response: responses[&u],
                held_in_reserve: held.contains(&u),
                outcome: relationship.for_side(side),
                enemy: strongest(side.other()),
                same_sector: members.iter().any(|&e| {
                    self.units[e].side != side
                        && self.units[e].strength != Strength::Broken
                        && self.touching(u, e, &places).is_some()
                }),
            };
            plans.push((u, self.rules().judgment.consequences(&case)));
        }
        for (u, effects) in plans {
            for effect in effects {
                self.apply_effect(id, u, effect, &members);
            }
        }

        // 8. Update postures, and close the move of a unit that probed.
        for &u in &members {
            if self.units[u].contact != Some(id) {
                continue;
            }
            let response = responses[&u];
            self.units[u].last_response = Some(response);
            if self.units[u].falling_back {
                continue;
            }
            self.units[u].posture = match response {
                Response::Attack | Response::Commit => Posture::Attacking,
                Response::Probe => Posture::Probing,
                Response::Withdraw => Posture::Withdrawing,
                Response::Hold | Response::Prepare | Response::Reserve => Posture::Holding,
            };
            if response == Response::Probe
                && matches!(self.units[u].waiting, Some(Waiting::Paused { .. }))
            {
                self.close_waiting(u, "the probe took the place of its move");
            }
        }

        // 9. Set the next window, or end the contact. One in which nobody
        // is engaged any more ends once the lull has lasted (S9).
        if !self.note_lull(id) && self.lull_over(id) {
            let reason = self.out_of_reach(id);
            self.end_contact(id, &reason);
            return;
        }
        let c = self.contacts.get_mut(&id).expect("an open contact");
        c.next_exchange = now.plus_minutes(c.window);
        let (at, next) = (c.next_exchange, c.exchanges + 1);
        self.schedule(
            at,
            Wake::Exchange {
                contact: id,
                number: next,
            },
        );
    }

    /// Whether two of a contact's units on opposite sides are engaged now.
    /// Starts the contact's lull when none are, and ends it when some
    /// are again.
    fn note_lull(&mut self, id: ContactId) -> bool {
        let engaged = self.contact_holds(id).is_some();
        let now = self.now;
        if let Some(c) = self.contacts.get_mut(&id) {
            if engaged {
                c.lull_since = None;
            } else {
                c.lull_since.get_or_insert(now);
            }
        }
        engaged
    }

    /// Whether a contact's lull has lasted `ends_after_s` (S9), and none
    /// of its units is still falling back: a unit stays in its contact
    /// until it gets where it was falling back to, so the move cannot
    /// start a new contact with the same enemy.
    fn lull_over(&self, id: ContactId) -> bool {
        let after = self.scenario.stats.contact.ends_after_s;
        let Some(c) = self.contacts.get(&id) else {
            return false;
        };
        let falling_back = c.members.iter().any(|&u| {
            let unit = &self.units[u];
            unit.falling_back && unit.strength != Strength::Broken
        });
        !falling_back
            && c.lull_since
                .is_some_and(|since| f64::from(self.now.seconds_since(since)) >= after)
    }

    /// Why a contact ends when its lull is over.
    fn out_of_reach(&self, id: ContactId) -> String {
        let lull = self
            .contacts
            .get(&id)
            .and_then(|c| c.lull_since)
            .map_or(0, |since| self.now.seconds_since(since));
        if lull > 0 {
            format!(
                "no unit in it has been within reach of an enemy unit in it for {}",
                duration(f64::from(lull))
            )
        } else {
            OUT_OF_REACH.to_string()
        }
    }

    /// Applies one consequence and logs it for the unit's side. A move it
    /// causes is logged after the consequence. `members` is the contact's
    /// units at the snapshot.
    fn apply_effect(&mut self, id: ContactId, u: usize, effect: Effect, members: &[usize]) {
        let side = self.units[u].side;
        let time_cost = self.rules().judgment.consequences.time_cost_minutes;
        let mut note = label(effect);
        match effect {
            Effect::StrengthDown | Effect::WithdrawFails => {
                let unit = &mut self.units[u];
                unit.strength = unit.strength.weaker();
                note += &format!(": now {}", unit.strength.label());
            }
            Effect::ReadinessDown => note = self.lose_readiness(u, time_cost),
            Effect::TimeCost(minutes) => {
                if !self.delay(u, minutes) {
                    note += " (no order waiting to delay)";
                }
            }
            Effect::PreparationUp => {
                let unit = &mut self.units[u];
                unit.preparation = unit.preparation.improved();
                note += &format!(": now {}", unit.preparation.label());
            }
            Effect::GiveGround | Effect::Withdraw | Effect::PressuredWithdraw => {
                let withdrawal = effect != Effect::GiveGround;
                let preferred = if withdrawal {
                    self.units[u]
                        .on_contact
                        .as_ref()
                        .and_then(|p| p.withdraw_to)
                } else {
                    None
                };
                match self.fall_back_route(u, preferred) {
                    Some((route, description, why)) => {
                        let to = self.grid(route.end());
                        self.consequence(id, u, format!("{note} to {to}"));
                        self.fall_back(u, route, &description, why, withdrawal);
                        if effect == Effect::PressuredWithdraw {
                            let pressure = self.rules().timing.contact.pressured_withdrawal;
                            let readiness = self.lose_readiness(u, pressure);
                            self.consequence(id, u, readiness);
                        }
                        return;
                    }
                    None if withdrawal => {
                        note = "finds no safe way to withdraw and stays engaged".into();
                    }
                    None => {
                        let unit = &mut self.units[u];
                        unit.strength = unit.strength.weaker();
                        note = format!(
                            "has nowhere safe to give ground and loses one strength step instead: now {}",
                            unit.strength.label()
                        );
                    }
                }
            }
            Effect::CloseOrder => {
                self.consequence(id, u, note);
                self.close_waiting(u, "its attack was beaten off");
                return;
            }
            Effect::Reveal => {
                let source = format!("contact {id}");
                let mut enemies: Vec<usize> = members
                    .iter()
                    .copied()
                    .filter(|&e| self.units[e].side != side)
                    .collect();
                self.in_secret_order(side, &mut enemies);
                for e in enemies {
                    self.report(side, e, Sight::Confirmed, &source, true, None);
                }
            }
        }
        self.consequence(id, u, note);
    }

    fn consequence(&mut self, id: ContactId, u: usize, effect: String) {
        let last = self.contacts.get_mut(&id).and_then(|c| c.last.as_mut());
        if let Some(by) = last.and_then(|l| l.units.iter_mut().find(|b| b.unit == u)) {
            by.effects.push(effect.clone());
        }
        let event = Event::Consequence {
            contact: id,
            unit: self.units[u].id.clone(),
            effect,
        };
        self.log(Visibility::Side(self.units[u].side), event);
    }

    /// Steady (or recovering) to shaken. A unit already shaken pays a time
    /// cost instead. Returns the consequence in words.
    fn lose_readiness(&mut self, u: usize, minutes: u32) -> String {
        if self.units[u].readiness == Readiness::Shaken {
            if self.delay(u, minutes) {
                format!("is already shaken and loses {minutes} minutes instead")
            } else {
                "is already shaken; with no order waiting, it loses no time".to_string()
            }
        } else {
            self.units[u].readiness = Readiness::Shaken;
            "loses readiness: now shaken".to_string()
        }
    }

    /// Holds up the order waiting for a unit's contact to end by
    /// `minutes`. Returns false if no order is waiting.
    fn delay(&mut self, u: usize, minutes: u32) -> bool {
        let unit = &mut self.units[u];
        if unit.waiting.is_none() {
            return false;
        }
        unit.owed_s += minutes * 60;
        true
    }

    /// Closes the order waiting for a unit's contact to end: the unit
    /// holds where it is.
    fn close_waiting(&mut self, u: usize, reason: &str) {
        let unit = &mut self.units[u];
        let Some(waiting) = unit.waiting.take() else {
            return;
        };
        unit.owed_s = 0;
        // A move closed on its way off the map no longer takes it off.
        unit.leaving
            .take_if(|(order, _)| *order == waiting.order_id());
        let event = Event::OrderClosed {
            order: waiting.order_id().to_string(),
            unit: unit.id.clone(),
            reason: reason.to_string(),
        };
        let side = unit.side;
        self.log(Visibility::Side(side), event);
    }

    /// J6 on the map: the route a unit falling back out of a contact
    /// takes, and why it goes that way. `None` if there is nowhere safe.
    fn fall_back_route(
        &self,
        unit: usize,
        preferred: Option<Point>,
    ) -> Option<(Route, Description, String)> {
        let now = self.now;
        let side = self.units[unit].side;
        let here = self.units[unit].position(now);
        let reach = self.scenario.stats.contact.fall_back_m;
        let terrain = &self.scenario.terrain;
        // The enemy units it falls back from: those in its contact, where
        // they really are. As the sector engine keeps a unit falling back
        // out of its contact's sectors, the unit knows where its own fight
        // is, whatever its side's picture says of the units in it.
        let fighting: Vec<(String, Point)> = self.units[unit]
            .contact
            .and_then(|id| self.contacts.get(&id))
            .map(|c| {
                c.members
                    .iter()
                    .filter(|&&e| self.units[e].side != side)
                    .map(|&e| (self.label_for(side, e), self.units[e].position(now)))
                    .collect()
            })
            .unwrap_or_default();
        // It keeps away from those and from every enemy unit its side
        // knows of, where its picture puts them. Should none be left in
        // its contact, it falls back from those it knows of.
        let known = self.known_enemies(side, Sight::Suspected);
        let from: Vec<Point> = if fighting.is_empty() {
            &known
        } else {
            &fighting
        }
        .iter()
        .map(|(_, p)| *p)
        .collect();
        let enemies: Vec<(String, Point)> = fighting.into_iter().chain(known).collect();
        let nearest_enemy = |p: Point| {
            enemies
                .iter()
                .map(|(_, e)| distance_m(p, *e))
                .fold(f64::INFINITY, f64::min)
        };
        let start: Vec<f64> = enemies.iter().map(|(_, e)| distance_m(here, *e)).collect();
        let mover = self.mover(unit);

        // The place its instruction names, however far: the route there
        // must end clear of the enemy, even where it stops short, and keep
        // away from the enemy on the way.
        if let Some(to) = preferred
            && nearest_enemy(to) > reach
            && let Ok(route) = mover.route(here, &[], to)
            && route.length_m() >= 1.0
            && nearest_enemy(route.end()) > reach
            && keeps_away(&route, &enemies, &start, reach)
        {
            let description = mover.describe(&route, terrain);
            let why = format!(
                "the place its instruction names, with no enemy reported within {} of it",
                distance(reach)
            );
            return Some((route, description, why));
        }

        // Friends behind it: farther from the enemy than it is now. One
        // nearer the enemy is no way back.
        let behind = nearest_enemy(here);
        let friends: Vec<(&str, Point)> = self
            .units
            .iter()
            .enumerate()
            .filter(|(i, u)| *i != unit && u.side == side && u.on_map())
            .map(|(_, u)| (u.id.as_str(), u.position(now)))
            .filter(|(_, p)| enemies.is_empty() || nearest_enemy(*p) > behind)
            .collect();
        // The places to try: the way back first, then one every 22.5
        // degrees. A place beyond the map's edge becomes the nearest
        // place 10 m inside it.
        let (width, height) = terrain.frame().size_dm();
        let back = self.way_back(unit, reach);
        let around = (0..16).map(|k| {
            let bearing = (f64::from(k) * 22.5).to_radians();
            [
                (here[0] + (bearing.sin() * reach * 10.0).round() as i32).clamp(100, width - 100),
                (here[1] + (bearing.cos() * reach * 10.0).round() as i32).clamp(100, height - 100),
            ]
        });
        let targets = back
            .map(|p| (true, p))
            .into_iter()
            .chain(around.map(|p| (false, p)));
        // The best place so far: the way back, among trees or buildings,
        // how far from the nearest friend in 100 m steps, and how far
        // from the enemy.
        let mut best: Option<((bool, bool, i64, f64), Route)> = None;
        let mut tried = BTreeSet::new();
        for (came, target) in targets {
            if !tried.insert(target) {
                continue;
            }
            let Ok(route) = mover.route(here, &[], target) else {
                continue;
            };
            let end = route.end();
            if route.length_m() > 2.0 * reach || distance_m(here, end) < reach / 2.0 {
                continue;
            }
            let farther = from
                .iter()
                .all(|e| distance_m(end, *e) > distance_m(here, *e));
            if !farther || !keeps_away(&route, &enemies, &start, reach) {
                continue;
            }
            let cover = hiding_at(terrain, end) != Hiding::Open;
            let friend = friends
                .iter()
                .map(|(_, f)| distance_m(end, *f))
                .fold(f64::INFINITY, f64::min);
            let steps = if friend.is_finite() {
                (friend / 100.0).round() as i64
            } else {
                i64::MAX
            };
            let key = (came, cover, steps, nearest_enemy(end));
            let better = match &best {
                None => true,
                Some(((b, c, s, e), _)) => came
                    .cmp(b)
                    .then(cover.cmp(c))
                    .then(s.cmp(&steps))
                    .then(key.3.total_cmp(e))
                    .is_gt(),
            };
            if better {
                best = Some((key, route));
            }
        }
        let ((came, ..), route) = best?;
        let end = route.end();

        let mut reasons = Vec::new();
        if came {
            reasons.push("back the way it came".to_string());
        }
        let mut near: Vec<&str> = enemies
            .iter()
            .filter(|(label, e)| !label.is_empty() && distance_m(here, *e) <= 3.0 * reach)
            .map(|(label, _)| label.as_str())
            .collect();
        near.sort_by_key(|label| label_order(label));
        near.dedup();
        reasons.push(match near.as_slice() {
            [] => "away from the enemy".to_string(),
            labels => format!("away from {}", labels.join(" and ")),
        });
        let hiding = hiding_at(terrain, end);
        if hiding != Hiding::Open {
            reasons.push(format!("to cover {}", hiding.label()));
        }
        if let Some((friend, d)) = friends
            .iter()
            .map(|(id, f)| (*id, distance_m(end, *f)))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .filter(|(_, d)| *d <= 2.0 * reach)
        {
            reasons.push(format!("{} from {friend}", distance(d)));
        }
        let description = mover.describe(&route, terrain);
        Some((route, description, reasons.join(", ")))
    }

    /// The place `back_m` back along the way a unit came, over the ground
    /// it has covered since the scenario started: `None` when it has come
    /// less than half that far.
    fn way_back(&self, unit: usize, back_m: f64) -> Option<Point> {
        let u = &self.units[unit];
        let now = self.now;
        let mut path = vec![u.start];
        for leg in u.legs.iter().filter(|l| l.start <= now) {
            let done = leg.route.until(f64::from(now.seconds_since(leg.start)));
            path.extend(done.points);
        }
        let mut left = back_m;
        for w in path.windows(2).rev() {
            let (from, to) = (w[1], w[0]);
            let d = distance_m(from, to);
            if d > 0.0 && d >= left {
                let f = left / d;
                let step = |a: i32, b: i32| a + (f64::from(b - a) * f).round() as i32;
                return Some([step(from[0], to[0]), step(from[1], to[1])]);
            }
            left -= d;
        }
        (back_m - left >= back_m / 2.0).then_some(path[0])
    }

    /// Starts a unit falling back along `route`. The move it was making,
    /// or that its contact paused, is replaced; an order that arrived
    /// during the contact still waits. The unit stays in its contact until
    /// it gets there.
    fn fall_back(
        &mut self,
        u: usize,
        route: Route,
        description: &Description,
        why: String,
        withdrawal: bool,
    ) {
        let now = self.now;
        self.arrive_if_due(u);
        let stopped = self.stop(u);
        let paused = match self.units[u].waiting.take() {
            Some(Waiting::Paused { order, .. }) => Some(order),
            other => {
                self.units[u].waiting = other;
                None
            }
        };
        let replaces = stopped.or(paused);
        // The move it replaces no longer takes it off the map.
        if let Some(replaced) = &replaces {
            self.units[u]
                .leaving
                .take_if(|(order, _)| order == replaced);
        }
        let kind = if withdrawal { "withdraw" } else { "fall-back" };
        let order = loop {
            self.engine_orders += 1;
            let name = format!("{}-{kind}-{}", self.units[u].id, self.engine_orders);
            // A commander may have given an order this name already.
            if self.order_ids.insert(name.clone()) {
                break name;
            }
        };
        let leg = Leg {
            order: order.clone(),
            start: now,
            planned: route.clone(),
            route,
        };
        let event = Event::FallingBack {
            order,
            unit: self.units[u].id.clone(),
            withdrawal,
            to: self.grid(leg.route.end()),
            distance_m: leg.route.length_m().round() as u32,
            takes: duration(leg.route.seconds()),
            arrives: clock::format(leg.end()),
            why,
            replaces,
        };
        self.log(Visibility::Side(self.units[u].side), event);
        self.start_leg(u, leg, description);

        // A withdrawing unit keeps withdrawing if contacted again. A unit
        // that gave ground keeps its instruction, but no longer presses.
        let unit = &mut self.units[u];
        unit.falling_back = true;
        unit.posture = Posture::Withdrawing;
        unit.preparation = Preparation::Unprepared;
        unit.on_contact = if withdrawal {
            Some(OnContact {
                response: Response::Withdraw,
                withdraw_at: None,
                withdraw_to: None,
            })
        } else {
            unit.on_contact.take().map(|p| OnContact {
                response: if p.response.presses() {
                    Response::Hold
                } else {
                    p.response
                },
                ..p
            })
        };
    }

    /// Takes a unit out of its contact. Unless it is still falling back,
    /// [`World::after_contact`] decides what it does next.
    pub(super) fn release(&mut self, u: usize) {
        let unit = &mut self.units[u];
        let Some(id) = unit.contact.take() else {
            return;
        };
        let last = unit.last_response.take();
        let side = unit.side;
        // Every enemy unit that has been in the contact.
        let fought: Vec<usize> = self.contacts.get(&id).map_or_else(Vec::new, |c| {
            c.units
                .iter()
                .filter_map(|id| self.units.iter().position(|x| x.id == *id))
                .filter(|&e| self.units[e].side != side)
                .collect()
        });
        if let Some(c) = self.contacts.get_mut(&id) {
            c.members.remove(&u);
        }
        let unit = &mut self.units[u];
        if unit.falling_back {
            return; // It goes on once it gets there.
        }
        if !unit.is_moving() {
            unit.posture = unit.stance.posture();
        }
        let attacking = matches!(last, Some(Response::Attack | Response::Commit));
        self.after_contact(u, &fought, attacking);
    }

    /// What a unit does once it is out of its contact, and has got where
    /// it was falling back to: the order waiting for the contact to end
    /// starts. A broken unit stays where it is instead, and an order that
    /// would move it closes, be it a paused move or an order that came
    /// during the contact; one to hold, observe or reorganize where it
    /// stands still starts. So does a paused move whose rest passes within
    /// `fall_back_m` of an enemy unit its side knows of, or of one in
    /// `fought`, unless the unit was attacking.
    pub(super) fn after_contact(&mut self, u: usize, fought: &[usize], attacking: bool) {
        let unit = &self.units[u];
        let Some(waiting) = &unit.waiting else {
            return;
        };
        let stands = matches!(
            waiting,
            Waiting::Pending(Order {
                action: Action::Hold | Action::Observe | Action::Reorganize,
                ..
            })
        );
        if unit.strength == Strength::Broken && !stands {
            self.close_waiting(u, "it is broken");
            return;
        }
        let side = unit.side;
        let rest = match &unit.waiting {
            Some(Waiting::Paused { rest, .. }) if !attacking => Some(rest.clone()),
            _ => None,
        };
        if let Some(rest) = rest {
            let reach = self.scenario.stats.contact.fall_back_m;
            let mut enemies = self.known_enemies(side, Sight::Suspected);
            for &e in fought {
                enemies.push((self.label_for(side, e), self.units[e].position(self.now)));
            }
            // The first by label, never by the scenario's order.
            enemies.sort_by_key(|(label, _)| label_order(label));
            let near = enemies.iter().find(|(label, e)| {
                !label.is_empty() && along(&rest).any(|p| distance_m(p, *e) <= reach)
            });
            if let Some((label, _)) = near {
                let reason = format!(
                    "the rest of its route passes within {} of {label}, which its side knows of",
                    distance(reach)
                );
                self.close_waiting(u, &reason);
                return;
            }
        }
        self.start_waiting(u);
    }

    /// A side's label for an enemy unit, or nothing if its picture has
    /// none yet.
    pub(super) fn label_for(&self, side: Side, enemy: usize) -> String {
        self.sides[&side]
            .entry(&self.units[enemy].id)
            .map_or_else(String::new, |s| s.label.clone())
    }

    /// Ends a contact: every unit in it leaves it.
    pub(super) fn end_contact(&mut self, id: ContactId, reason: &str) {
        let Some(c) = self.contacts.get_mut(&id) else {
            return;
        };
        if !c.is_open() {
            return;
        }
        c.ended_at = Some(self.now);
        let members: Vec<usize> = c.members.iter().copied().collect();
        self.log(
            Visibility::Public,
            Event::Disengaged {
                contact: id,
                reason: reason.to_string(),
            },
        );
        for u in members {
            self.release(u);
        }
    }
}
