// SPDX-License-Identifier: AGPL-3.0-or-later
//! The log in plain words: what a side's commander reads of it.
//!
//! The log ([`super::log`]) is the engine's record. Each entry says what
//! one rule did, with the dice, the orders' names and the rules' own terms.
//! That is what a run is looked into with, and too much to follow a fight
//! by. [`words`] says the same for a player:
//!
//! - It speaks from the side's own point of view, of "your side" and "the
//!   enemy".
//! - An exchange is one entry: which side had the edge, what each of the
//!   side's units did, and what came of it. The log's entries for each
//!   response and each consequence have no words of their own, and neither
//!   has a report that says what an earlier one of the same moment said.
//! - The dice, the orders' names and the rules' codes stay out. What a
//!   report says of its source and of how sure it is stays in.
//!
//! The words come from the entries the side may see and from nothing else,
//! so they tell it nothing that the log doesn't. They don't depend on when
//! they are asked for either: an entry's come from itself and from others
//! that the engine logged with it, at one go. So a client that has been
//! there all along reads what one that joins later does.
//!
//! The log's own text stays as it is beside them: a saved world is checked
//! against it ([`super::journal`]).

use super::control::{Outcome, Preservation, Tally};
use super::log::{Came, ChosenBy, ContactId, Entry, Event, by_tier, light_until};
use super::route::{distance, duration};
use super::scenario::AfterContact;
use crate::clock;
use crate::dice::SideOutcome;
use crate::events::capitalized;
use crate::judgment::Sight;
use crate::orders::Response;
use crate::units::{Readiness, Side, Strength};
use olive_drab_terrain::Tier;

const SECONDS_PER_DAY: u32 = 24 * 60 * 60;

/// The entry at `i` of the world's log in plain words for `side`. `None`
/// when the side may not see it, and when another entry of the same moment
/// tells it.
pub fn words(log: &[Entry], i: usize, side: Side) -> Option<String> {
    let entry = log.get(i).filter(|e| e.to.shown_to(side))?;
    let at_once = |e: &&Entry| e.at == entry.at;
    let before = log[..i].iter().rev().take_while(at_once);
    let after = log[i + 1..].iter().take_while(at_once);
    let seen = |e: &&Entry| e.to.shown_to(side);
    let text = match &entry.event {
        // The exchange they belong to tells of these.
        Event::ResponseChosen { .. } | Event::Consequence { .. } => return None,
        Event::Report {
            label,
            at,
            confidence,
            ..
        } if before.clone().filter(seen).any(|e| {
            matches!(&e.event, Event::Report { label: l, at: a, confidence: c, .. }
                if (l, a, c) == (label, at, confidence))
        }) =>
        {
            return None;
        }
        Event::ExchangeRolled {
            contact,
            number,
            relationship,
            ..
        } => {
            let another = |e: &&Entry| matches!(&e.event, Event::ExchangeRolled { contact: c, .. } if c == contact);
            let mut chosen: Vec<&Entry> = before.take_while(|e| !another(e)).filter(seen).collect();
            chosen.reverse();
            let came: Vec<&Entry> = after.take_while(|e| !another(e)).filter(seen).collect();
            exchange(
                *contact,
                *number,
                relationship.for_side(side),
                &parts(*contact, &chosen, &came),
            )
        }
        event => of_event(event, side),
    };
    Some(times(&text, entry.at.seconds() / SECONDS_PER_DAY + 1))
}

