// SPDX-License-Identifier: AGPL-3.0-or-later
//! The event log on a terrain map: everything that happens, in order, and
//! who may see it, as in the sector engine's log ([`crate::events`]).
//!
//! Each entry is public, for one side, or for the master record only.
//! Reports never name enemy units: each side gives the enemy units it has
//! seen its own labels, such as "enemy 1". Only the master record says
//! which unit saw which, and why.

use olive_drab_terrain::Tier;
use serde::Serialize;

use super::control::{ByTier, Outcome, Preservation, Tally};
use super::light::Light;
use super::resume::Cause;
use super::scenario::AfterContact;
use crate::clock::Time;
use crate::dice::{Category, Relationship};
use crate::events::{Visibility, capitalized, list};
use crate::judgment::{BandCall, Sight};
use crate::orders::Response;
use crate::rules::ConditionKind;
use crate::units::{Preparation, Readiness, Side, Strength, UnitId};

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
    /// Public: the scenario, its map and its end. The dice's seed is
    /// the master record's ([`Event::DiceSeed`]): with it and the rules,
    /// anyone could tell every roll to come.
    ScenarioStarted {
        name: String,
        map: String,
        ends: String,
    },
    /// Master record only, when units see and fight each other: the
    /// dice's seed.
    DiceSeed {
        seed: u64,
    },
    SideBriefed {
        side: Side,
        name: String,
        /// Each unit and where it stands, such as `N1 at FE 5374 9773`.
        units: Vec<String>,
        /// Its ways on and off the map, each with its grid reference.
        ways: Vec<String>,
    },
    /// At the start: the side that holds every objective (C1).
    ObjectivesHeld {
        side: Side,
        /// How many objectives of each tier, primary first.
        total: ByTier,
    },
    ConditionStarted {
        condition: ConditionKind,
    },
    ConditionEnded {
        condition: ConditionKind,
    },
    /// At the start of a scenario with day and night: the date of Day 1,
    /// the clock's offset from UTC, and the light.
    Calendar {
        /// Such as `1 December 2026`.
        date: String,
        /// Such as `UTC+01:00`.
        utc_offset: String,
        light: Light,
        next: Option<NextLight>,
    },
    /// Sunset, nightfall, first light or sunrise.
    LightChanged {
        from: Light,
        to: Light,
        next: Option<NextLight>,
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
        /// The way it leaves the map by, for an order to leave.
        leaves_by: Option<String>,
    },
    HoldOrdered {
        order: String,
        unit: UnitId,
        at: String,
        replaces: Option<String>,
    },
    /// An order to stand and watch closely: the unit sees farther (S12).
    ObserveOrdered {
        order: String,
        unit: UnitId,
        at: String,
        replaces: Option<String>,
    },
    /// An order to stand and reorganize: out of contact the unit gets
    /// back readiness, then strength (S13).
    ReorganizeOrdered {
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
        /// The same as data. `None` for a report from the fighting in a
        /// contact.
        seen_by: Option<SeenBy>,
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
        /// The same units by name.
        units: Vec<UnitId>,
        /// What the side knows of the enemy's units in it.
        observed: Vec<String>,
        /// The same as data.
        enemies: Vec<Observed>,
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
        /// The same as data.
        by: ChosenBy,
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
    /// An exchange came due while no two units in the contact were
    /// engaged: it waits until some are.
    ExchangeWaits {
        contact: ContactId,
        number: u32,
    },
    Consequence {
        contact: ContactId,
        unit: UnitId,
        effect: String,
        /// The same as data.
        came: Came,
        /// Why the unit found nowhere to fall back to, as far as its side
        /// knows, when it didn't.
        no_way_out: Option<String>,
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
        /// Its instruction for contact from now on, such as `withdraw`.
        on_contact: Option<String>,
    },
    OrderResumed {
        order: String,
        unit: UnitId,
        to: String,
        distance_m: u32,
        takes: String,
        arrives: String,
        /// The way it leaves the map by, for an order to leave.
        leaves_by: Option<String>,
        /// Why the move goes on after the contact that paused it.
        cause: Cause,
        because: String,
    },
    /// New instructions for a unit, which goes on with what it is doing.
    Instructed {
        order: String,
        unit: UnitId,
        /// Its instruction for contact, such as `hold, and withdraw once
        /// depleted`.
        on_contact: Option<String>,
        /// What becomes of a move of its that a contact pauses.
        after_contact: Option<AfterContact>,
    },
    /// A unit comes onto the map by one of its side's ways.
    EnteredMap {
        unit: UnitId,
        at: String,
        way: String,
    },
    /// A unit leaves the map by one of its side's ways: a formal
    /// withdrawal from the scenario (C3).
    LeftMap {
        unit: UnitId,
        order: String,
        way: String,
        at: String,
    },
    /// An objective changes hands, or starts or stops being contested
    /// (C1).
    ObjectiveChanged {
        objective: String,
        kind: String,
        tier: Tier,
        at: String,
        /// The side that holds it now.
        holder: Side,
        contested: bool,
        /// The side that held it before, when it changed hands.
        taken_from: Option<Side>,
    },
    /// Master record only: an exchange fought within reach of protected
    /// sites counts as fire on them, for a later laws-of-war layer (C5).
    ProtectedSiteFire {
        contact: ContactId,
        number: u32,
        /// Each unit and the protected site it fought near, such as `R2
        /// 40 m from Kościół (church)`.
        near: Vec<String>,
    },
    /// A unit resting out of contact gets back a step of readiness (S13).
    ReadinessRecovered {
        unit: UnitId,
        from: Readiness,
        to: Readiness,
    },
    /// A steady unit reorganizing out of contact gets back a step of
    /// strength (S13).
    StrengthRecovered {
        unit: UnitId,
        from: Strength,
        to: Strength,
    },
    /// A unit that reorganizes is steady and fresh: it holds.
    ReorganizeFinished {
        unit: UnitId,
        at: String,
    },
    OrderClosed {
        order: String,
        unit: UnitId,
        reason: String,
        cause: Cause,
        /// Where the order would have moved the unit.
        to: Option<String>,
    },
    Disengaged {
        contact: ContactId,
        reason: String,
        /// For how many seconds before, no two enemy units in it had been
        /// within reach of each other.
        quiet_s: u32,
    },
    /// One side's units still moving at the end, which stop where they
    /// are: for that side only, since reports never name enemy units.
    StillMoving {
        units: Vec<UnitId>,
    },
    ScenarioEnded {
        /// Contacts still open: their last state stands.
        unresolved: Vec<ContactId>,
    },
    /// The day's result on the objectives (C2, C3).
    DayResult {
        outcome: Outcome,
        /// The side that could no longer field a force, when the result
        /// came at once.
        unable: Option<Side>,
        tally: Tally,
        /// For a draw with a stronger side: the tier that decided it.
        decided_by: Option<Tier>,
    },
    /// The secondary conditions (C4).
    SecondaryConditions {
        preservation: Option<Preservation>,
        /// Each side that got every unit that is not broken off the map,
        /// and how many units that was. The entry is public, so it
        /// counts them rather than name them.
        evacuation: Vec<(Side, usize)>,
    },
}

