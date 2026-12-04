// SPDX-License-Identifier: AGPL-3.0-or-later
//! Contact: triggers, response windows, the resolution sequence and
//! disengagement.
//!
//! From `docs/reference/prototype/contact-and-combat.md`:
//!
//! - When contact starts, the active order of every affected unit pauses.
//!   Unrelated orders continue.
//! - Each commander gets a contact report and a response deadline: 15
//!   active minutes for immediate close contact, 30 for routine contact.
//! - A commander may answer early with a standing instruction. When every
//!   unit in a new contact already has one, the first exchange resolves at
//!   once; otherwise it waits for the deadline, and a unit with no
//!   instruction gets the default response (J5).
//! - Each exchange follows the transparent resolution sequence: freeze the
//!   snapshot, confirm each response, set the comparison and band (J3),
//!   roll one die per side, compare, and apply consequences (J4).
//! - While the forces still share or contest a position, the next exchange
//!   follows one response window later. Once they no longer do, the contact
//!   is disengaged and each paused order resumes or closes.
//!
//! **J1 (placeholder): when a situation becomes a contact.** The rules
//! leave this to the GM ("contact is about a decision being required, not
//! about a marker merely being nearby"). The engine opens a contact when:
//!
//! 1. eligible units of both sides are in the same sector (close contact);
//! 2. a unit sets off into a sector where an eligible enemy is, and its
//!    side's picture puts an enemy there at "reported" or better (routine);
//! 3. eligible units of both sides are in the same control pair (routine).
//!
//! Every other sighting is only a report. When the two sides meet in one
//! sector (trigger 1), a side whose picture did not show any of the
//! enemy's units in or next to that sector is caught by surprise. Broken
//! units never start or hold a contact: they no longer contest.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use serde::Serialize;

use crate::clock::{self, Time};
use crate::dice::{Category, Relationship};
use crate::events::{Event, Visibility};
use crate::judgment::{self, BandSide, Class, ConsequenceCase, Effect, Sight};
use crate::map::{SectorId, Terrain};
use crate::movement;
use crate::orders::{ContactPlan, Response, Step, Timer};
use crate::units::{Posture, Preparation, Readiness, Side, Strength, Unit, UnitId};
use crate::world::{Wake, World};

/// A contact's number, from 1.
pub type ContactId = u32;

/// One open contact.
#[derive(Clone, Debug, Serialize)]
pub struct Contact {
    pub id: ContactId,
    pub units: BTreeSet<UnitId>,
    pub sectors: BTreeSet<SectorId>,
    pub opened_at: Time,
    /// The response window: 15 minutes for close contact, 30 otherwise.
    pub window: u32,
    /// Exchanges resolved so far.
    pub exchanges: u32,
    /// When the next exchange resolves.
    pub next_exchange: Time,
    /// Sides caught by surprise. Counts in the first exchange only.
    pub surprised: BTreeSet<Side>,
}

/// A situation that calls for a contact.
struct Trigger {
    units: BTreeSet<UnitId>,
    sectors: BTreeSet<SectorId>,
    close: bool,
    why: String,
}

/// Rules from the text that override a chosen response.
fn forced_response(
    plan: Option<&ContactPlan>,
    response: Response,
    strength: Strength,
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
    None
}

fn sector_list(sectors: &BTreeSet<SectorId>) -> Vec<SectorId> {
    sectors.iter().cloned().collect()
}