/// An entry that no other one has a part in, with its times as the log
/// writes them.
fn of_event(event: &Event, side: Side) -> String {
    match event {
        Event::ScenarioStarted { name, map, ends } => {
            format!("\"{name}\" begins, on the {map} map. It ends at {ends}.")
        }
        Event::SideBriefed {
            name, units, ways, ..
        } => {
            let mut text = format!("Your side: {name}. Its units: {}.", units.join("; "));
            if !ways.is_empty() {
                text += &format!(" Its ways on and off the map: {}.", ways.join("; "));
            }
            text
        }
        Event::ObjectivesHeld {
            side: holder,
            total,
        } => format!(
            "{} holds all {} objectives at the start: {}.",
            capitalized(who(*holder, side)),
            total.iter().sum::<u32>(),
            by_tier(total)
        ),
        Event::Calendar {
            date,
            utc_offset,
            light,
            next,
        } => format!(
            "Day 1 is {date}, and the clock keeps {utc_offset}. {}.",
            capitalized(&light_until(*light, next.as_ref()))
        ),
        Event::MoveOrdered {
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
            ..
        } => {
            let mut text = match leaves_by {
                Some(way) => format!("{unit} sets off to leave the map at {to}, by {way}"),
                None => format!("{unit} sets off for {to}"),
            };
            if !via.is_empty() {
                text += &format!(", by way of {}", via.join(", then "));
            }
            text += &format!(
                ": {} in {takes}, there at {arrives}.",
                distance(f64::from(*distance_m))
            );
            if !route.is_empty() {
                text += &format!(" Route: {route}.");
            }
            if !crossings.is_empty() {
                text += &format!(" It {}.", crossings.join(", then "));
            }
            if let Some(short) = stops_short {
                text += &format!(" {short}.");
            }
            text + in_place(replaces)
        }
        Event::HoldOrdered {
            unit, at, replaces, ..
        } => format!("{unit} holds at {at}.{}", in_place(replaces)),
        Event::ObserveOrdered {
            unit, at, replaces, ..
        } => format!("{unit} observes from {at}.{}", in_place(replaces)),
        Event::ReorganizeOrdered {
            unit, at, replaces, ..
        } => format!("{unit} reorganizes at {at}.{}", in_place(replaces)),
        Event::ReadinessRecovered { unit, from, to } => match to {
            Readiness::Steady => format!("{unit} is steady again."),
            _ => format!("{unit} is {}, no longer {}.", to.label(), from.label()),
        },
        Event::StrengthRecovered { unit, from, to } => match to {
            Strength::Fresh => format!("{unit} is back at full strength: fresh again."),
            _ => format!(
                "{unit} has got some of its strength back: now {}, no longer {}.",
                to.label(),
                from.label()
            ),
        },
        Event::AlreadyThere {
            unit,
            at,
            to,
            short_by,
            replaces,
            ..
        } => {
            let text = match short_by {
                None => format!("{unit} is at {to} already, and stays there."),
                Some(short) => {
                    format!("{unit} stays at {at}, {short} from {to}: it can get no nearer.")
                }
            };
            text + in_place(replaces)
        }
        Event::OrderWaits {
            unit,
            task,
            instruction,
            replaces,
            ..
        } => format!(
            "{unit} {task} once its contact is over. {}{}",
            if *instruction {
                "Its instruction for contact applies now."
            } else {
                "Until then it has no instruction for contact."
            },
            in_place(replaces)
        ),
        Event::OrderReturned { unit, reason, .. } => {
            format!("{unit}'s order came back: {reason}.")
        }
        Event::Arrived {
            unit, at, short_by, ..
        } => match short_by {
            None => format!("{unit} has arrived at {at}."),
            Some(short) => format!(
                "{unit} has stopped at {at}, {short} short of where it was going: it can get no nearer."
            ),
        },
        Event::Report {
            label,
            at,
            confidence,
            moving,
            source,
            seen_by,
            ..
        } => {
            let moving = if *moving { ", moving" } else { "" };
            let place = place(at);
            let sure = confidence.label();
            match (seen_by, confidence) {
                (Some(by), Sight::Suspected) => {
                    format!("{} suspects {label} {place}, {}{moving}.", by.unit, by.away)
                }
                (Some(by), _) => {
                    format!(
                        "{} sees {label} {place}, {}{moving} ({sure}).",
                        by.unit, by.away
                    )
                }
                (None, _) => {
                    format!(
                        "{}: {label} is {place}{moving} ({sure}).",
                        capitalized(source)
                    )
                }
            }
        }
        Event::OutOfView {
            label,
            last_at,
            last_seen,
        } => format!(
            "{} is out of sight, last seen {} at {last_seen}.",
            capitalized(label),
            place(last_at)
        ),
        Event::ContactLeft { contact, unit } => {
            format!("{unit} is out of contact {contact}: no enemy in it is within reach any more.")
        }
        Event::ContactReport {
            contact,
            units,
            enemies,
            next_exchange,
            immediate,
            awaiting,
            ..
        } => {
            let one = units.len() == 1;
            let answer = match (awaiting.is_empty(), immediate) {
                (true, true) if one => "It acts on its instruction at once.".to_string(),
                (true, true) => "They act on their instructions at once.".to_string(),
                (true, false) if one => format!("It acts on its instruction at {next_exchange}."),
                (true, false) => format!("They act on their instructions at {next_exchange}."),
                (false, true) => format!("{} had no instruction for it.", names(awaiting)),
                (false, false) => format!(
                    "{} {} an instruction by {next_exchange}.",
                    names(awaiting),
                    if awaiting.len() == 1 { "needs" } else { "need" }
                ),
            };
            let enemies: Vec<String> = enemies
                .iter()
                .map(|e| format!("{} {} ({})", e.label, place(&e.at), e.confidence.label()))
                .collect();
            format!(
                "Contact {contact}: {} {} in contact with {}. {answer}",
                names(units),
                if one { "is" } else { "are" },
                names(&enemies)
            )
        }
        Event::ExchangeWaits { contact, .. } => {
            format!("Contact {contact} goes quiet: the units in it are out of each other's reach.")
        }
        Event::FallingBack {
            unit,
            withdrawal,
            to,
            distance_m,
            arrives,
            why,
            replaces,
            on_contact,
            ..
        } => {
            let mut text = format!(
                "{unit} {} {} to {to}, there at {arrives}: {why}.",
                if *withdrawal {
                    "withdraws"
                } else {
                    "falls back"
                },
                distance(f64::from(*distance_m))
            );
            if replaces.is_some() {
                text += " It gives up the move it was making.";
            }
            if let Some(answer) = on_contact {
                text += &format!(" If it meets the enemy again, it will {answer}.");
            }
            text
        }
        Event::OrderResumed {
            unit,
            to,
            distance_m,
            arrives,
            leaves_by,
            because,
            ..
        } => {
            let to = match leaves_by {
                Some(way) => format!("{to}, to leave the map by {way}"),
                None => to.clone(),
            };
            format!(
                "{unit} goes on after its contact, because {because}: {} to go to {to}, there at {arrives}.",
                distance(f64::from(*distance_m))
            )
        }
        Event::OrderClosed {
            unit, reason, to, ..
        } => {
            let order = match to {
                Some(to) => format!("order to move to {to}"),
                None => "order".to_string(),
            };
            format!("{unit}'s {order} has ended: {reason}. It waits for its next one.")
        }
        Event::Instructed {
            unit,
            on_contact,
            after_contact,
            ..
        } => {
            let mut text =
                format!("{unit} has new instructions, and goes on with what it is doing.");
            text += &match on_contact {
                Some(answer) => format!(" In contact it will {answer}."),
                None => " It has no instruction for contact.".to_string(),
            };
            text += match after_contact {
                Some(AfterContact::GoOn) => " After a contact its move goes on.",
                Some(AfterContact::Wait) => " After a contact it waits for its next order.",
                None => "",
            };
            text
        }
        Event::LeftMap { unit, way, at, .. } => {
            format!("{unit} has left the map at {at}, by {way}. It takes no further part.")
        }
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
            let own = *holder == side;
            match (taken_from, contested) {
                (Some(_), _) if own => format!("Your side took {what}."),
                (Some(_), _) => format!("The enemy took {what}."),
                (None, true) if own => {
                    format!("Your side still holds {what}, but enemy units are on it too.")
                }
                (None, true) => {
                    format!("Units of your side are on {what}, but the enemy still holds it.")
                }
                (None, false) => format!(
                    "{} is no longer contested: {} holds it.",
                    capitalized(&what),
                    who(*holder, side)
                ),
            }
        }
        Event::Disengaged {
            contact, quiet_s, ..
        } => {
            if *quiet_s > 0 {
                format!(
                    "Contact {contact} is over: the units in it had been out of each other's reach for {}.",
                    duration(f64::from(*quiet_s))
                )
            } else {
                format!("Contact {contact} is over: the units in it are out of each other's reach.")
            }
        }
        Event::StillMoving { units } => format!(
            "{} still on the move at the end, and stopped where {}.",
            if units.len() == 1 {
                format!("{} was", names(units))
            } else {
                format!("{} were", names(units))
            },
            if units.len() == 1 {
                "it was"
            } else {
                "they were"
            }
        ),
        Event::ScenarioEnded { unresolved } => {
            let mut text = "The scenario is over.".to_string();
            for c in unresolved {
                text += &format!(" Contact {c} was still going on.");
            }
            text
        }
        Event::DayResult {
            outcome,
            unable,
            tally,
            decided_by,
        } => format!(
            "{}. {} {}",
            result(*outcome, side),
            result_because(*outcome, *unable, tally, *decided_by, side),
            held(tally, side)
        ),
        Event::SecondaryConditions {
            preservation,
            evacuation,
        } => conditions(preservation.as_ref(), evacuation, side).join(" "),
        // What these say is plain already, or for the master record alone.
        Event::DiceSeed { .. }
        | Event::ConditionStarted { .. }
        | Event::ConditionEnded { .. }
        | Event::LightChanged { .. }
        | Event::ReorganizeFinished { .. }
        | Event::Crossed { .. }
        | Event::Seen { .. }
        | Event::ContactOpened { .. }
        | Event::ContactJoined { .. }
        | Event::ResponseChosen { .. }
        | Event::ExchangeJudged { .. }
        | Event::ExchangeRolled { .. }
        | Event::Consequence { .. }
        | Event::EnteredMap { .. }
        | Event::ProtectedSiteFire { .. } => event.describe(),
    }
}

