// SPDX-License-Identifier: AGPL-3.0-or-later
//! The event log on a terrain map: everything that happens, in order, and
//! who may see it, as in the sector engine's log ([`crate::events`]).
//!
//! Each entry is public, for one side, or for the master record only.
//! Reports never name enemy units: each side gives the enemy units it has
//! seen its own labels, such as "enemy 1". Only the master record says
//! which unit saw which, and why.

use serde::Serialize;

use crate::clock::Time;
use crate::dice::{Category, Relationship};
use crate::events::{Visibility, capitalized, list};
use crate::judgment::{BandCall, Sight};
use crate::orders::Response;
use crate::rules::ConditionKind;
use crate::units::{Side, UnitId};

/// A contact's number, from 1.
pub type ContactId = u32;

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
        /// The dice's seed, when units see and fight each other.
        seed: Option<u64>,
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
    /// An order for a unit in contact: it starts when the contact ends,
    /// and its instruction for contact applies now.
    OrderWaits {
        order: String,
        unit: UnitId,
        /// What it will do, such as `moves to FE 5374 9773` or `holds`.
        task: String,
        /// The order gives an instruction for contact.
        instruction: bool,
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
    /// Master record only: which unit saw which enemy, and why, each time
    /// a side gets a report from a sighting.
    Seen {
        watcher: UnitId,
        target: UnitId,
        /// The watcher's side's label for the target, such as `enemy 1`.
        label: String,
        at: String,
        sight: Sight,
        why: String,
    },
    /// A side's report of an enemy unit. The place is given to 10 m when
    /// confirmed, to 100 m when reported and to 1 km when suspected.
    Report {
        label: String,
        at: String,
        confidence: Sight,
        moving: bool,
        /// Who saw it and how, such as `N1, 640 m to the south-east`.
        source: String,
        stale_after: String,
    },
    /// None of the side's units sees an enemy unit any more.
    OutOfView {
        label: String,
        last_at: String,
        last_seen: String,
    },
    ContactOpened {
        contact: ContactId,
        units: Vec<UnitId>,
        /// The middle of the units in it.
        around: String,
        trigger: String,
        window: u32,
        first_exchange: String,
        surprised: Vec<Side>,
    },
    ContactJoined {
        contact: ContactId,
        units: Vec<UnitId>,
        trigger: String,
    },
    /// A unit no longer engaged with any enemy unit in its contact leaves
    /// it, while the contact goes on.
    ContactLeft {
        contact: ContactId,
        unit: UnitId,
    },
    ContactReport {
        contact: ContactId,
        /// Each of the side's units in it and where it stands.
        own_units: Vec<String>,
        /// What the side knows of the enemy's units in it.
        observed: Vec<String>,
        /// When the next exchange resolves: the response deadline.
        next_exchange: String,
        /// The next exchange resolves at once.
        immediate: bool,
        /// Own units with no standing instruction yet. Each needs one by
        /// the deadline, or it gets the default response (J5).
        awaiting: Vec<UnitId>,
    },
    ResponseChosen {
        contact: ContactId,
        unit: UnitId,
        response: Response,
        source: String,
    },
    ExchangeJudged {
        contact: ContactId,
        number: u32,
        band: BandCall,
        nato: Category,
        russia: Category,
        relationship: Relationship,
    },
    ExchangeRolled {
        contact: ContactId,
        number: u32,
        nato_roll: u8,
        russia_roll: u8,
        relationship: Relationship,
    },
    Consequence {
        contact: ContactId,
        unit: UnitId,
        effect: String,
    },
    /// A unit gives ground or withdraws out of a contact (J6).
    FallingBack {
        order: String,
        unit: UnitId,
        withdrawal: bool,
        to: String,
        distance_m: u32,
        takes: String,
        arrives: String,
        why: String,
        /// The move it was making, which this replaces.
        replaces: Option<String>,
    },
    OrderResumed {
        order: String,
        unit: UnitId,
        to: String,
        distance_m: u32,
        takes: String,
        arrives: String,
    },
    OrderClosed {
        order: String,
        unit: UnitId,
        reason: String,
    },
    Disengaged {
        contact: ContactId,
        reason: String,
    },
    ScenarioEnded {
        /// Units still moving.
        moving: Vec<UnitId>,
        /// Contacts still open: their last state stands.
        unresolved: Vec<ContactId>,
    },
}

impl Event {
    /// The unit the event is about, if it is about one of the units
    /// whose side sees it.
    pub fn unit(&self) -> Option<&str> {
        match self {
            Event::MoveOrdered { unit, .. }
            | Event::HoldOrdered { unit, .. }
            | Event::AlreadyThere { unit, .. }
            | Event::OrderWaits { unit, .. }
            | Event::OrderReturned { unit, .. }
            | Event::Crossed { unit, .. }
            | Event::Arrived { unit, .. }
            | Event::ResponseChosen { unit, .. }
            | Event::Consequence { unit, .. }
            | Event::FallingBack { unit, .. }
            | Event::ContactLeft { unit, .. }
            | Event::OrderResumed { unit, .. }
            | Event::OrderClosed { unit, .. } => Some(unit),
            Event::Seen { watcher, .. } => Some(watcher),
            _ => None,
        }
    }