impl World {
    /// J1: finds every situation that calls for a contact and opens, joins
    /// or merges contacts for it.
    pub(crate) fn check_contacts(&mut self) {
        let mut triggers = Vec::new();
        let eligible: Vec<&Unit> = self.units.values().filter(|u| u.is_eligible()).collect();

        // 1. Opposing units in the same sector.
        let mut by_sector: BTreeMap<&str, Vec<&Unit>> = BTreeMap::new();
        for u in &eligible {
            by_sector.entry(u.sector.as_str()).or_default().push(u);
        }
        for (sector, here) in &by_sector {
            let sides: BTreeSet<Side> = here.iter().map(|u| u.side).collect();
            if sides.len() == 2 {
                triggers.push(Trigger {
                    units: here.iter().map(|u| u.id.clone()).collect(),
                    sectors: BTreeSet::from([sector.to_string()]),
                    close: true,
                    why: format!("opposing forces are both in {sector}"),
                });
            }
        }

        // 2. A unit setting off into a sector where its side knows of an enemy.
        for mover in &eligible {
            if mover.contact.is_some() {
                continue;
            }
            let Some(active) = &mover.order else { continue };
            if !active.is_moving() {
                continue;
            }
            let Some(to) = active.next_sector() else {
                continue;
            };
            let enemies: Vec<&Unit> = eligible
                .iter()
                .filter(|u| u.side != mover.side && u.sector == *to)
                .copied()
                .collect();
            if !enemies.is_empty() && self.side_knows_enemy_in(mover.side, to, Sight::Reported) {
                let mut units: BTreeSet<UnitId> = enemies.iter().map(|u| u.id.clone()).collect();
                units.insert(mover.id.clone());
                triggers.push(Trigger {
                    units,
                    sectors: BTreeSet::from([mover.sector.clone(), to.clone()]),
                    close: false,
                    why: format!(
                        "{} is moving into {to}, where its side has a report of the enemy",
                        mover.id
                    ),
                });
            }
        }

        // 3. A contested control pair.
        for pair in &self.map.control_pairs {
            let inside: Vec<&Unit> = eligible
                .iter()
                .filter(|u| pair.sectors.contains(&u.sector))
                .copied()
                .collect();
            let sides: BTreeSet<Side> = inside.iter().map(|u| u.side).collect();
            if sides.len() == 2 {
                triggers.push(Trigger {
                    units: inside.iter().map(|u| u.id.clone()).collect(),
                    sectors: pair.sectors.iter().cloned().collect(),
                    close: false,
                    why: format!("{} is contested", pair.name),
                });
            }
        }

        // Each side gets one report per contact for everything this pass
        // brought in, even when a contact opened and grew at once.
        let mut newcomers = Vec::new();
        for trigger in triggers {
            newcomers.extend(self.trigger(trigger));
        }
        let mut by_contact: BTreeMap<ContactId, Vec<UnitId>> = BTreeMap::new();
        for u in newcomers {
            if let Some(id) = self.units[&u].contact {
                by_contact.entry(id).or_default().push(u);
            }
        }
        for (id, units) in by_contact {
            self.send_contact_reports(id, &units);
        }
    }

    /// Opens, joins or merges contacts for one trigger. Returns the units
    /// newly brought into contact, who need a contact report.
    fn trigger(&mut self, t: Trigger) -> Vec<UnitId> {
        let existing: BTreeSet<ContactId> = t
            .units
            .iter()
            .filter_map(|u| self.units[u].contact)
            .collect();
        let fresh: Vec<UnitId> = t
            .units
            .iter()
            .filter(|u| self.units[*u].contact.is_none())
            .cloned()
            .collect();
        let close_window = self.timing.contact.close_contact_window;
        if fresh.is_empty() && existing.len() <= 1 {
            // Already covered by one contact.
            if let Some(id) = existing.first()
                && let Some(c) = self.contacts.get_mut(id)
            {
                c.sectors.extend(t.sectors);
                if t.close {
                    c.window = c.window.min(close_window);
                }
            }
            return Vec::new();
        }
        let id = match existing.first() {
            None => {
                self.open_contact(&t);
                return fresh;
            }
            Some(&keep) => {
                for &other in existing.iter().skip(1) {
                    self.merge_contacts(keep, other);
                }
                keep
            }
        };
        if !fresh.is_empty() {
            self.join_contact(id, &fresh, &t);
        }
        fresh
    }