/// The unit that saw an enemy unit, and where it saw it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SeenBy {
    pub unit: UnitId,
    /// How far from it and which way, such as `640 m to the south-east`.
    pub away: String,
}

/// An enemy unit as a side's report puts it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Observed {
    /// The side's own label for it, such as `enemy 1`.
    pub label: String,
    /// Its grid reference, as precise as the report is sure.
    pub at: String,
    pub confidence: Sight,
}

/// What a unit's response in an exchange went by.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ChosenBy {
    /// Its instruction for contact.
    Instruction,
    /// Its instruction, which says to withdraw once it is this worn.
    Limit,
    /// The default for a unit that had no instruction by the deadline
    /// (J5).
    Default,
    /// It is broken: a broken unit withdraws, whatever it was told.
    Broken,
    /// It is too worn to attack again: it holds.
    TooWorn,
    /// It has no weapons to press the enemy with: it holds.
    Unarmed,
}

/// What came of an exchange for a unit: one consequence (J4), as it
/// turned out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Came {
    /// It lost a step of strength.
    Losses { from: Strength, to: Strength },
    /// It was steady, or recovering, and is shaken.
    Shaken,
    /// The order that waits for its contact to end starts this much
    /// later.
    Delay { minutes: u32 },
    /// It was to lose time, and has no order waiting: it loses nothing.
    NoDelay,
    /// It improved its position.
    DugIn { position: Preparation },
    /// It learned where the enemy units in the contact are.
    Learned,
    /// It gave ground.
    GaveGround,
    /// It withdrew, in good order or under pressure.
    Withdrew { pressed: bool },
    /// It was to withdraw, and could not break away: it stays engaged, and
    /// lost a step of strength.
    HeldFast { from: Strength, to: Strength },
    /// It was to withdraw, and found nowhere safe to go: it stays engaged.
    NoWayOut,
    /// It was to give ground, and had nowhere safe to go: it lost a step
    /// of strength instead.
    NoGround { from: Strength, to: Strength },
    /// Its attack was beaten off.
    BeatenOff,
}

