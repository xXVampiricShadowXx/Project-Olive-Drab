// SPDX-License-Identifier: AGPL-3.0-or-later
//! The event log: everything that happens, in order, and who may see it.
//!
//! The engine writes one authoritative log, the master record. Each entry
//! says who may see it:
//!
//! - **public:** both commanders, such as control changes and the dice
//!   rolls of a contact both sides are in;
//! - **nato** or **russia:** one side only, such as its own orders, its
//!   reports and its units' consequences;
//! - **master:** the game master's record only, such as the band
//!   comparison and the true position of every unit.
//!
//! A side's view of the game is the public entries plus its own. Reports
//! never name enemy units: each side gives the enemy units it has seen its
//! own labels, such as "enemy 1".

use serde::{Serialize, Serializer};

use crate::clock::Time;
use crate::contact::ContactId;
use crate::control::ControlState;
use crate::dice::{Category, Relationship};
use crate::judgment::{BandCall, Sight};
use crate::map::SectorId;
use crate::orders::Response;
use crate::rules::ConditionKind;
use crate::units::{Preparation, Side, UnitId};

/// Who may see a log entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Visibility {
    Public,
    Side(Side),
    Master,
}

impl Visibility {
    /// Whether a side's commander may see the entry.
    pub fn shown_to(self, side: Side) -> bool {
        match self {
            Visibility::Public => true,
            Visibility::Side(s) => s == side,
            Visibility::Master => false,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Visibility::Public => "public",
            Visibility::Side(Side::Nato) => "nato",
            Visibility::Side(Side::Russia) => "russia",
            Visibility::Master => "master",
        }
    }
}

impl Serialize for Visibility {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        serializer.serialize_str(self.label())
    }
}