    fn open_contact(&mut self, t: &Trigger) {
        let now = self.now;
        let id = self.next_contact;
        self.next_contact += 1;
        self.stats.contacts += 1;
        let window = if t.close {
            self.timing.contact.close_contact_window
        } else {
            self.timing.contact.routine_window
        };

        // Surprise comes only from meeting in one sector, and is judged
        // from each side's picture before this moment.
        let mut surprised = BTreeSet::new();
        for side in Side::BOTH.into_iter().filter(|_| t.close) {
            let enemies: Vec<&UnitId> = t
                .units
                .iter()
                .filter(|u| self.units[*u].side != side)
                .collect();
            if !enemies.iter().any(|e| self.side_knows_unit(side, e)) {
                surprised.insert(side);
            }
        }

        let all_planned = t.units.iter().all(|u| self.plan_for(u).is_some());
        let first = if all_planned {
            now
        } else {
            now.plus_minutes(window)
        };
        self.contacts.insert(
            id,
            Contact {
                id,
                units: t.units.clone(),
                sectors: t.sectors.clone(),
                opened_at: now,
                window,
                exchanges: 0,
                next_exchange: first,
                surprised: surprised.clone(),
            },
        );
        for u in &t.units {
            self.units.get_mut(u).expect("unit").contact = Some(id);
            self.pause_order(u);
        }
        self.log(
            Visibility::Master,
            Event::ContactOpened {
                contact: id,
                units: t.units.iter().cloned().collect(),
                sectors: sector_list(&t.sectors),
                trigger: t.why.clone(),
                window,
                first_exchange: clock::format(first),
                surprised: surprised.into_iter().collect(),
            },
        );
        self.schedule(
            first,
            Wake::Exchange {
                contact: id,
                number: 1,
            },
        );
    }

    fn join_contact(&mut self, id: ContactId, fresh: &[UnitId], t: &Trigger) {
        let close_window = self.timing.contact.close_contact_window;
        if let Some(c) = self.contacts.get_mut(&id) {
            c.units.extend(fresh.iter().cloned());
            c.sectors.extend(t.sectors.iter().cloned());
            if t.close {
                c.window = c.window.min(close_window);
            }
        }
        for u in fresh {
            self.units.get_mut(u).expect("unit").contact = Some(id);
            self.pause_order(u);
        }
        self.log(
            Visibility::Master,
            Event::ContactJoined {
                contact: id,
                units: fresh.to_vec(),
                trigger: t.why.clone(),
            },
        );
    }

    fn merge_contacts(&mut self, keep: ContactId, other: ContactId) {
        let Some(o) = self.contacts.remove(&other) else {
            return;
        };
        for u in &o.units {
            self.units.get_mut(u).expect("unit").contact = Some(keep);
        }
        let mut reschedule = None;
        if let Some(k) = self.contacts.get_mut(&keep) {
            k.units.extend(o.units.iter().cloned());
            k.sectors.extend(o.sectors.iter().cloned());
            k.window = k.window.min(o.window);
            if o.next_exchange < k.next_exchange {
                k.next_exchange = o.next_exchange;
                reschedule = Some((k.next_exchange, k.exchanges + 1));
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
                units: o.units.into_iter().collect(),
                trigger: format!("contact {other} merged into it"),
            },
        );
    }

    /// Sends a contact report to each side with a unit among `newcomers`.
    /// The report lists what the side can see of the enemy's involved
    /// units: at least "suspected", since the side knows something is
    /// there.
    fn send_contact_reports(&mut self, id: ContactId, newcomers: &[UnitId]) {
        let Some(c) = self.contacts.get(&id) else {
            return;
        };
        let members: Vec<UnitId> = c.units.iter().cloned().collect();
        let sectors = sector_list(&c.sectors);
        let next_exchange = clock::format(c.next_exchange);
        let immediate = c.next_exchange == self.now;
        for side in Side::BOTH {
            if !newcomers.iter().any(|u| self.units[u].side == side) {
                continue;
            }
            let mut observed = Vec::new();
            let enemies: Vec<UnitId> = members
                .iter()
                .filter(|u| self.units[*u].side != side)
                .cloned()
                .collect();
            for enemy in &enemies {
                let (sight, _) = self.best_sight(side, enemy);
                let sight = sight.max(Sight::Suspected);
                self.note_sighting(side, enemy, sight, &format!("contact {id}"), false);
                let entry = self.sides[&side]
                    .picture
                    .entry(enemy)
                    .cloned()
                    .expect("just noted");
                observed.push(format!(
                    "{} in {} ({})",
                    entry.label,
                    entry.sector,
                    entry.sight.label()
                ));
            }
            let own_units: Vec<UnitId> = members
                .iter()
                .filter(|u| self.units[*u].side == side)
                .cloned()
                .collect();
            let awaiting = own_units
                .iter()
                .filter(|u| self.plan_for(u).is_none())
                .cloned()
                .collect();
            self.log(
                Visibility::Side(side),
                Event::ContactReport {
                    contact: id,
                    own_units,
                    sectors: sectors.clone(),
                    observed,
                    next_exchange: next_exchange.clone(),
                    immediate,
                    awaiting,
                },
            );
        }
    }