/// Objective counts as words: `7 primary, 12 secondary and 15 tertiary`.
pub(super) fn by_tier(counts: &ByTier) -> String {
    format!(
        "{} primary, {} secondary and {} tertiary",
        counts[0], counts[1], counts[2]
    )
}

/// The day's result in words, without the tally: `Result: a draw. ...`.
pub fn outcome_text(
    outcome: Outcome,
    unable: Option<Side>,
    tally: &Tally,
    decided_by: Option<Tier>,
) -> String {
    let primaries = tally.total[0];
    match (outcome, unable) {
        (Outcome::Win(side), Some(out)) => format!(
            "Result: {out} can no longer field a force: every unit of it that can hold ground is broken or has left the map. {side} holds every primary objective, so {side} wins at once."
        ),
        (Outcome::Win(side), None) => format!(
            "Result: {side} holds every primary objective, none of them contested, and wins."
        ),
        (Outcome::Draw(stronger), _) => {
            let contested = tally.contested[0];
            let mut text = format!(
                "Result: a draw. {contested} of the {primaries} primary objectives {} contested.",
                if contested == 1 { "is" } else { "are" }
            );
            match (stronger, decided_by) {
                (Some(side), Some(tier)) => {
                    let why = match tier {
                        Tier::Primary => "holding more primary objectives".to_string(),
                        Tier::Secondary => {
                            "holding as many primary objectives and more secondary ones"
                                .to_string()
                        }
                        _ => "holding as many primary and secondary objectives and more tertiary ones".to_string(),
                    };
                    text += &format!(
                        " {side} has the stronger position, {why}: a narrative result, not a win."
                    );
                }
                _ => {
                    text += " Neither side has the stronger position: both hold as many objectives of every tier."
                }
            }
            text
        }
        (Outcome::NoWin, _) => format!(
            "Result: neither side wins. NATO holds {} of the {primaries} primary objectives and Russia {}, and none is contested.",
            tally.nato[0], tally.russia[0]
        ),
    }
}

/// Who holds how many objectives, and how many are contested.
fn tally_text(t: &Tally) -> String {
    let mut text = format!(
        "Objectives held: NATO {}; Russia {}.",
        by_tier(&t.nato),
        by_tier(&t.russia)
    );
    if t.contested.iter().any(|n| *n > 0) {
        text += &format!(" Contested among them: {}.", by_tier(&t.contested));
    }
    text
}

/// The next change of the light, before the scenario ends.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct NextLight {
    pub light: Light,
    /// When, such as `D1 15:51`.
    pub at: String,
}

/// The light as it is now, and until when: `twilight until night falls
/// at D1 15:51`.
pub(super) fn light_until(now: Light, next: Option<&NextLight>) -> String {
    let state = match now {
        Light::Day => "daylight",
        Light::Twilight => "twilight",
        Light::Night => "dark",
    };
    let Some(next) = next else {
        return format!("{state} until the end");
    };
    let change = match (now, next.light) {
        (_, Light::Night) => "night falls",
        (_, Light::Day) => "sunrise",
        (Light::Day, Light::Twilight) => "sunset",
        (_, Light::Twilight) => "first light",
    };
    format!("{state} until {change} at {}", next.at)
}

/// An order to hold, observe or reorganize where the unit stands, in
/// words: `task` is what the unit does, such as `N1 holds at FE 5374
/// 9773`.
fn stand_text(order: &str, task: &str, replaces: &Option<String>) -> String {
    let mut text = format!("Order {order} accepted: {task}.");
    if let Some(r) = replaces {
        text += &format!(" It stops there. Replaces order {r}.");
    }
    text
}