/// One entry in the log.
#[derive(Clone, Debug, Serialize)]
pub struct Logged {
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

#[derive(Clone, Debug, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Event {
    ScenarioStarted {
        name: String,
        map: String,
        seed: u64,
        ends: String,
    },
    SideBriefed {
        side: Side,
        name: String,
        units: Vec<UnitId>,
        zone: Vec<SectorId>,
    },
    ConditionStarted {
        condition: ConditionKind,
    },
    ConditionEnded {
        condition: ConditionKind,
    },
    OrderAccepted {
        order: String,
        unit: UnitId,
        task: String,
        done_at: Option<String>,
        timing: Option<String>,
        replaces: Option<String>,
        waits_for_contact: bool,
    },
    OrderReturned {
        order: String,
        unit: UnitId,
        reason: String,
    },
    Entered {
        unit: UnitId,
        sector: SectorId,
        sector_name: String,
    },
    PositionImproved {
        unit: UnitId,
        preparation: Preparation,
    },
    OrderDone {
        order: String,
        unit: UnitId,
    },
    OrderResumed {
        order: String,
        unit: UnitId,
        done_at: String,
    },
    OrderClosed {
        order: String,
        unit: UnitId,
        reason: String,
    },
    Observed {
        unit: UnitId,
        sector: SectorId,
        seen: Vec<String>,
    },
    Report {
        label: String,
        sector: SectorId,
        confidence: Sight,
        moving: bool,
        source: String,
        stale_after: String,
    },
    ContactOpened {
        contact: ContactId,
        units: Vec<UnitId>,
        sectors: Vec<SectorId>,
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
    ContactReport {
        contact: ContactId,
        own_units: Vec<UnitId>,
        sectors: Vec<SectorId>,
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
    Disengaged {
        contact: ContactId,
        reason: String,
    },
    ControlChanged {
        area: String,
        state: ControlState,
    },
    Unresolved {
        contact: ContactId,
    },
    RuleGap {
        what: String,
    },
    ScenarioEnded {
        result: String,
        town: ControlState,
        narrative: Option<String>,
    },
}

pub(crate) fn list(items: &[String]) -> String {
    if items.is_empty() {
        "none".to_string()
    } else {
        items.join(", ")
    }
}

impl Event {
    /// The event in words.
    pub fn describe(&self) -> String {
        match self {
            Event::ScenarioStarted {
                name,
                map,
                seed,
                ends,
            } => {
                format!(
                    "Scenario \"{name}\" starts on the {map} map with seed {seed}. It ends at {ends}."
                )
            }
            Event::SideBriefed {
                side,
                name,
                units,
                zone,
            } => {
                format!(
                    "{side}: {name}. Units {}. Starting zone {}.",
                    list(units),
                    list(zone)
                )
            }
            Event::ConditionStarted { condition } => {
                format!("{} begins.", capitalized(condition.label()))
            }
            Event::ConditionEnded { condition } => {
                format!("{} ends.", capitalized(condition.label()))
            }
            Event::OrderAccepted {
                order,
                unit,
                task,
                done_at,
                timing,
                replaces,
                waits_for_contact,
            } => {
                let mut text = format!("Order {order} accepted: {unit} {task}");
                if let Some(t) = timing {
                    text += &format!(" ({t})");
                }
                text += ".";
                if *waits_for_contact {
                    text += " It starts when the unit's contact ends, and its contact instruction applies now.";
                } else if let Some(d) = done_at {
                    text += &format!(" Done at {d}.");
                }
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
            Event::Entered {
                unit,
                sector,
                sector_name,
            } => format!("{unit} entered {sector} ({sector_name})."),
            Event::PositionImproved { unit, preparation } => {
                format!("{unit}'s position is now {}.", preparation.label())
            }
            Event::OrderDone { order, unit } => format!("{unit} completed order {order}."),
            Event::OrderResumed {
                order,
                unit,
                done_at,
            } => {
                format!("{unit} resumed order {order}. Done at {done_at}.")
            }
            Event::OrderClosed {
                order,
                unit,
                reason,
            } => format!("{unit}'s order {order} was closed: {reason}."),
            Event::Observed { unit, sector, seen } => {
                if seen.is_empty() {
                    format!("{unit} observed {sector}: no enemy seen.")
                } else {
                    format!("{unit} observed {sector}: {}.", seen.join("; "))
                }
            }
            Event::Report {
                label,
                sector,
                confidence,
                moving,
                source,
                stale_after,
            } => {
                let moving = if *moving { ", moving" } else { "" };
                format!(
                    "Report: {label} in {sector}{moving}. Confidence: {}. Source: {source}. May be stale after {stale_after}.",
                    confidence.label()
                )
            }
            Event::ContactOpened {
                contact,
                units,
                sectors,
                trigger,
                window,
                first_exchange,
                surprised,
            } => {
                let mut text = format!(
                    "Contact {contact} opened in {}: {trigger}. Units: {}. Response window {window} min; first exchange at {first_exchange}.",
                    list(sectors),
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
            } => {
                format!("Contact {contact}: {} joined ({trigger}).", list(units))
            }
            Event::ContactReport {
                contact,
                own_units,
                sectors,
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
                    "Contact {contact} report: our {} in contact around {}. Observed: {}. {decision}",
                    list(own_units),
                    list(sectors),
                    list(observed)
                )
            }
            Event::ResponseChosen {
                contact,
                unit,
                response,
                source,
            } => {
                format!(
                    "Contact {contact}: {unit} will {} ({source}).",
                    response.label()
                )
            }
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
            Event::Disengaged { contact, reason } => format!("Contact {contact} ended: {reason}."),
            Event::ControlChanged { area, state } => format!("{area}: {}.", state.label()),
            Event::Unresolved { contact } => {
                format!("Contact {contact} is unresolved at the close; its last state stands.")
            }
            Event::RuleGap { what } => format!("Rule gap: {what}."),
            Event::ScenarioEnded {
                result,
                town,
                narrative,
            } => {
                let mut text = format!(
                    "Final control check: the town is {}. {result}.",
                    town.label()
                );
                if let Some(n) = narrative {
                    text += &format!(" {n}");
                }
                text
            }
        }
    }
}

pub(crate) fn capitalized(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}