    /// The unit's standing contact instruction, from its current order.
    pub(crate) fn plan_for(&self, unit: &str) -> Option<ContactPlan> {
        self.units[unit]
            .order
            .as_ref()
            .and_then(|a| a.order.on_contact.clone())
    }

    /// Why the contact continues, or `None` once the forces no longer share
    /// or contest a position and no attack is still being pressed.
    pub(crate) fn contact_holds(&self, id: ContactId) -> Option<String> {
        let c = self.contacts.get(&id)?;
        let units: Vec<&Unit> = c
            .units
            .iter()
            .map(|u| &self.units[u])
            .filter(|u| u.is_eligible())
            .collect();
        for a in &units {
            for b in units.iter().filter(|b| b.side != a.side) {
                if a.sector == b.sector {
                    return Some(format!("{} and {} are both in {}", a.id, b.id, a.sector));
                }
            }
        }
        for a in &units {
            let pressing = a
                .last_response
                .is_none_or(|r| matches!(r, Response::Attack | Response::Commit));
            if !pressing {
                continue;
            }
            if let Some(to) = a.order.as_ref().and_then(|o| o.next_sector())
                && units.iter().any(|b| b.side != a.side && b.sector == *to)
            {
                return Some(format!("{} is still pressing into {to}", a.id));
            }
        }
        for pair in &self.map.control_pairs {
            let sides: BTreeSet<Side> = units
                .iter()
                .filter(|u| pair.sectors.contains(&u.sector))
                .map(|u| u.side)
                .collect();
            if sides.len() == 2 {
                return Some(format!("{} is still contested", pair.name));
            }
        }
        None
    }

    /// A scheduled exchange is due.
    pub(crate) fn run_exchange(&mut self, id: ContactId, number: u32) {
        let Some(c) = self.contacts.get(&id) else {
            return;
        };
        if c.exchanges + 1 != number || c.next_exchange != self.now {
            return; // A stale wake-up: the contact was merged or rescheduled.
        }
        if self.contact_holds(id).is_none() {
            self.disengage(id, "the forces no longer share or contest a position");
            return;
        }
        self.resolve_exchange(id);
    }

    fn side_points(&self, members: &[UnitId], side: Side) -> u32 {
        members
            .iter()
            .map(|u| &self.units[u])
            .filter(|u| u.side == side)
            .map(|u| self.judgment.strength_points(u.strength))
            .sum()
    }