/// What a unit of the side's did in an exchange, and what came of it, as
/// the log's entries say.
struct Part<'a> {
    unit: &'a str,
    response: Response,
    by: ChosenBy,
    came: Vec<Came>,
    no_way_out: Option<&'a str>,
}

impl Part<'_> {
    /// Whether the same words say what another unit did.
    fn like(&self, other: &Part<'_>) -> bool {
        (self.response, self.by, &self.came) == (other.response, other.by, &other.came)
            && self.no_way_out.is_none()
            && other.no_way_out.is_none()
    }
}

/// The part each of the side's units had in an exchange of a contact, from
/// the entries before its dice and those after.
fn parts<'a>(contact: ContactId, chosen: &[&'a Entry], came: &[&'a Entry]) -> Vec<Part<'a>> {
    let mut parts: Vec<Part<'a>> = Vec::new();
    for entry in chosen {
        if let Event::ResponseChosen {
            contact: c,
            unit,
            response,
            by,
            ..
        } = &entry.event
            && *c == contact
        {
            parts.push(Part {
                unit,
                response: *response,
                by: *by,
                came: Vec::new(),
                no_way_out: None,
            });
        }
    }
    for entry in came {
        if let Event::Consequence {
            contact: c,
            unit,
            came,
            no_way_out,
            ..
        } = &entry.event
            && *c == contact
            && let Some(part) = parts.iter_mut().find(|p| p.unit == unit)
        {
            part.came.push(*came);
            if no_way_out.is_some() {
                part.no_way_out = no_way_out.as_deref();
            }
        }
    }
    parts
}

/// An exchange: which side had the edge, what each of the side's units did
/// and what came of it.
fn exchange(contact: ContactId, number: u32, outcome: SideOutcome, parts: &[Part<'_>]) -> String {
    let edge = match outcome {
        SideOutcome::WonClear => "your side had a clear edge",
        SideOutcome::WonNarrow => "your side had a narrow edge",
        SideOutcome::Equal => "neither side had the edge",
        SideOutcome::LostNarrow => "the enemy had a narrow edge",
        SideOutcome::LostClear => "the enemy had a clear edge",
    };
    let mut text = format!("Contact {contact}, exchange {number}: {edge}.");
    // Units that did the same, and that the same came of, share the words.
    let mut groups: Vec<(&Part<'_>, Vec<String>)> = Vec::new();
    for part in parts {
        match groups.iter_mut().find(|(first, _)| part.like(first)) {
            Some((_, units)) => units.push(part.unit.to_string()),
            None => groups.push((part, vec![part.unit.to_string()])),
        }
    }
    for (part, units) in groups {
        let did = fared(part.response, part.by, &part.came, units.len() > 1);
        text += &format!(" {} {did}.", names(&units));
        if let Some(why) = part.no_way_out {
            text += &format!(" {}.", capitalized(why));
        }
    }
    text
}

/// What a unit did in an exchange and what came of it, in words that
/// follow its name, such as `withdrew under pressure: now shaken`. With
/// `many`, they follow the names of several units.
pub(super) fn fared(response: Response, by: ChosenBy, came: &[Came], many: bool) -> String {
    let (was, it, its) = if many {
        ("were", "they", "their")
    } else {
        ("was", "it", "its")
    };
    let mut text = match by {
        ChosenBy::Instruction => String::new(),
        ChosenBy::Limit => format!("{was} worn down to {its} limit, so {it} "),
        ChosenBy::Default => format!("had no instruction, so {it} "),
        ChosenBy::Broken => format!("{was} broken, so {it} "),
        ChosenBy::TooWorn => format!("{was} too worn to attack, so {it} "),
        ChosenBy::Unarmed => format!("had no weapons, so {it} "),
    };

    // What it did, by what it was to do and how that ended.
    let did = match response {
        Response::Hold => "held".to_string(),
        Response::Probe => "probed".to_string(),
        Response::Attack => "attacked".to_string(),
        Response::Prepare => "dug in".to_string(),
        // On its own in a contact, a reserve holds.
        Response::Reserve if came.is_empty() => "stayed in reserve".to_string(),
        Response::Reserve => "held".to_string(),
        Response::Commit => format!("{was} committed"),
        Response::Withdraw => "tried to withdraw".to_string(),
    };
    let end = came.iter().find(|c| {
        !matches!(
            c,
            Came::Losses { .. }
                | Came::Shaken
                | Came::Delay { .. }
                | Came::NoDelay
                | Came::DugIn { .. }
        )
    });
    text += &match end {
        Some(Came::Withdrew { pressed: false }) => "withdrew".to_string(),
        Some(Came::Withdrew { pressed: true }) => "withdrew under pressure".to_string(),
        Some(Came::HeldFast { .. }) => format!("{did}, but couldn't break away"),
        Some(Came::NoWayOut) => format!("{did}, but found no safe way out"),
        Some(Came::GaveGround) if response.presses() => format!("{did}, but had to give ground"),
        Some(Came::GaveGround) => "gave ground".to_string(),
        Some(Came::NoGround { .. }) if response.presses() => {
            format!("{did}, but had to give ground and had nowhere safe to go")
        }
        Some(Came::NoGround { .. }) => "had to give ground, but had nowhere safe to go".to_string(),
        Some(Came::BeatenOff) => format!("{did}, but {was} beaten off"),
        Some(Came::Learned) => format!("{did} and pinpointed the enemy"),
        _ => did,
    };

    // How it stands after that.
    let mut now = Vec::new();
    let steps: Vec<(Strength, Strength)> = came
        .iter()
        .filter_map(|c| match c {
            Came::Losses { from, to }
            | Came::HeldFast { from, to }
            | Came::NoGround { from, to } => Some((*from, *to)),
            _ => None,
        })
        .collect();
    if let (Some((from, _)), Some((_, to))) = (steps.first(), steps.last()) {
        if from == to {
            now.push(format!("still {}", to.label()));
        } else {
            text += match end {
                Some(Came::GaveGround | Came::BeatenOff) => " with losses",
                _ => ", and took losses",
            };
            now.push(format!("now {}", to.label()));
        }
    }
    if came.contains(&Came::Shaken) {
        now.push(match now.as_slice() {
            [worn] if worn.starts_with("now") => "shaken".to_string(),
            _ => "now shaken".to_string(),
        });
    }
    if !now.is_empty() {
        text += &format!(": {}", now.join(" and "));
    }

    let mut also = Vec::new();
    if let Some(position) = came.iter().rev().find_map(|c| match c {
        Came::DugIn { position } => Some(position.label()),
        _ => None,
    }) {
        also.push(if many {
            format!("their positions are now {position}")
        } else {
            format!("its position is now {position}")
        });
    }
    let late: u32 = came
        .iter()
        .map(|c| match c {
            Came::Delay { minutes } => *minutes,
            _ => 0,
        })
        .sum();
    if late > 0 {
        let start = if many { "orders start" } else { "order starts" };
        also.push(format!("{its} next {start} {late} minutes later"));
    }
    if let Some((last, rest)) = also.split_last() {
        for part in rest {
            text += &format!(", {part}");
        }
        text += &format!(", and {last}");
    }
    text
}

/// How the day went for a side, in a few words.
pub(super) fn result(outcome: Outcome, side: Side) -> &'static str {
    match outcome {
        Outcome::Win(winner) if winner == side => "Your side won",
        Outcome::Win(_) => "The enemy won",
        Outcome::Draw(_) => "A draw",
        Outcome::NoWin => "Neither side won",
    }
}

/// Why the day went as it did (C2, C3), for a side.
pub(super) fn result_because(
    outcome: Outcome,
    unable: Option<Side>,
    tally: &Tally,
    decided_by: Option<Tier>,
    side: Side,
) -> String {
    let primaries = tally.total[0];
    match outcome {
        Outcome::Win(winner) => match unable {
            Some(out) => format!(
                "{} can no longer field a force: all its units that can hold ground are broken or off the map. {} holds every primary objective, so it won at once.",
                capitalized(who(out, side)),
                capitalized(who(winner, side))
            ),
            None => "It holds every primary objective, and none is contested.".to_string(),
        },
        Outcome::Draw(stronger) => {
            let contested = tally.contested[0];
            let mut text = format!(
                "{contested} of the {primaries} primary objectives {} contested.",
                if contested == 1 { "is" } else { "are" }
            );
            text += &match (stronger, decided_by) {
                (Some(stronger), Some(tier)) => format!(
                    " {} has the stronger position, holding {}. That is not a win.",
                    capitalized(who(stronger, side)),
                    match tier {
                        Tier::Primary => "more primary objectives",
                        Tier::Secondary => {
                            "as many primary objectives and more secondary ones"
                        }
                        _ => "as many primary and secondary objectives and more tertiary ones",
                    }
                ),
                _ => " Neither side has the stronger position: both hold as many objectives of every tier."
                    .to_string(),
            };
            text
        }
        Outcome::NoWin => format!("It takes all {primaries} primary objectives to win."),
    }
}

/// How many objectives each side holds, and how many are contested.
fn held(tally: &Tally, side: Side) -> String {
    let mut text = format!(
        "Your side holds {} objectives, and the enemy {}.",
        by_tier(&tally.of(side)),
        by_tier(&tally.of(side.other()))
    );
    if tally.contested.iter().any(|n| *n > 0) {
        text += &format!(" Contested among them: {}.", by_tier(&tally.contested));
    }
    text
}

/// The secondary conditions (C4), a sentence for each that has something
/// to say, or one that says none was met. `evacuation` is as in
/// [`Event::SecondaryConditions`].
pub(super) fn conditions(
    preservation: Option<&Preservation>,
    evacuation: &[(Side, usize)],
    side: Side,
) -> Vec<String> {
    let mut told = Vec::new();
    if let Some(p) = preservation {
        told.push(format!(
            "{} kept {}% of its strength and {} {}%: it won{}.",
            capitalized(who(p.side, side)),
            p.kept.pct(),
            who(p.side.other(), side),
            p.other_kept.pct(),
            if p.achieved {
                " and preserved its force"
            } else {
                ", but did not preserve its force"
            }
        ));
    }
    for (out, units) in evacuation {
        told.push(format!(
            "{} got {} off the map: it evacuated its force.",
            capitalized(who(*out, side)),
            if *units == 1 {
                "its only unbroken unit".to_string()
            } else {
                format!("all {units} of its unbroken units")
            }
        ));
    }
    if told.is_empty() {
        told.push("Neither side met a secondary condition.".to_string());
    }
    told
}

/// A side as another reads of it.
fn who(of: Side, side: Side) -> &'static str {
    if of == side { "your side" } else { "the enemy" }
}

/// Where a report puts an enemy unit: the larger its square, the looser
/// the word.
fn place(grid: &str) -> String {
    let digits = grid.chars().rev().take_while(char::is_ascii_digit).count();
    let word = match digits {
        0..=2 => "around",
        3 => "near",
        _ => "at",
    };
    format!("{word} {grid}")
}

/// Names as people list them: `N1`, `N1 and N2`, `N1, N2 and N3`.
fn names(names: &[String]) -> String {
    match names.split_last() {
        None => String::new(),
        Some((last, [])) => last.clone(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
    }
}

/// What an order replaces, after a sentence that says the order.
fn in_place(replaces: &Option<String>) -> &'static str {
    if replaces.is_some() {
        " This takes the place of its last order."
    } else {
        ""
    }
}

/// A text with its times as people say them on day `today`: `D1 08:34`
/// becomes `08:34`, or `08:34 on day 1` on another day.
fn times(text: &str, today: u32) -> String {
    let mut said = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(d) = rest.find('D') {
        let (before, from) = rest.split_at(d);
        said += before;
        let mut taken = 1;
        if !said.ends_with(char::is_alphanumeric)
            && let Some((day, clock)) = leading_time(from)
        {
            taken = from.find(' ').map_or(0, |space| space + 1) + clock.len();
            said += clock;
            if day != today {
                said += &format!(" on day {day}");
            }
        } else {
            said.push('D');
        }
        rest = &from[taken..];
    }
    said + rest
}

/// The day and the clock of a time that a text starts with, such as `D1
/// 08:34:02`.
fn leading_time(text: &str) -> Option<(u32, &str)> {
    let (day, after) = text.strip_prefix('D')?.split_once(' ')?;
    let day = day.parse().ok()?;
    let end = after
        .find(|c: char| !c.is_ascii_digit() && c != ':')
        .unwrap_or(after.len());
    let clock = after[..end].trim_end_matches(':');
    clock::parse(clock).is_ok().then_some((day, clock))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::Relationship;
    use crate::events::Visibility;
    use crate::field::World;
    use crate::field::control::Kept;
    use crate::field::log::{Observed, SeenBy};
    use crate::field::scenario::{ActionKind, OnContactText, OrderText};
    use crate::field::testmap::{grid, m, stats, unit, valley_scenario};
    use crate::units::Preparation;

    fn entry(at: &str, to: Visibility, event: Event) -> Entry {
        let at = clock::parse(at).expect("a time");
        Entry {
            seq: 0,
            at,
            time: clock::format(at),
            to,
            text: event.describe(),
            event,
        }
    }

    fn chosen(side: Side, unit: &str, response: Response, by: ChosenBy) -> Entry {
        let event = Event::ResponseChosen {
            contact: 4,
            unit: unit.into(),
            response,
            source: "standing instruction".into(),
            by,
        };
        entry("08:20", Visibility::Side(side), event)
    }

    fn consequence(side: Side, unit: &str, came: Came, no_way_out: Option<&str>) -> Entry {
        let event = Event::Consequence {
            contact: 4,
            unit: unit.into(),
            effect: "loses one strength step".into(),
            came,
            no_way_out: no_way_out.map(str::to_string),
        };
        entry("08:20", Visibility::Side(side), event)
    }

    /// What each entry of a log says to a side.
    fn all_words(log: &[Entry], side: Side) -> Vec<Option<String>> {
        (0..log.len()).map(|i| words(log, i, side)).collect()
    }

    #[test]
    fn an_exchange_tells_what_each_unit_of_the_side_did_and_what_came_of_it() {
        use Side::{Nato, Russia};
        let worn = Came::NoGround {
            from: Strength::Fresh,
            to: Strength::Pressured,
        };
        let log = [
            chosen(Nato, "N1", Response::Hold, ChosenBy::Instruction),
            chosen(Nato, "N2", Response::Withdraw, ChosenBy::Limit),
            chosen(Nato, "N3", Response::Hold, ChosenBy::Instruction),
            chosen(Nato, "N4", Response::Hold, ChosenBy::Default),
            chosen(Russia, "R1", Response::Attack, ChosenBy::Instruction),
            entry(
                "08:20",
                Visibility::Public,
                Event::ExchangeRolled {
                    contact: 4,
                    number: 2,
                    nato_roll: 3,
                    russia_roll: 5,
                    relationship: Relationship::NarrowEdge(Russia),
                },
            ),
            consequence(Nato, "N1", Came::Shaken, None),
            consequence(
                Nato,
                "N2",
                Came::NoWayOut,
                Some("every way out leads nearer enemy 1"),
            ),
            consequence(Nato, "N3", Came::Shaken, None),
            consequence(
                Nato,
                "N4",
                worn,
                Some("every way out is closed by the ground"),
            ),
            consequence(Russia, "R1", Came::Learned, None),
        ];
        // Units that did the same and fared alike share a sentence. Why a
        // unit found no way out follows what it did.
        let mut nato = vec![None; log.len()];
        nato[5] = Some(
            "Contact 4, exchange 2: the enemy had a narrow edge. N1 and N3 held: now shaken. \
             N2 was worn down to its limit, so it tried to withdraw, but found no safe way out. \
             Every way out leads nearer enemy 1. N4 had no instruction, so it had to give ground, \
             but had nowhere safe to go, and took losses: now pressured. Every way out is closed \
             by the ground."
                .to_string(),
        );
        assert_eq!(all_words(&log, Nato), nato);
        let mut russia = vec![None; log.len()];
        russia[5] = Some(
            "Contact 4, exchange 2: your side had a narrow edge. R1 attacked and pinpointed the \
             enemy."
                .to_string(),
        );
        assert_eq!(all_words(&log, Russia), russia);
    }

    #[test]
    fn what_a_unit_did_and_what_came_of_it_make_one_sentence() {
        use ChosenBy::{Broken, Default, Instruction, Limit, TooWorn, Unarmed};
        use Response::{Attack, Commit, Hold, Prepare, Probe, Reserve, Withdraw};
        let (from, to) = (Strength::Fresh, Strength::Pressured);
        let losses = Came::Losses { from, to };
        let late = Came::Delay { minutes: 15 };
        let dug_in = Came::DugIn {
            position: Preparation::Ready,
        };
        for (response, by, came, many, expected) in [
            (Hold, Instruction, vec![], false, "held"),
            (
                Hold,
                Instruction,
                vec![Came::Learned],
                true,
                "held and pinpointed the enemy",
            ),
            (Hold, Instruction, vec![Came::NoDelay], false, "held"),
            (
                Hold,
                Unarmed,
                vec![late],
                false,
                "had no weapons, so it held, and its next order starts 15 minutes later",
            ),
            (
                Hold,
                TooWorn,
                vec![Came::Shaken],
                false,
                "was too worn to attack, so it held: now shaken",
            ),
            (
                Hold,
                Default,
                vec![Came::GaveGround, losses],
                false,
                "had no instruction, so it gave ground with losses: now pressured",
            ),
            (
                Hold,
                Instruction,
                vec![
                    Came::NoGround { from, to },
                    Came::Losses {
                        from: to,
                        to: Strength::Depleted,
                    },
                ],
                false,
                "had to give ground, but had nowhere safe to go, and took losses: now depleted",
            ),
            (
                Prepare,
                Instruction,
                vec![Came::Learned, dug_in],
                false,
                "dug in and pinpointed the enemy, and its position is now ready",
            ),
            (
                Prepare,
                Instruction,
                vec![late, dug_in],
                true,
                "dug in, their positions are now ready, and their next orders start 15 minutes later",
            ),
            (Reserve, Instruction, vec![], false, "stayed in reserve"),
            (
                Reserve,
                Instruction,
                vec![Came::Shaken],
                false,
                "held: now shaken",
            ),
            (
                Probe,
                Instruction,
                vec![late],
                false,
                "probed, and its next order starts 15 minutes later",
            ),
            (
                Probe,
                Instruction,
                vec![Came::Shaken, Came::GaveGround],
                false,
                "probed, but had to give ground: now shaken",
            ),
            (
                Attack,
                Instruction,
                vec![losses, Came::Shaken, Came::BeatenOff],
                false,
                "attacked, but was beaten off with losses: now pressured and shaken",
            ),
            (
                Attack,
                Instruction,
                vec![losses, Came::Shaken, Came::BeatenOff],
                true,
                "attacked, but were beaten off with losses: now pressured and shaken",
            ),
            (
                Attack,
                Instruction,
                vec![losses, late, Came::GaveGround],
                false,
                "attacked, but had to give ground with losses: now pressured, and its next order starts 15 minutes later",
            ),
            (
                Commit,
                Instruction,
                vec![
                    losses,
                    Came::Shaken,
                    Came::NoGround {
                        from: to,
                        to: Strength::Depleted,
                    },
                ],
                false,
                "was committed, but had to give ground and had nowhere safe to go, and took losses: now depleted and shaken",
            ),
            (
                Withdraw,
                Instruction,
                vec![Came::Withdrew { pressed: false }],
                false,
                "withdrew",
            ),
            (
                Withdraw,
                Limit,
                vec![Came::Withdrew { pressed: true }, Came::Shaken],
                true,
                "were worn down to their limit, so they withdrew under pressure: now shaken",
            ),
            (
                Withdraw,
                Broken,
                vec![Came::HeldFast {
                    from: Strength::Broken,
                    to: Strength::Broken,
                }],
                false,
                "was broken, so it tried to withdraw, but couldn't break away: still broken",
            ),
            (
                Withdraw,
                Instruction,
                vec![Came::HeldFast { from, to }],
                false,
                "tried to withdraw, but couldn't break away, and took losses: now pressured",
            ),
            (
                Withdraw,
                Instruction,
                vec![Came::NoWayOut],
                false,
                "tried to withdraw, but found no safe way out",
            ),
        ] {
            assert_eq!(
                fared(response, by, &came, many),
                expected,
                "{response:?} {came:?}"
            );
        }
    }

    #[test]
    fn a_report_says_who_saw_what_and_how_sure_it_is() {
        let report = |label: &str, at: &str, confidence, seen_by: Option<SeenBy>| Event::Report {
            label: label.into(),
            at: at.into(),
            confidence,
            moving: true,
            source: "contact 2".into(),
            seen_by,
            stale_after: "D1 09:00".into(),
        };
        let by = |away: &str| {
            Some(SeenBy {
                unit: "N1".into(),
                away: away.into(),
            })
        };
        let side = Side::Nato;
        for (event, expected) in [
            (
                report(
                    "enemy 1",
                    "FE 5462 9371",
                    Sight::Confirmed,
                    by("70 m to the east"),
                ),
                "N1 sees enemy 1 at FE 5462 9371, 70 m to the east, moving (confirmed).",
            ),
            (
                report(
                    "enemy 1",
                    "FE 546 937",
                    Sight::Reported,
                    by("1.2 km to the east"),
                ),
                "N1 sees enemy 1 near FE 546 937, 1.2 km to the east, moving (reported).",
            ),
            (
                report(
                    "enemy 1",
                    "FE 54 93",
                    Sight::Suspected,
                    by("2 km to the east"),
                ),
                "N1 suspects enemy 1 around FE 54 93, 2 km to the east, moving.",
            ),
            (
                report("enemy 1", "FE 54 93", Sight::Suspected, None),
                "Contact 2: enemy 1 is around FE 54 93, moving (suspected).",
            ),
        ] {
            let log = [entry("08:20", Visibility::Side(side), event)];
            assert_eq!(words(&log, 0, side).as_deref(), Some(expected));
            // It is for the side alone.
            assert_eq!(words(&log, 0, side.other()), None);
        }

        // The same again at the same moment has nothing to add. At
        // another place, or a moment later, it has.
        let seen = |at: &str, place: &str, seen_by| {
            let event = report("enemy 1", place, Sight::Confirmed, seen_by);
            entry(at, Visibility::Side(side), event)
        };
        let log = [
            seen("08:20", "FE 5462 9371", by("70 m to the east")),
            seen("08:20", "FE 5462 9371", None),
            seen("08:20", "FE 5463 9371", None),
            seen("08:20:10", "FE 5463 9371", None),
        ];
        let told: Vec<bool> = all_words(&log, side).iter().map(Option::is_some).collect();
        assert_eq!(told, [true, false, true, true]);
    }

    #[test]
    fn a_contact_report_says_who_is_in_it_and_when_they_act() {
        let report = |units: &[&str], immediate, awaiting: &[&str]| Event::ContactReport {
            contact: 1,
            own_units: Vec::new(),
            units: units.iter().map(|u| u.to_string()).collect(),
            observed: Vec::new(),
            enemies: vec![
                Observed {
                    label: "enemy 1".into(),
                    at: "FE 5462 9371".into(),
                    confidence: Sight::Confirmed,
                },
                Observed {
                    label: "enemy 2".into(),
                    at: "FE 54 93".into(),
                    confidence: Sight::Suspected,
                },
            ],
            next_exchange: "D1 08:20:50".into(),
            immediate,
            awaiting: awaiting.iter().map(|u| u.to_string()).collect(),
        };
        for (event, expected) in [
            (
                report(&["N1"], true, &[]),
                "Contact 1: N1 is in contact with enemy 1 at FE 5462 9371 (confirmed) and enemy 2 around FE 54 93 (suspected). It acts on its instruction at once.",
            ),
            (
                report(&["N1", "N2"], false, &[]),
                "Contact 1: N1 and N2 are in contact with enemy 1 at FE 5462 9371 (confirmed) and enemy 2 around FE 54 93 (suspected). They act on their instructions at 08:20:50.",
            ),
            (
                report(&["N1", "N2", "N3"], false, &["N1", "N3"]),
                "Contact 1: N1, N2 and N3 are in contact with enemy 1 at FE 5462 9371 (confirmed) and enemy 2 around FE 54 93 (suspected). N1 and N3 need an instruction by 08:20:50.",
            ),
            (
                report(&["N1"], true, &["N1"]),
                "Contact 1: N1 is in contact with enemy 1 at FE 5462 9371 (confirmed) and enemy 2 around FE 54 93 (suspected). N1 had no instruction for it.",
            ),
        ] {
            let log = [entry("08:20", Visibility::Side(Side::Nato), event)];
            assert_eq!(words(&log, 0, Side::Nato).as_deref(), Some(expected));
        }
    }

    #[test]
    fn times_are_said_for_the_day_they_are_read_on() {
        for (text, today, expected) in [
            ("there at D1 08:34:02.", 1, "there at 08:34:02."),
            ("there at D1 08:34.", 2, "there at 08:34 on day 1."),
            (
                "until D2 06:42, or D1 22:00",
                1,
                "until 06:42 on day 2, or 22:00",
            ),
            ("from D12 06:00: dark", 11, "from 06:00 on day 12: dark"),
            // Not times.
            (
                "Bridge on DK16, at D 08:00",
                1,
                "Bridge on DK16, at D 08:00",
            ),
            ("D1 is held; D2", 1, "D1 is held; D2"),
            ("AD1 08:00, D1 99:00", 1, "AD1 08:00, D1 99:00"),
            ("Dąbrówka, Dworcowa D", 1, "Dąbrówka, Dworcowa D"),
        ] {
            assert_eq!(times(text, today), expected, "{text}");
        }
    }

    #[test]
    fn the_result_is_told_from_the_sides_own_point_of_view() {
        use Side::{Nato, Russia};
        let tally = Tally {
            nato: [2, 1, 0],
            russia: [0, 1, 2],
            contested: [0, 0, 1],
            total: [2, 2, 2],
        };
        let told = |outcome, unable, decided_by, side| {
            let event = Event::DayResult {
                outcome,
                unable,
                tally,
                decided_by,
            };
            words(&[entry("22:00", Visibility::Public, event)], 0, side).expect("public")
        };
        let nato = "Your side holds 2 primary, 1 secondary and 0 tertiary objectives, and the enemy 0 primary, 1 secondary and 2 tertiary. Contested among them: 0 primary, 0 secondary and 1 tertiary.";
        let russia = "Your side holds 0 primary, 1 secondary and 2 tertiary objectives, and the enemy 2 primary, 1 secondary and 0 tertiary. Contested among them: 0 primary, 0 secondary and 1 tertiary.";
        let every = "It holds every primary objective, and none is contested.";
        let won = Outcome::Win(Nato);
        assert_eq!(
            told(won, None, None, Nato),
            format!("Your side won. {every} {nato}")
        );
        assert_eq!(
            told(won, None, None, Russia),
            format!("The enemy won. {every} {russia}")
        );
        assert_eq!(
            told(won, Some(Russia), None, Nato),
            format!(
                "Your side won. The enemy can no longer field a force: all its units that can hold ground are broken or off the map. Your side holds every primary objective, so it won at once. {nato}"
            )
        );
        assert_eq!(
            told(won, Some(Russia), None, Russia),
            format!(
                "The enemy won. Your side can no longer field a force: all its units that can hold ground are broken or off the map. The enemy holds every primary objective, so it won at once. {russia}"
            )
        );
        assert_eq!(
            told(Outcome::NoWin, None, None, Nato),
            format!("Neither side won. It takes all 2 primary objectives to win. {nato}")
        );

        let drawn = Tally {
            contested: [1, 0, 0],
            ..tally
        };
        for (stronger, tier, side, expected) in [
            (
                Some(Nato),
                Some(Tier::Primary),
                Nato,
                "1 of the 2 primary objectives is contested. Your side has the stronger position, holding more primary objectives. That is not a win.",
            ),
            (
                Some(Nato),
                Some(Tier::Secondary),
                Russia,
                "1 of the 2 primary objectives is contested. The enemy has the stronger position, holding as many primary objectives and more secondary ones. That is not a win.",
            ),
            (
                None,
                None,
                Russia,
                "1 of the 2 primary objectives is contested. Neither side has the stronger position: both hold as many objectives of every tier.",
            ),
        ] {
            assert_eq!(
                result_because(Outcome::Draw(stronger), None, &drawn, tier, side),
                expected
            );
        }
    }

    #[test]
    fn the_secondary_conditions_are_told_only_when_they_say_something() {
        use Side::{Nato, Russia};
        let kept = |achieved| Preservation {
            side: Nato,
            kept: Kept { points: 20, of: 27 },
            other_kept: Kept { points: 17, of: 30 },
            achieved,
        };
        for (preservation, evacuation, side, expected) in [
            (
                Some(kept(true)),
                vec![],
                Nato,
                vec![
                    "Your side kept 74% of its strength and the enemy 57%: it won and preserved its force.",
                ],
            ),
            (
                Some(kept(false)),
                vec![(Russia, 3)],
                Russia,
                vec![
                    "The enemy kept 74% of its strength and your side 57%: it won, but did not preserve its force.",
                    "Your side got all 3 of its unbroken units off the map: it evacuated its force.",
                ],
            ),
            (
                None,
                vec![(Russia, 1)],
                Nato,
                vec!["The enemy got its only unbroken unit off the map: it evacuated its force."],
            ),
            (
                None,
                vec![],
                Nato,
                vec!["Neither side met a secondary condition."],
            ),
        ] {
            assert_eq!(
                conditions(preservation.as_ref(), &evacuation, side),
                expected
            );
        }
    }

    /// The valley with N1 and R1 in the open, 390 m apart, run to its end.
    /// R1 comes at N1 from the north, to attack. N1 has no instruction.
    fn fight() -> World {
        let mut world = World::from_scenario(
            valley_scenario(
                &format!(
                    "{}{}",
                    unit("N1", "nato", "infantry", m(60.0, 100.0)),
                    unit("R1", "russia", "infantry", m(60.0, 490.0)),
                ),
                true,
                stats(),
            )
            .expect("the scenario loads"),
        );
        let mut order = OrderText::new("R1", ActionKind::Move);
        order.to = Some(grid(m(60.0, 120.0)));
        order.on_contact = Some(OnContactText {
            response: Response::Attack,
            withdraw_at: None,
            withdraw_to: None,
        });
        world.give(Side::Russia, order).expect("taken");
        world.run();
        world
    }

    #[test]
    fn a_side_reads_of_its_own_fight_and_not_of_the_enemys_orders_or_the_dice() {
        let world = fight();
        let log = world.events();
        for side in Side::BOTH {
            let (own, other) = match side {
                Side::Nato => ("N1", "R1"),
                Side::Russia => ("R1", "N1"),
            };
            let mut exchanges = 0;
            for (i, e) in log.iter().enumerate() {
                let Some(text) = words(log, i, side) else {
                    // Another entry tells it, or it isn't for the side.
                    assert!(
                        !e.to.shown_to(side)
                            || matches!(
                                e.event,
                                Event::ResponseChosen { .. }
                                    | Event::Consequence { .. }
                                    | Event::Report { .. }
                            ),
                        "{}",
                        e.text
                    );
                    continue;
                };
                assert!(e.to.shown_to(side), "{text}");
                assert!(!text.contains(other), "{text}");
                for term in ["rolled", "Order ", "D1 ", "J5", "standing instruction"] {
                    assert!(!text.contains(term), "{text}");
                }
                if matches!(e.event, Event::ExchangeRolled { .. }) {
                    exchanges += 1;
                    assert!(text.contains(&format!(" {own} ")), "{text}");
                }
            }
            assert!(exchanges > 0);
        }
    }
}
