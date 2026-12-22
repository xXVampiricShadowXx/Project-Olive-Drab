// SPDX-License-Identifier: AGPL-3.0-or-later
//! A bot that plays a seat through a [`Client`], for the tests and for
//! trying a world out. It knows only what its seat is told, as any
//! client does.
//!
//! It plays simply. Russia's bot sends each idle unit to the nearest
//! objective Russia does not hold, to attack what it meets there. NATO's
//! sends each idle unit to the nearest objective, to hold it and watch.
//! Both answer each contact report that waits on one of their units, and
//! leave a unit be for a while after each order. Russia's bot has its
//! moves go on after a contact, and NATO's leaves that to the engine.
//! Every purpose a bot writes names its side, such as `Russian bot: take
//! ...`, so that a test can look for it where it must never be. To put the
//! server's previews to the test, a bot asks for one of each move it makes,
//! and only counts the answers.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use olive_drab_sim::field::scenario::{ActionKind, AfterContact, OnContactText, OrderText};
use olive_drab_sim::orders::Response;
use olive_drab_sim::units::{Side, Strength};

use crate::client::{Client, Seated};
use crate::protocol::{LogEntry, Site, Status, ToClient, Unit, View};
use crate::{Error, Result};

/// How long the bot leaves a unit be after an order, in world seconds.
const REST_S: u32 = 20 * 60;
/// How long it leaves a unit be after an order was refused.
const REFUSED_REST_S: u32 = 60 * 60;
/// How near an objective a unit must stand to be on it, in metres.
const ON_IT_M: f64 = 60.0;

/// What a bot did and saw.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tally {
    pub messages: u64,
    pub orders: u64,
    pub taken: u64,
    pub refused: u64,
    pub log_entries: u64,
    /// Log entries whose number did not follow the one before.
    pub gaps: u64,
    pub contact_reports: u64,
    /// Previews asked for, and those that came or were refused.
    pub asked: u64,
    pub previews: u64,
    pub no_preview: u64,
}

/// A bot in a seat.
pub struct Bot {
    side: Side,
    /// The units the seat commands; empty for all of its side's.
    units: Vec<String>,
    objectives: Vec<Site>,
    /// What the server takes beyond what the protocol began with.
    takes: Vec<String>,
    view: View,
    last_seq: u64,
    /// The world time until which each unit is left be.
    rest: BTreeMap<String, u32>,
    /// Orders sent and not answered yet, by reference: the unit.
    pending: BTreeMap<u64, String>,
    /// Units a contact report waits on.
    to_answer: BTreeSet<String>,
    next_ref: u64,
    pub tally: Tally,
    /// The last reason an order was refused.
    pub last_refusal: Option<String>,
    /// The world's result, once the log has given it.
    pub result: Option<String>,
}

impl Bot {
    /// A bot for a seat just taken.
    pub fn new(seated: &Seated) -> Bot {
        let mut bot = Bot {
            side: seated.seat.side,
            units: seated.seat.units.clone(),
            objectives: seated.snapshot.objectives.clone(),
            takes: seated.takes.clone(),
            view: seated.snapshot.view.clone(),
            last_seq: 0,
            rest: BTreeMap::new(),
            pending: BTreeMap::new(),
            to_answer: BTreeSet::new(),
            next_ref: 1,
            tally: Tally::default(),
            last_refusal: None,
            result: None,
        };
        for entry in &seated.snapshot.log {
            bot.read(entry);
        }
        bot
    }

    /// Whether the world has ended.
    pub fn ended(&self) -> bool {
        self.view.clock.ended
    }

    /// What the bot's side knows now.
    pub fn view(&self) -> &View {
        &self.view
    }

    /// How many of its orders have had no answer yet. A bot stops reading
    /// once the world ends, so the answers to orders it gave just before
    /// never reach it.
    pub fn unanswered(&self) -> usize {
        self.pending.len()
    }

    /// Whether the server takes something newer than the protocol's first
    /// version ([`crate::protocol::TAKES`]).
    pub fn may(&self, what: &str) -> bool {
        self.takes.iter().any(|t| t == what)
    }

    fn mine(&self, unit: &str) -> bool {
        self.units.is_empty() || self.units.iter().any(|u| u == unit)
    }

    /// Takes in a message from the server.
    pub fn take(&mut self, message: &ToClient) {
        self.tally.messages += 1;
        match message {
            ToClient::Update(update) => {
                self.view.apply(update);
                for entry in &update.log {
                    self.read(entry);
                }
            }
            ToClient::Snapshot(snapshot) => {
                self.view = snapshot.view.clone();
                self.objectives = snapshot.objectives.clone();
            }
            ToClient::OrderTaken { reference, .. } => {
                self.pending.remove(reference);
                self.tally.taken += 1;
            }
            ToClient::OrderRefused { reference, reason } => {
                if let Some(unit) = self.pending.remove(reference) {
                    self.rest.insert(unit, self.view.clock.now + REFUSED_REST_S);
                }
                self.tally.refused += 1;
                self.last_refusal = Some(reason.clone());
            }
            ToClient::Preview { .. } => self.tally.previews += 1,
            ToClient::PreviewRefused { .. } => self.tally.no_preview += 1,
            _ => {}
        }
    }