impl Event {
    /// The unit the event is about, if it is about one of the units
    /// whose side sees it.
    pub fn unit(&self) -> Option<&str> {
        match self {
            Event::MoveOrdered { unit, .. }
            | Event::HoldOrdered { unit, .. }
            | Event::ObserveOrdered { unit, .. }
            | Event::ReorganizeOrdered { unit, .. }
            | Event::ReadinessRecovered { unit, .. }
            | Event::StrengthRecovered { unit, .. }
            | Event::ReorganizeFinished { unit, .. }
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
            | Event::Instructed { unit, .. }
            | Event::OrderClosed { unit, .. }
            | Event::EnteredMap { unit, .. }
            | Event::LeftMap { unit, .. } => Some(unit),
            Event::Seen { watcher, .. } => Some(watcher),
            _ => None,
        }
    }

    /// The event in words.
    pub fn describe(&self) -> String {
        match self {
            Event::ScenarioStarted { name, map, ends } => {
                format!("Scenario \"{name}\" starts on the {map} terrain map. It ends at {ends}.")
            }
            Event::DiceSeed { seed } => format!(
                "The dice's seed is {seed}: the same seed and the same orders always roll the same."
            ),
            Event::SideBriefed {
                side,
                name,
                units,
                ways,
            } => {
                let mut text = format!("{side}: {name}. Units {}.", list(units));
                if !ways.is_empty() {
                    text += &format!(" Ways on and off the map: {}.", ways.join("; "));
                }
                text
            }
            Event::ObjectivesHeld { side, total } => format!(
                "{side} holds all {} objectives at the start: {}.",
                total.iter().sum::<u32>(),
                by_tier(total)
            ),
            Event::ConditionStarted { condition } => {
                format!("{} begins.", capitalized(condition.label()))
            }
            Event::ConditionEnded { condition } => {
                format!("{} ends.", capitalized(condition.label()))
            }
            Event::Calendar {
                date,
                utc_offset,
                light,
                next,
            } => format!(
                "Day 1 is {date}, and the clock keeps {utc_offset}. {}.",
                capitalized(&light_until(*light, next.as_ref()))
            ),
            Event::LightChanged { from, to, next } => {
                let change = match (from, to) {
                    (_, Light::Night) => "Night falls",
                    (_, Light::Day) => "The sun rises",
                    (Light::Day, Light::Twilight) => "The sun sets",
                    (_, Light::Twilight) => "First light",
                };
                format!("{change}: {}.", light_until(*to, next.as_ref()))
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
                leaves_by,
            } => {
                let mut text = match leaves_by {
                    Some(way) => format!(
                        "Order {order} accepted: {unit} leaves the map by {way}, moving to {to}"
                    ),
                    None => format!("Order {order} accepted: {unit} moves to {to}"),
                };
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
            } => stand_text(order, &format!("{unit} holds at {at}"), replaces),
            Event::ObserveOrdered {
                order,
                unit,
                at,
                replaces,
            } => stand_text(order, &format!("{unit} observes from {at}"), replaces),
            Event::ReorganizeOrdered {
                order,
                unit,
                at,
                replaces,
            } => stand_text(order, &format!("{unit} reorganizes at {at}"), replaces),
            Event::ReadinessRecovered { unit, from, to } => format!(
                "{unit} recovers readiness: now {}, no longer {}.",
                to.label(),
                from.label()
            ),
            Event::StrengthRecovered { unit, from, to } => format!(
                "{unit} recovers strength: now {}, no longer {}.",
                to.label(),
                from.label()
            ),
            Event::ReorganizeFinished { unit, at } => {
                format!("{unit} has finished reorganizing: steady and fresh, it holds at {at}.")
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
                ..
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
                ..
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
                ..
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
            Event::ExchangeWaits { contact, number } => format!(
                "Contact {contact}, exchange {number} waits: no unit in it is within reach of an enemy unit in it."
            ),
            Event::Consequence {
                contact,
                unit,
                effect,
                ..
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
                ..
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
                leaves_by,
                ..
            } => {
                let mut text = format!(
                    "{unit} resumed order {order}: {} to go to {to}, in {takes}, arriving at {arrives}",
                    super::route::distance(f64::from(*distance_m))
                );
                if let Some(way) = leaves_by {
                    text += &format!(", to leave the map by {way}");
                }
                text + "."
            }
            Event::Instructed {
                order,
                unit,
                on_contact,
                after_contact,
            } => {
                let mut text = format!(
                    "Order {order} accepted: {unit} goes on with what it is doing, under new instructions."
                );
                text += &match on_contact {
                    Some(answer) => format!(" In contact it will {answer}."),
                    None => " It has no instruction for contact.".to_string(),
                };
                match after_contact {
                    Some(AfterContact::GoOn) => text += " After a contact its move goes on.",
                    Some(AfterContact::Wait) => {
                        text += " After a contact it waits for its next order.";
                    }
                    None => {}
                }
                text
            }
            Event::EnteredMap { unit, at, way } => {
                format!("{unit} comes onto the map at {at}, by {way}.")
            }
            Event::LeftMap {
                unit,
                order,
                way,
                at,
            } => format!(
                "{unit} left the map by {way} at {at}, completing order {order}: a formal withdrawal from the scenario."
            ),
            Event::ObjectiveChanged {
                objective,
                kind,
                tier,
                at,
                holder,
                contested,
                taken_from,
            } => {
                let what = format!("{objective} ({kind}, a {} objective at {at})", tier.label());
                match (taken_from, contested) {
                    (Some(from), _) => format!("{holder} takes {what} from {from}."),
                    (None, true) => format!(
                        "{} is contested: units of both sides stand there. {holder} still holds it.",
                        capitalized(&what)
                    ),
                    (None, false) => format!(
                        "{} is no longer contested: {holder} holds it.",
                        capitalized(&what)
                    ),
                }
            }
            Event::ProtectedSiteFire {
                contact,
                number,
                near,
            } => format!(
                "Contact {contact}, exchange {number} counts as fire on protected sites: {}. Noted for a later laws-of-war layer.",
                near.join("; ")
            ),
            Event::OrderClosed {
                order,
                unit,
                reason,
                ..
            } => format!("{unit}'s order {order} was closed: {reason}."),
            Event::Disengaged {
                contact, reason, ..
            } => format!("Contact {contact} ended: {reason}."),
            Event::StillMoving { units } => format!(
                "Still moving at the end, so stopped where {}: {}.",
                if units.len() == 1 {
                    "it is"
                } else {
                    "they are"
                },
                list(units)
            ),
            Event::ScenarioEnded { unresolved } => {
                let mut text = "The scenario ends.".to_string();
                for c in unresolved {
                    text += &format!(" Contact {c} is unresolved; its last state stands.");
                }
                text
            }
            Event::DayResult {
                outcome,
                unable,
                tally,
                decided_by,
            } => format!(
                "{} {}",
                outcome_text(*outcome, *unable, tally, *decided_by),
                tally_text(tally)
            ),
            Event::SecondaryConditions {
                preservation,
                evacuation,
            } => {
                let preservation = match preservation {
                    Some(p) => {
                        let shares = format!(
                            "{} of its {} strength points ({}%) to {}'s {} of {} ({}%)",
                            p.kept.points,
                            p.kept.of,
                            p.kept.pct(),
                            p.side.other(),
                            p.other_kept.points,
                            p.other_kept.of,
                            p.other_kept.pct()
                        );
                        if p.achieved {
                            format!("Preservation achieved: {} won keeping {shares}.", p.side)
                        } else {
                            format!("No preservation: {} won but kept {shares}.", p.side)
                        }
                    }
                    None => "No preservation: nobody won.".to_string(),
                };
                let evacuation = if evacuation.is_empty() {
                    "No evacuation: no side that did not win got all its unbroken units off the map."
                        .to_string()
                } else {
                    evacuation
                        .iter()
                        .map(|(side, units)| {
                            if *units == 1 {
                                format!(
                                    "Evacuation achieved by {side}: its only unbroken unit left the map."
                                )
                            } else {
                                format!(
                                    "Evacuation achieved by {side}: all {units} of its unbroken units left the map."
                                )
                            }
                        })
                        .collect::<Vec<_>>()
                        .join(" ")
                };
                format!("Secondary conditions. {preservation} {evacuation}")
            }
        }
    }
}