    /// The event in words.
    pub fn describe(&self) -> String {
        match self {
            Event::ScenarioStarted {
                name,
                map,
                ends,
                seed,
            } => match seed {
                Some(seed) => format!(
                    "Scenario \"{name}\" starts on the {map} terrain map with seed {seed}. It ends at {ends}."
                ),
                None => format!(
                    "Scenario \"{name}\" starts on the {map} terrain map. It ends at {ends}."
                ),
            },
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
                    super::route::distance(f64::from(*distance_m))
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
            Event::OrderWaits {
                order,
                unit,
                task,
                instruction,
                replaces,
            } => {
                let now = if *instruction {
                    "its instruction for contact applies now"
                } else {
                    "until then it has no instruction for contact"
                };
                let mut text =
                    format!("Order {order} accepted: {unit} {task} once its contact ends; {now}.");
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
            Event::Seen {
                watcher,
                target,
                label,
                at,
                sight,
                why,
            } => format!(
                "{watcher} sees {target} ({label} to its side) at {at}, {}: {why}.",
                sight.label()
            ),
            Event::Report {
                label,
                at,
                confidence,
                moving,
                source,
                stale_after,
            } => {
                let moving = if *moving { ", moving" } else { "" };
                format!(
                    "Report: {label} at {at}{moving}. Confidence: {}. Source: {source}. May be stale after {stale_after}.",
                    confidence.label()
                )
            }
            Event::OutOfView {
                label,
                last_at,
                last_seen,
            } => format!("Out of view: {label}, last seen at {last_at} at {last_seen}."),
            Event::ContactOpened {
                contact,
                units,
                around,
                trigger,
                window,
                first_exchange,
                surprised,
            } => {
                let mut text = format!(
                    "Contact {contact} opened around {around}: {trigger}. Units: {}. Response window {window} min; first exchange at {first_exchange}.",
                    list(units)
                );
                if !surprised.is_empty() {
                    let who: Vec<String> = surprised.iter().map(|s| s.to_string()).collect();
                    text += &format!(" Caught by surprise: {}.", who.join(" and "));
                }
                text
            }
            Event::ContactJoined {
                contact,
                units,
                trigger,
            } => format!("Contact {contact}: {} joined ({trigger}).", list(units)),
            Event::ContactLeft { contact, unit } => format!(
                "Contact {contact}: {unit} is out of it, no longer within reach of an enemy unit in it."
            ),
            Event::ContactReport {
                contact,
                own_units,
                observed,
                next_exchange,
                immediate,
                awaiting,
            } => {
                let decision = match (awaiting.is_empty(), immediate) {
                    (true, true) => "Standing instructions answer it now.".to_string(),
                    (true, false) => format!("Standing instructions answer it at {next_exchange}."),
                    (false, _) => {
                        format!("Decision needed for {} by {next_exchange}.", list(awaiting))
                    }
                };
                format!(
                    "Contact {contact} report: our {} in contact. Observed: {}. {decision}",
                    list(own_units),
                    list(observed)
                )
            }
            Event::ResponseChosen {
                contact,
                unit,
                response,
                source,
            } => format!(
                "Contact {contact}: {unit} will {} ({source}).",
                response.label()
            ),
            Event::ExchangeJudged {
                contact,
                number,
                band,
                nato,
                russia,
                relationship,
            } => format!(
                "Contact {contact}, exchange {number}: {}. Results: NATO {}, Russia {}: {}.",
                band.explain(),
                nato.label(),
                russia.label(),
                relationship.label()
            ),
            Event::ExchangeRolled {
                contact,
                number,
                nato_roll,
                russia_roll,
                relationship,
            } => format!(
                "Contact {contact}, exchange {number}: NATO rolled {nato_roll}, Russia rolled {russia_roll}: {}.",
                relationship.label()
            ),
            Event::Consequence {
                contact,
                unit,
                effect,
            } => format!("Contact {contact}: {unit} {effect}."),
            Event::FallingBack {
                order,
                unit,
                withdrawal,
                to,
                distance_m,
                takes,
                arrives,
                why,
                replaces,
            } => {
                let mut text = format!(
                    "Order {order}: {unit} {} to {to}, {} in {takes}, arriving at {arrives}: {why}.",
                    if *withdrawal {
                        "withdraws"
                    } else {
                        "falls back"
                    },
                    super::route::distance(f64::from(*distance_m))
                );
                if let Some(r) = replaces {
                    text += &format!(" Replaces order {r}.");
                }
                text
            }
            Event::OrderResumed {
                order,
                unit,
                to,
                distance_m,
                takes,
                arrives,
            } => format!(
                "{unit} resumed order {order}: {} to go to {to}, in {takes}, arriving at {arrives}.",
                super::route::distance(f64::from(*distance_m))
            ),
            Event::OrderClosed {
                order,
                unit,
                reason,
            } => format!("{unit}'s order {order} was closed: {reason}."),
            Event::Disengaged { contact, reason } => format!("Contact {contact} ended: {reason}."),
            Event::ScenarioEnded { moving, unresolved } => {
                let mut text = "The scenario ends.".to_string();
                if !moving.is_empty() {
                    text += &format!(" Still moving: {}.", moving.join(", "));
                }
                for c in unresolved {
                    text += &format!(" Contact {c} is unresolved; its last state stands.");
                }
                text
            }
        }
    }
}