    /// Takes in a log entry: a contact report waiting on its units needs
    /// an answer.
    fn read(&mut self, entry: &LogEntry) {
        self.tally.log_entries += 1;
        if entry.seq != self.last_seq + 1 {
            self.tally.gaps += 1;
        }
        self.last_seq = entry.seq;
        if entry.text.starts_with("Result: ") {
            self.result = Some(entry.text.clone());
        }
        if entry.event["type"] == "contact_report" {
            self.tally.contact_reports += 1;
            if let Some(awaiting) = entry.event["awaiting"].as_array() {
                for unit in awaiting.iter().filter_map(|u| u.as_str()) {
                    if self.mine(unit) {
                        self.to_answer.insert(unit.to_string());
                    }
                }
            }
        }
    }

    /// The orders to give now, each with its reference.
    pub fn decide(&mut self) -> Vec<(u64, OrderText)> {
        if self.ended() {
            return Vec::new();
        }
        let now = self.view.clock.now;
        let busy: BTreeSet<String> = self.pending.values().cloned().collect();
        let mut orders = Vec::new();
        for unit in std::mem::take(&mut self.to_answer) {
            if busy.contains(&unit) {
                continue;
            }
            // The unit goes on with what it does, once out of the contact.
            let action = if self.may("instruct") {
                ActionKind::Instruct
            } else {
                ActionKind::Hold
            };
            let mut order = OrderText::new(&unit, action);
            order.on_contact = Some(self.instruction());
            order.purpose = format!("{}: stand and fight", self.name());
            if action == ActionKind::Instruct {
                order.after_contact = self.after_contact();
            }
            self.rest.insert(unit.clone(), now + REST_S);
            orders.push(order);
        }
        let idle: Vec<Unit> = self
            .view
            .units
            .iter()
            .filter(|u| {
                self.mine(&u.id)
                    && u.status == Status::OnMap
                    && u.route.is_none()
                    && u.contact.is_none()
                    && !busy.contains(&u.id)
                    && self.rest.get(&u.id).is_none_or(|t| *t <= now)
            })
            .cloned()
            .collect();
        for unit in idle {
            let order = self.next_order(&unit);
            self.rest.insert(unit.id.clone(), now + REST_S);
            orders.push(order);
        }
        orders
            .into_iter()
            .map(|order| {
                let reference = self.next_ref;
                self.next_ref += 1;
                self.pending.insert(reference, order.unit.clone());
                self.tally.orders += 1;
                (reference, order)
            })
            .collect()
    }

    fn name(&self) -> &'static str {
        match self.side {
            Side::Nato => "NATO bot",
            Side::Russia => "Russian bot",
        }
    }

    /// The bot's instruction for contact.
    fn instruction(&self) -> OnContactText {
        OnContactText {
            response: match self.side {
                Side::Nato => Response::Hold,
                Side::Russia => Response::Attack,
            },
            withdraw_at: Some(Strength::Depleted),
            withdraw_to: None,
        }
    }

    /// What becomes of the bot's moves after a contact.
    fn after_contact(&self) -> Option<AfterContact> {
        (self.side == Side::Russia && self.may("after_contact")).then_some(AfterContact::GoOn)
    }

    /// What an idle unit does next.
    fn next_order(&self, unit: &Unit) -> OrderText {
        let distance = |site: &Site| (site.at.x - unit.at.x).hypot(site.at.y - unit.at.y);
        let targets = self
            .objectives
            .iter()
            .enumerate()
            .filter(|(i, _)| match self.side {
                Side::Nato => true,
                Side::Russia => self
                    .view
                    .holds
                    .get(*i)
                    .is_none_or(|h| h.holder != Side::Russia || h.contested),
            })
            .map(|(_, site)| site);
        let target = targets.min_by(|a, b| distance(a).total_cmp(&distance(b)));
        let mut order = match target {
            Some(site) if distance(site) > ON_IT_M => {
                let mut order = OrderText::new(&unit.id, ActionKind::Move);
                order.to = Some(site.at.grid.clone());
                order.after_contact = self.after_contact();
                order.purpose = match self.side {
                    Side::Nato => format!("{}: hold {}", self.name(), site.name),
                    Side::Russia => format!("{}: take {}", self.name(), site.name),
                };
                order
            }
            _ => {
                let mut order = OrderText::new(&unit.id, ActionKind::Observe);
                order.purpose = format!("{}: watch from here", self.name());
                order
            }
        };
        order.on_contact = Some(self.instruction());
        order
    }
}

/// Plays a seat until the world ends, with `record` taking the text of
/// every message the server sends.
pub fn play(client: &mut Client, bot: &mut Bot, record: &mut dyn FnMut(&str)) -> Result<()> {
    while !bot.ended() {
        if let Some((message, text)) = client.next(Duration::from_millis(50))? {
            record(&text);
            if let ToClient::Refused { reason } = &message {
                return Err(Error::new(format!("refused: {reason}")));
            }
            bot.take(&message);
        }
        for (reference, order) in bot.decide() {
            if order.action == ActionKind::Move && bot.may("preview") {
                bot.tally.asked += 1;
                client.preview(reference, order.clone())?;
            }
            client.order(reference, order)?;
        }
    }
    Ok(())
}