    /// One exchange of the transparent resolution sequence.
    fn resolve_exchange(&mut self, id: ContactId) {
        let now = self.now;
        let (number, surprised) = {
            let c = self.contacts.get_mut(&id).expect("open contact");
            c.exchanges += 1;
            (c.exchanges, c.surprised.clone())
        };
        self.stats.exchanges += 1;
        let members: Vec<UnitId> = self.contacts[&id].units.iter().cloned().collect();

        // 1-2. Freeze the snapshot and confirm each unit's response.
        let mut responses: BTreeMap<UnitId, Response> = BTreeMap::new();
        for u in &members {
            let unit = &self.units[u];
            let plan = self.plan_for(u);
            let (mut response, mut source) = match &plan {
                Some(p) => (p.response, "standing instruction".to_string()),
                None => {
                    let own = self.side_points(&members, unit.side);
                    let enemy = self.side_points(&members, unit.side.other());
                    let (r, why) =
                        self.judgment
                            .default_response(unit.strength, unit.readiness, own, enemy);
                    (
                        r,
                        format!("no instruction by the deadline; default for a {why} (J5)"),
                    )
                }
            };
            if let Some((forced, why)) = forced_response(plan.as_ref(), response, unit.strength) {
                response = forced;
                source = why;
            }
            responses.insert(u.clone(), response);
            let side = unit.side;
            self.log(
                Visibility::Side(side),
                Event::ResponseChosen {
                    contact: id,
                    unit: u.clone(),
                    response,
                    source,
                },
            );
        }

        // A Reserve unit stays out while others of its side are committed.
        let held: BTreeSet<UnitId> = members
            .iter()
            .filter(|u| {
                let side = self.units[*u].side;
                responses[*u] == Response::Reserve
                    && members.iter().any(|m| {
                        self.units[m].side == side
                            && !matches!(responses[m], Response::Reserve | Response::Withdraw)
                    })
            })
            .cloned()
            .collect();
        let counted = |u: &UnitId| !held.contains(u) && responses[u] != Response::Withdraw;

        // 3-4. Set the comparison and choose the band (J3).
        let band_side = |side: Side| -> BandSide {
            let own: Vec<&UnitId> = members
                .iter()
                .filter(|u| self.units[*u].side == side && counted(u))
                .collect();
            let enemy_crossing = members.iter().any(|u| {
                let e = &self.units[u];
                e.side != side
                    && counted(u)
                    && Class::of(responses[u]).presses()
                    && matches!(
                        e.order.as_ref().and_then(|o| o.steps.front()),
                        Some(Step::Leg { crossing: true, .. })
                    )
            });
            BandSide {
                points: own
                    .iter()
                    .map(|u| self.judgment.strength_points(self.units[*u].strength))
                    .sum(),
                presses: own.iter().any(|u| Class::of(responses[*u]).presses()),
                preparation: own
                    .iter()
                    .map(|u| self.units[*u].preparation)
                    .max()
                    .unwrap_or(Preparation::Unprepared),
                in_cover: own.iter().any(|u| {
                    matches!(
                        self.map.terrain(&self.units[*u].sector),
                        Terrain::Built | Terrain::Woods
                    )
                }),
                behind_crossing: enemy_crossing,
                surprised: number == 1 && surprised.contains(&side),
                shaken: own
                    .iter()
                    .any(|u| self.units[*u].readiness == Readiness::Shaken),
            }
        };
        let call = self
            .judgment
            .band(&band_side(Side::Nato), &band_side(Side::Russia));

        // 5. Roll one die per side; read it through the band.
        let nato_roll = self.dice.d6(id, number, Side::Nato);
        let russia_roll = self.dice.d6(id, number, Side::Russia);
        let nato =
            Category::from_roll(nato_roll, &self.timing.dice).shifted(call.band_for(Side::Nato));
        let russia = Category::from_roll(russia_roll, &self.timing.dice)
            .shifted(call.band_for(Side::Russia));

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

        // 7. Apply graduated consequences (J4), unit by unit in id order.
        let strongest = |side: Side| -> Option<Class> {
            members
                .iter()
                .filter(|u| self.units[*u].side == side && !held.contains(*u))
                .map(|u| Class::of(responses[u]))
                .max()
        };
        let mut plans = Vec::new();
        for u in &members {
            let unit = &self.units[u];
            let side = unit.side;
            let case = ConsequenceCase {
                response: responses[u],
                held_in_reserve: held.contains(u),
                outcome: relationship.for_side(side),
                enemy: strongest(side.other()),
                same_sector: members.iter().any(|m| {
                    let e = &self.units[m];
                    e.side != side && e.is_eligible() && e.sector == unit.sector
                }),
            };
            plans.push((u.clone(), self.judgment.consequences(&case)));
        }
        for (u, effects) in plans {
            for effect in effects {
                self.apply_effect(id, &u, effect, &members);
            }
        }

        // 8. Update postures, and close the order of a unit that probed.
        for u in &members {
            if self.units[u].contact != Some(id) {
                continue; // It gave ground or withdrew.
            }
            let response = responses[u];
            let unit = self.units.get_mut(u).expect("unit");
            unit.last_response = Some(response);
            unit.posture = match response {
                Response::Attack | Response::Commit => Posture::Attacking,
                Response::Probe => Posture::Probing,
                Response::Withdraw => Posture::Withdrawing,
                Response::Hold | Response::Prepare | Response::Reserve => Posture::Holding,
            };
            if response == Response::Probe
                && unit.order.as_ref().is_some_and(|o| !o.steps.is_empty())
            {
                self.close_order(u, "the probe took the place of its move");
            }
        }

        // 9. Set the next window, or disengage.
        match self.contact_holds(id) {
            Some(_) => {
                let c = self.contacts.get_mut(&id).expect("open contact");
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
            None => self.disengage(id, "the forces no longer share or contest a position"),
        }
    }

    /// Applies one consequence and logs it for the unit's side. A move it
    /// causes is logged after the consequence. `members` is the contact's
    /// units at the snapshot, so a unit learns about an enemy that has just
    /// fallen back.
    fn apply_effect(&mut self, id: ContactId, u: &str, effect: Effect, members: &[UnitId]) {
        let side = self.units[u].side;
        let time_cost = self.judgment.consequences.time_cost_minutes;
        let mut note = effect.label();
        match effect {
            Effect::StrengthDown | Effect::WithdrawFails => {
                let unit = self.units.get_mut(u).expect("unit");
                unit.strength = unit.strength.weaker();
                note += &format!(": now {}", unit.strength.label());
            }
            Effect::ReadinessDown => note = self.lose_readiness(u, time_cost),
            Effect::TimeCost(minutes) => {
                if !self.delay(u, minutes) {
                    note += " (no order in progress to delay)";
                }
            }
            Effect::PreparationUp => {
                let unit = self.units.get_mut(u).expect("unit");
                unit.preparation = unit.preparation.improved();
                note += &format!(": now {}", unit.preparation.label());
            }
            Effect::GiveGround | Effect::Withdraw | Effect::PressuredWithdraw => {
                let withdrawal = effect != Effect::GiveGround;
                let preferred = if withdrawal {
                    self.plan_for(u).and_then(|p| p.withdraw_to)
                } else {
                    None
                };
                match self.fall_back_target(id, u, preferred) {
                    Some((to, minutes)) => {
                        self.consequence(id, u, format!("{note} to {to}"));
                        self.fall_back(u, &to, minutes, withdrawal);
                        if effect == Effect::PressuredWithdraw {
                            let pressure = self.timing.contact.pressured_withdrawal;
                            let readiness = self.lose_readiness(u, pressure);
                            self.consequence(id, u, readiness);
                        }
                        return;
                    }
                    None if withdrawal => {
                        note = "finds no safe sector to withdraw to and stays engaged".into()
                    }
                    None => {
                        let unit = self.units.get_mut(u).expect("unit");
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
                self.close_order(u, "its attack was beaten off");
                return;
            }
            Effect::Reveal => {
                let enemies: Vec<UnitId> = members
                    .iter()
                    .filter(|e| self.units[*e].side != side)
                    .cloned()
                    .collect();
                self.reveal(side, &enemies, &format!("contact {id}"));
            }
        }
        self.consequence(id, u, note);
    }

    fn consequence(&mut self, id: ContactId, u: &str, effect: String) {
        let side = self.units[u].side;
        self.log(
            Visibility::Side(side),
            Event::Consequence {
                contact: id,
                unit: u.to_string(),
                effect,
            },
        );
    }

    /// Steady (or recovering) to shaken. A unit already shaken pays a time
    /// cost instead. Returns the consequence in words.
    fn lose_readiness(&mut self, u: &str, minutes: u32) -> String {
        let unit = self.units.get_mut(u).expect("unit");
        if unit.readiness == Readiness::Shaken {
            if self.delay(u, minutes) {
                format!("is already shaken and loses {minutes} minutes instead")
            } else {
                "is already shaken; with no order running, it loses no time".to_string()
            }
        } else {
            unit.readiness = Readiness::Shaken;
            "loses readiness: now shaken".to_string()
        }
    }

    /// Where a unit falling back out of a contact goes, and how long the
    /// move takes: `preferred`, the sector named in its instruction, if it
    /// is next door and not known to hold the enemy; otherwise the safest
    /// sector (J6). `None` if there is nowhere safe.
    fn fall_back_target(
        &self,
        id: ContactId,
        u: &str,
        preferred: Option<SectorId>,
    ) -> Option<(SectorId, u32)> {
        let side = self.units[u].side;
        let from = &self.units[u].sector;
        let mut avoid: BTreeSet<SectorId> = self
            .contacts
            .get(&id)
            .map(|c| c.sectors.clone())
            .unwrap_or_default();
        avoid.extend(
            self.sides[&side]
                .picture
                .entries()
                .filter(|(_, s)| {
                    self.judgment.aged(s.sight, self.now.minutes_since(s.at)) >= Sight::Suspected
                })
                .map(|(_, s)| s.sector.clone()),
        );
        let safe_preferred = preferred.filter(|p| {
            self.map.link(from, p).is_some() && !self.side_knows_enemy_in(side, p, Sight::Suspected)
        });
        let to = safe_preferred.or_else(|| {
            judgment::safest_sector(
                &self.map,
                &self.timing.movement,
                from,
                &avoid,
                &self.sides[&side].zone,
            )
        })?;
        let (minutes, _) = movement::leg_minutes(&self.map, &self.timing.movement, from, &to)?;
        Some((to, minutes))
    }

    /// Moves a unit out of its contact into a neighboring sector, now: the
    /// rules allow no halfway positions. The time the move takes follows as
    /// a busy step.
    fn fall_back(&mut self, u: &str, to: &str, minutes: u32, withdrawal: bool) {
        let side = self.units[u].side;
        self.leave_contact(u);
        let previous = self.plan_for(u);
        let unit = self.units.get_mut(u).expect("unit");
        unit.sector = to.to_string();
        unit.preparation = Preparation::Unprepared;
        let name = self
            .map
            .sector(to)
            .map(|s| s.name.clone())
            .unwrap_or_default();
        self.log(
            Visibility::Side(side),
            Event::Entered {
                unit: u.to_string(),
                sector: to.to_string(),
                sector_name: name,
            },
        );

        // A withdrawing unit keeps withdrawing if contacted again. A unit
        // that gave ground keeps its instruction, but no longer attacks.
        let plan = if withdrawal {
            Some(ContactPlan {
                response: Response::Withdraw,
                withdraw_at: None,
                withdraw_to: None,
            })
        } else {
            previous.map(|p| ContactPlan {
                response: if p.response.presses() {
                    Response::Hold
                } else {
                    p.response
                },
                ..p
            })
        };
        let (kind, task, why) = if withdrawal {
            (
                "withdraw",
                format!("withdraws to {to}"),
                "withdrawing".to_string(),
            )
        } else {
            (
                "fall-back",
                format!("falls back to {to}"),
                "falling back".to_string(),
            )
        };
        self.engine_order(
            u,
            kind,
            VecDeque::from([Step::Busy { minutes, why }]),
            withdrawal,
            task,
            plan,
        );
    }

    /// Takes a unit out of its contact.
    fn leave_contact(&mut self, u: &str) {
        let unit = self.units.get_mut(u).expect("unit");
        if let Some(id) = unit.contact.take()
            && let Some(c) = self.contacts.get_mut(&id)
        {
            c.units.remove(u);
        }
        unit.last_response = None;
    }

    /// Ends a contact: each paused order resumes, unless its route leads
    /// into a known enemy position and the unit was not attacking, in which
    /// case it closes and the unit holds.
    pub(crate) fn disengage(&mut self, id: ContactId, reason: &str) {
        let Some(c) = self.contacts.remove(&id) else {
            return;
        };
        self.log(
            Visibility::Public,
            Event::Disengaged {
                contact: id,
                reason: reason.to_string(),
            },
        );
        for u in &c.units {
            let (side, last, paused, next) = {
                let unit = self.units.get_mut(u).expect("unit");
                unit.contact = None;
                let last = unit.last_response.take();
                let paused = unit
                    .order
                    .as_ref()
                    .is_some_and(|o| matches!(o.timer, Timer::Paused { .. }));
                let next = unit.order.as_ref().and_then(|o| o.next_sector().cloned());
                (unit.side, last, paused, next)
            };
            if !paused {
                self.units.get_mut(u).expect("unit").posture = Posture::Holding;
                continue;
            }
            let attacking = matches!(last, Some(Response::Attack | Response::Commit));
            match next {
                Some(to) if !attacking && self.side_knows_enemy_in(side, &to, Sight::Reported) => {
                    self.close_order(
                        u,
                        &format!("its route leads into {to}, where the enemy was reported"),
                    );
                }
                _ => self.resume_order(u),
            }
        }
    }
}
