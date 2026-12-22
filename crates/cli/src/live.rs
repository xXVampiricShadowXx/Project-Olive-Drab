// SPDX-License-Identifier: AGPL-3.0-or-later
//! Worlds that run live, a world second to each real second:
//! `olive-drab world new`, `world run` and `world show`.
//!
//! A world is a folder ([`olive_drab_server::folder`]): `world.toml`
//! names its scenario, when its clock began and its speed, and
//! `orders.jsonl` is its journal, every order given while it ran and
//! checks on its history. The journal is the save: to resume, the world
//! plays its scenario again with the journal's orders, then catches up to
//! the real time, since a world never pauses while nothing runs it.
//!
//! `world run` runs a world in one window, for whoever sits at it, with
//! orders typed for either side. `world serve` ([`crate::host`]) runs it
//! for players who join over the network, each in a seat on one side.

use std::collections::BTreeSet;
use std::io::{self, BufRead, Write};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::time::Duration;

use olive_drab_server::folder::{
    self, NewWorld, Saved, next_check_after, parse_utc, readable_utc, real_now,
};
use olive_drab_sim::clock;
use olive_drab_sim::field::World;
use olive_drab_sim::field::journal::Line;
use olive_drab_sim::field::route::duration;
use olive_drab_sim::field::scenario::{ActionKind, AfterContact, OnContactText, OrderText};
use olive_drab_sim::orders::Response;
use olive_drab_sim::units::Side;
use serde::Deserialize;

use crate::{Failure, RunArgs, field};

/// How long a running world waits for a typed line before it moves on.
const TICK: Duration = Duration::from_millis(200);

/// What `world new` asks for.
#[derive(Debug, PartialEq)]
pub struct NewArgs {
    pub scenario: PathBuf,
    pub folder: PathBuf,
    /// World seconds to each real second.
    pub speed: u32,
    pub begins: Begins,
    /// The sides whose scripted orders the world plays: `None` for every
    /// side's.
    pub scripted: Option<Vec<Side>>,
}

/// When a new world begins: when its scenario's start time comes.
#[derive(Debug, PartialEq)]
pub enum Begins {
    /// As it is made.
    Now,
    /// At a moment, as RFC 3339 text.
    At(String),
    /// Once its host types `begin`.
    OnceToldTo,
}

/// What `world run` and `world show` ask for.
#[derive(Debug, PartialEq)]
pub struct WorldArgs {
    pub folder: PathBuf,
    pub side: Option<Side>,
    /// Carry on with a journal whose history changed.
    pub accept_changes: bool,
    /// For `show`: also write the shown log as JSON Lines.
    pub json: Option<PathBuf>,
    /// For `show`: also write a replay of the world so far.
    pub replay: Option<PathBuf>,
}

/// `world new`: makes a world's folder.
pub fn new(args: &NewArgs, out: &mut impl Write) -> Result<(), Failure> {
    let began = match &args.begins {
        Begins::Now => Some(real_now().floor() as i64),
        Begins::At(text) => {
            Some(parse_utc(text).map_err(|e| Failure::Other(format!("--begins: {e}")))?)
        }
        Begins::OnceToldTo => None,
    };
    let scenario = folder::make(&NewWorld {
        scenario: &args.scenario,
        folder: &args.folder,
        speed: args.speed,
        began,
        scripted: args.scripted.clone(),
    })?;
    let lasts = folder::lasts_s(&scenario, args.speed);
    writeln!(
        out,
        "World made in {}: {}, on the {} map.",
        args.folder.display(),
        scenario.name,
        scenario.terrain.manifest.name
    )?;
    let pace = if args.speed == 1 {
        "a second each second".to_string()
    } else {
        format!("{} seconds each second", args.speed)
    };
    let (start, end) = (clock::format(scenario.start), clock::format(scenario.end));
    match began {
        Some(began) => writeln!(
            out,
            "Its clock reads {start} at {} and runs {pace} to {end}, at {}.",
            readable_utc(began),
            readable_utc(began + lasts)
        )?,
        None => writeln!(
            out,
            "Its clock waits at {start} until you type begin where it is run or served. Then it runs {pace} to {end}: {} of real time.",
            duration(lasts as f64)
        )?,
    }
    match args.scripted.as_deref() {
        None => {}
        Some([]) => writeln!(
            out,
            "It plays none of the scenario's scripted orders: its players give them all."
        )?,
        Some(sides) => {
            let sides: Vec<String> = sides.iter().map(|s| s.to_string()).collect();
            writeln!(
                out,
                "It plays only {}'s scripted orders.",
                sides.join(" and ")
            )?;
        }
    }
    writeln!(
        out,
        "Run it with: olive-drab world run {}",
        args.folder.display()
    )?;
    Ok(())
}

/// Opens a world and catches it up to the real moment `real`: plays its
/// journal again, then moves its clock on. Says what that took. With
/// `write`, it also tidies the journal where it needs it.
pub fn open_and_catch_up(
    args: &WorldArgs,
    real: f64,
    write: bool,
    out: &mut impl Write,
) -> Result<(Saved, World), Failure> {
    let caught = folder::catch_up(&args.folder, args.accept_changes, real, write)?;
    for note in &caught.notes {
        writeln!(out, "{note}")?;
    }
    Ok((caught.saved, caught.world))
}

/// `world show`: catches the world up to now, and prints its log, its
/// units and its objectives, as `run` does for a scenario. It writes
/// nothing into the world's folder.
pub fn show(args: &WorldArgs, out: &mut impl Write) -> Result<(), Failure> {
    let (saved, world) = open_and_catch_up(args, real_now(), false, out)?;
    warn_if_stuck(&world, &mut BTreeSet::new(), out)?;
    writeln!(out)?;
    let run = RunArgs {
        scenario: saved.scenario_path().to_path_buf(),
        seed: None,
        side: args.side,
        json: args.json.clone(),
        replay: args.replay.clone(),
    };
    field::report(&world, &run, out)
}

/// `world run`: catches the world up, then runs it live at its speed,
/// taking orders typed one a line, until the world ends or `quit`.
pub fn run(args: &WorldArgs, out: &mut impl Write) -> Result<(), Failure> {
    // Before anything is read or written: another program may be running
    // the world now.
    let _lock = folder::lock(&args.folder)?;
    let (mut saved, mut world) = open_and_catch_up(args, real_now(), true, out)?;
    let (tx, input) = mpsc::channel();
    std::thread::spawn(move || {
        for line in io::stdin().lock().lines() {
            let Ok(line) = line else { break };
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    session(
        &mut saved, &mut world, args.side, &real_now, &input, TICK, out,
    )
}

/// A live session: moves the world on with the real clock, prints what
/// the side may see as it happens, and takes orders from `input`. Every
/// order taken goes into the journal at once; a check goes in every
/// [`folder::CHECK_EVERY_S`] world seconds, and when the session ends. When the
/// input closes, the world runs on without orders until it ends. A world
/// that has not begun takes orders at its start until `begin`. The caller
/// holds the world's lock.
fn session(
    saved: &mut Saved,
    world: &mut World,
    side: Option<Side>,
    real: &dyn Fn() -> f64,
    input: &Receiver<String>,
    tick: Duration,
    out: &mut impl Write,
) -> Result<(), Failure> {
    let mut journal = saved.journal()?;
    // Everything due by now happens first: a check is always on the world
    // as it stands once a moment is over, as when it is played again.
    let now = real();
    world.advance_to(saved.world_time(world.scenario(), now));
    // What happened since the world last ran: everything after the
    // journal's last line, or everything, for a world never run.
    let mut shown = match saved.last_written() {
        Some(t) => world
            .events()
            .iter()
            .position(|e| e.at > t)
            .unwrap_or(world.events().len()),
        None => 0,
    };
    if shown < world.events().len() {
        writeln!(out)?;
        print_new(world, side, &mut shown, out)?;
    }
    journal.check(world)?;
    let mut stuck = BTreeSet::new();
    warn_if_stuck(world, &mut stuck, out)?;
    writeln!(out)?;
    if world.has_ended() {
        writeln!(out, "The world has ended.")?;
        return Ok(());
    }
    let runs = match saved.began() {
        Some(began) if began as f64 <= now => "The world runs.".to_string(),
        Some(began) => format!(
            "The world waits at {}: it begins at {}. Type begin to begin it now.",
            clock::format(world.now()),
            readable_utc(began)
        ),
        None => format!(
            "The world waits at {}. Type begin to start its clock.",
            clock::format(world.now())
        ),
    };
    writeln!(
        out,
        "{runs} Type an order, such as `nato N1 move FE 5371 9758`, or help."
    )?;
    let mut next_check = next_check_after(world.now());
    let mut open = true;
    loop {
        world.advance_to(saved.world_time(world.scenario(), real()));
        print_new(world, side, &mut shown, out)?;
        if world.has_ended() {
            journal.check(world)?;
            writeln!(out, "The world has ended.")?;
            out.flush()?;
            return Ok(());
        }
        if world.now() >= next_check {
            journal.check(world)?;
            warn_if_stuck(world, &mut stuck, out)?;
            next_check = next_check_after(world.now());
        }
        out.flush()?;
        let line = if open {
            match input.recv_timeout(tick) {
                Ok(line) => line,
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) if saved.began().is_none() => {
                    journal.check(world)?;
                    writeln!(
                        out,
                        "No more input, so nobody can begin the world here. Everything is saved: `world run` opens it again."
                    )?;
                    out.flush()?;
                    return Ok(());
                }
                Err(RecvTimeoutError::Disconnected) => {
                    open = false;
                    writeln!(
                        out,
                        "No more input: the world runs on without orders until it ends."
                    )?;
                    continue;
                }
            }
        } else {
            std::thread::sleep(tick);
            continue;
        };
        // The line counts from the moment it came.
        world.advance_to(saved.world_time(world.scenario(), real()));
        print_new(world, side, &mut shown, out)?;
        match parse_command(&line) {
            Ok(Command::Nothing) => {}
            Ok(Command::Help) => writeln!(out, "{CONSOLE_HELP}")?,
            Ok(Command::Begin) => match saved.begin(real().ceil() as i64) {
                Ok(()) => writeln!(out, "The world begins.")?,
                Err(e) => writeln!(out, "Refused: {e}.")?,
            },
            Ok(Command::Quit) => {
                journal.check(world)?;
                writeln!(
                    out,
                    "{}",
                    stopped_at(
                        &clock::format(world.now()),
                        saved.began().is_some(),
                        "`world run`"
                    )
                )?;
                out.flush()?;
                return Ok(());
            }
            Ok(Command::Units(which)) => match (side, which) {
                (Some(mine), Some(theirs)) if mine != theirs => {
                    writeln!(out, "You see only {mine}'s own units here.")?;
                }
                _ => units(world, which.or(side), out)?,
            },
            Ok(Command::Order(by, _)) if side.is_some_and(|s| s != by) => {
                let mine = side.expect("checked above");
                writeln!(out, "Refused: you command {mine} here, not {by}.")?;
            }
            Ok(Command::Order(by, order)) => match world.give(by, order.clone()) {
                Ok(_) => {
                    journal.add(Line::Order {
                        at: world.now(),
                        side: by,
                        order,
                    })?;
                    print_new(world, side, &mut shown, out)?;
                }
                Err(e) => writeln!(out, "Refused: {e}.")?,
            },
            Err(e) => writeln!(out, "{e}. Type help for how to write orders.")?,
        }
    }
}

/// What stopping a world leaves behind: `again` is what opens it again.
pub(crate) fn stopped_at(world_time: &str, begun: bool, again: &str) -> String {
    if begun {
        format!(
            "Stopped at {world_time}. Everything is saved; the world's clock runs on, and {again} catches it up."
        )
    } else {
        format!(
            "Stopped at {world_time}, before the world began. Everything is saved, and {again} opens it again."
        )
    }
}

/// Says what is stuck in the world ([`World::stuck`]), each thing once,
/// the first time it is found. A world is never stuck unless the engine
/// has a fault; this says where.
fn warn_if_stuck(
    world: &World,
    warned: &mut BTreeSet<String>,
    out: &mut impl Write,
) -> Result<(), Failure> {
    for what in world.stuck() {
        if warned.insert(what.clone()) {
            writeln!(
                out,
                "Warning: the world is stuck: {what}. That is a fault in the engine."
            )?;
        }
    }
    Ok(())
}

/// Prints the log's entries from `shown` on that the side may see, or
/// all of them, and moves `shown` past them.
fn print_new(
    world: &World,
    side: Option<Side>,
    shown: &mut usize,
    out: &mut impl Write,
) -> Result<(), Failure> {
    for entry in &world.events()[*shown..] {
        if side.is_none_or(|s| entry.to.shown_to(s)) {
            writeln!(
                out,
                "{}  {:<7} {}",
                entry.time,
                entry.to.label(),
                entry.text
            )?;
        }
    }
    *shown = world.events().len();
    Ok(())
}

/// Lists one side's units, or all of them: where each is now and how it
/// stands.
fn units(world: &World, side: Option<Side>, out: &mut impl Write) -> Result<(), Failure> {
    let units: Vec<_> = world
        .units()
        .filter(|u| side.is_none_or(|s| u.side == s))
        .collect();
    let places: Vec<String> = units
        .iter()
        .map(|u| {
            if let Some(left) = &u.left {
                format!("left the map by {} at {}", left.way, clock::format(left.at))
            } else if let Some(t) = u.arrives {
                format!("comes onto the map at {}", clock::format(t))
            } else {
                world.grid(u.position(world.now()))
            }
        })
        .collect();
    let width = places.iter().map(|p| p.chars().count()).max().unwrap_or(0);
    writeln!(out, "Units at {}:", clock::format(world.now()))?;
    for (u, place) in units.iter().zip(&places) {
        let mut state = format!(
            "{}, {}, {}, {}",
            u.strength.label(),
            u.readiness.label(),
            u.preparation.label(),
            u.posture.label()
        );
        if let Some(contact) = u.contact {
            state.push_str(&format!(", in contact {contact}"));
        }
        writeln!(
            out,
            "  {:<5} {:<7} {place:<width$}  {state}",
            u.id,
            u.side.label()
        )?;
    }
    Ok(())
}

const CONSOLE_HELP: &str = "\
Orders, one a line: the side, the unit, then what it does.
  nato N1 move FE 5371 9758
  nato N1 move FE 5371 9758 via FE 5300 9700 taking 30
  russia R2 hold on contact withdraw
  nato N4 hold on contact hold withdraw at depleted withdraw to FE 5300 9800
  nato N3 observe on contact withdraw
  nato N5 reorganize
  nato N6 leave road 653 west, toward Suwałki
  nato N1 instruct on contact withdraw
Hold, observe and reorganize keep the unit where it is. Observing, it sees
farther. Reorganizing, it gets back readiness sooner than holding, then
strength, but sees less far. Instruct changes only what the unit does on
and after contact: it goes on with what it is doing.
An order can go on with:
  via REF               pass this grid reference on the way; give it again
                        for more
  taking MINUTES        a deliberate move that takes at least this long
  on contact RESPONSE   its instruction for contact: hold, probe, attack,
                        prepare, reserve, commit or withdraw; then, if you
                        like, withdraw at STRENGTH and withdraw to REF
  after contact go on   what becomes of a move that a contact pauses: it
  after contact wait    goes on, or the unit waits for its next order;
                        without either, the unit decides
  as NAME               the order's name; without it, N1-1, N1-2 and so on
  purpose TEXT          the commander's intent, to the end of the line
Put a way's name in double quotes if it holds one of those words.
Also: units, or units nato, lists units now; begin starts the clock of a
world that waits for it; quit stops the program, and the world is saved. A
line of JSON works too:
  {\"side\":\"nato\",\"order\":{\"unit\":\"N1\",\"action\":\"hold\"}}";

/// A line typed into a running world.
#[derive(Debug, PartialEq)]
pub(crate) enum Command {
    Nothing,
    Help,
    /// Starts the clock of a world that waits.
    Begin,
    Quit,
    Units(Option<Side>),
    Order(Side, OrderText),
}

/// An order typed as JSON: `{"side": "nato", "order": {...}}`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OrderJson {
    side: Side,
    order: OrderText,
}

/// The orders a unit can be given, in words.
const ORDERS: &str = "move, hold, observe, reorganize, leave or instruct";

/// Words that start a part of a typed order.
const KEYWORDS: [&str; 7] = ["via", "taking", "on", "after", "as", "purpose", "withdraw"];

/// Splits a line into words; text in double quotes is one word, and is
/// never a keyword.
fn words(line: &str) -> Result<Vec<(String, bool)>, String> {
    let mut words = Vec::new();
    let mut chars = line.chars().peekable();
    while let Some(&c) = chars.peek() {
        if c.is_whitespace() {
            chars.next();
        } else if c == '"' {
            chars.next();
            let mut word = String::new();
            loop {
                match chars.next() {
                    Some('"') => break,
                    Some(c) => word.push(c),
                    None => return Err("a quote is not closed".into()),
                }
            }
            words.push((word, true));
        } else {
            let mut word = String::new();
            while let Some(&c) = chars.peek() {
                if c.is_whitespace() || c == '"' {
                    break;
                }
                word.push(c);
                chars.next();
            }
            words.push((word, false));
        }
    }
    Ok(words)
}

fn side_of(word: &str) -> Option<Side> {
    match word.to_lowercase().as_str() {
        "nato" => Some(Side::Nato),
        "russia" => Some(Side::Russia),
        _ => None,
    }
}

/// Reads a word as one of a set of names, such as a response.
fn named<T: serde::de::DeserializeOwned>(word: &str, what: &str) -> Result<T, String> {
    serde_json::from_value(serde_json::Value::String(word.to_lowercase()))
        .map_err(|_| format!("\"{word}\" is not {what}"))
}

/// Reads a typed line.
pub(crate) fn parse_command(line: &str) -> Result<Command, String> {
    let line = line.trim();
    if line.starts_with('{') {
        let order: OrderJson = serde_json::from_str(line).map_err(|e| e.to_string())?;
        return Ok(Command::Order(order.side, order.order));
    }
    let words = words(line)?;
    let mut rest = words.iter().map(|(w, quoted)| (w.as_str(), *quoted));
    let Some((first, _)) = rest.next() else {
        return Ok(Command::Nothing);
    };
    match first.to_lowercase().as_str() {
        "help" | "?" => return Ok(Command::Help),
        "begin" => return Ok(Command::Begin),
        "quit" | "exit" => return Ok(Command::Quit),
        "units" => {
            return match rest.next() {
                None => Ok(Command::Units(None)),
                Some((w, _)) => side_of(w)
                    .map(|s| Command::Units(Some(s)))
                    .ok_or_else(|| format!("\"{w}\" is not a side: nato or russia")),
            };
        }
        _ => {}
    }
    let side = side_of(first)
        .ok_or_else(|| format!("\"{first}\" is not a side: an order starts with nato or russia"))?;
    let (unit, _) = rest.next().ok_or("name the unit after the side")?;
    let (action, _) = rest
        .next()
        .ok_or_else(|| format!("say what the unit does: {ORDERS}"))?;
    let action = match action.to_lowercase().as_str() {
        "move" => ActionKind::Move,
        "hold" => ActionKind::Hold,
        "observe" => ActionKind::Observe,
        "reorganize" | "reorganise" => ActionKind::Reorganize,
        "leave" => ActionKind::Leave,
        "instruct" => ActionKind::Instruct,
        other => return Err(format!("\"{other}\" is not an order: {ORDERS}")),
    };
    let rest: Vec<(&str, bool)> = rest.collect();
    let mut order = OrderText::new(unit, action);
    // The words from `i` up to the next keyword, and where they end.
    let phrase = |i: usize| -> (String, usize) {
        let mut j = i;
        let mut taken = Vec::new();
        while let Some(&(w, quoted)) = rest.get(j) {
            if !quoted && KEYWORDS.contains(&w.to_lowercase().as_str()) {
                break;
            }
            taken.push(w);
            j += 1;
        }
        (taken.join(" "), j)
    };
    let mut i = 0;
    match action {
        ActionKind::Move => {
            let (to, j) = phrase(0);
            if to.is_empty() {
                return Err("say where to move: a grid reference, such as FE 5371 9758".into());
            }
            order.to = Some(to);
            i = j;
        }
        ActionKind::Leave => {
            let (by, j) = phrase(0);
            if by.is_empty() {
                return Err("name the way to leave by".into());
            }
            order.by = Some(by);
            i = j;
        }
        ActionKind::Hold | ActionKind::Observe | ActionKind::Reorganize | ActionKind::Instruct => {}
    }
    while let Some(&(word, _)) = rest.get(i) {
        i += 1;
        let next = |k: usize| rest.get(k).map(|(w, _)| w.to_lowercase());
        match word.to_lowercase().as_str() {
            "via" => {
                let (via, j) = phrase(i);
                if via.is_empty() {
                    return Err("give a grid reference after via".into());
                }
                order.via.push(via);
                i = j;
            }
            "taking" => {
                let minutes = rest.get(i).ok_or("give the minutes after taking")?.0;
                order.at_least_minutes = Some(
                    minutes
                        .parse()
                        .map_err(|_| format!("\"{minutes}\" is not a number of minutes"))?,
                );
                i += 1;
                if matches!(next(i).as_deref(), Some("min" | "minutes")) {
                    i += 1;
                }
            }
            "on" => {
                if next(i).as_deref() != Some("contact") {
                    return Err("write on contact, then a response".into());
                }
                let response = rest.get(i + 1).ok_or("give a response after on contact")?.0;
                let response: Response = named(
                    response,
                    "a response: hold, probe, attack, prepare, reserve, commit or withdraw",
                )?;
                order.on_contact = Some(OnContactText {
                    response,
                    withdraw_at: None,
                    withdraw_to: None,
                });
                i += 2;
            }
            "withdraw" => {
                let Some(contact) = order.on_contact.as_mut() else {
                    return Err("withdraw at and withdraw to come after on contact".into());
                };
                match next(i).as_deref() {
                    Some("at") => {
                        let strength = rest
                            .get(i + 1)
                            .ok_or("give a strength after withdraw at")?
                            .0;
                        contact.withdraw_at = Some(named(
                            strength,
                            "a strength: pressured, depleted or broken",
                        )?);
                        i += 2;
                    }
                    Some("to") => {
                        let (to, j) = phrase(i + 1);
                        if to.is_empty() {
                            return Err("give a grid reference after withdraw to".into());
                        }
                        contact.withdraw_to = Some(to);
                        i = j;
                    }
                    _ => return Err("write withdraw at STRENGTH or withdraw to REF".into()),
                }
            }
            "after" => {
                let words = (next(i), next(i + 1), next(i + 2));
                let (after, taken) = match (words.0.as_deref(), words.1.as_deref()) {
                    (Some("contact"), Some("go")) if words.2.as_deref() == Some("on") => {
                        (AfterContact::GoOn, 3)
                    }
                    (Some("contact"), Some("wait")) => (AfterContact::Wait, 2),
                    _ => return Err("write after contact go on or after contact wait".into()),
                };
                order.after_contact = Some(after);
                i += taken;
            }
            "as" => {
                let name = rest.get(i).ok_or("give the order's name after as")?.0;
                order.id = Some(name.to_string());
                i += 1;
            }
            "purpose" => {
                order.purpose = rest[i..]
                    .iter()
                    .map(|(w, _)| *w)
                    .collect::<Vec<_>>()
                    .join(" ");
                i = rest.len();
            }
            other => return Err(format!("\"{other}\" is not part of an order here")),
        }
    }
    Ok(Command::Order(side, order))
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::path::Path;

    use olive_drab_server::folder::{JOURNAL_FILE, format_utc, lock};
    use olive_drab_sim::field::Scenario;
    use olive_drab_sim::field::journal;
    use olive_drab_sim::units::Strength;

    use super::*;

    /// A clean folder for one test, under the build's own folder.
    fn scratch(name: &str) -> PathBuf {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test-scratch/live")
            .join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("a scratch folder");
        dir
    }

    fn scenario(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../data/scenarios")
            .join(name)
    }

    fn order(line: &str) -> (Side, OrderText) {
        match parse_command(line) {
            Ok(Command::Order(side, order)) => (side, order),
            other => panic!("{line}: {other:?}"),
        }
    }

    fn args(folder: &Path) -> WorldArgs {
        WorldArgs {
            folder: folder.to_path_buf(),
            side: None,
            accept_changes: false,
            json: None,
            replay: None,
        }
    }

    /// Makes a world in `folder` whose clock began at `began`.
    fn make(folder: &Path, began: i64, speed: u32) -> String {
        let mut out = Vec::new();
        new(
            &NewArgs {
                scenario: scenario("sejny-movement.toml"),
                folder: folder.to_path_buf(),
                speed,
                begins: Begins::At(format_utc(began)),
                scripted: None,
            },
            &mut out,
        )
        .expect("the world is made");
        String::from_utf8(out).expect("text")
    }

    fn kinds(folder: &Path) -> Vec<&'static str> {
        let text = std::fs::read_to_string(folder.join(JOURNAL_FILE)).expect("a journal");
        journal::read(&text)
            .expect("it reads")
            .iter()
            .map(|l| match l {
                Line::Order { .. } => "order",
                Line::Check { .. } => "check",
            })
            .collect()
    }

    #[test]
    fn orders_are_typed_in_words() {
        let (side, o) = order("nato N1 move FE 5371 9758");
        assert_eq!(side, Side::Nato);
        assert_eq!(o.unit, "N1");
        assert_eq!(o.action, ActionKind::Move);
        assert_eq!(o.to.as_deref(), Some("FE 5371 9758"));

        let (_, o) = order(
            "NATO N1 move FE 5371 9758 via FE 5300 9700 via FE53109710 taking 30 min as push on contact hold withdraw at depleted withdraw to FE 5300 9800 purpose Take the bridge, then hold.",
        );
        assert_eq!(o.via, vec!["FE 5300 9700", "FE53109710"]);
        assert_eq!(o.at_least_minutes, Some(30));
        assert_eq!(o.id.as_deref(), Some("push"));
        assert_eq!(
            o.on_contact,
            Some(OnContactText {
                response: Response::Hold,
                withdraw_at: Some(Strength::Depleted),
                withdraw_to: Some("FE 5300 9800".into()),
            })
        );
        assert_eq!(o.purpose, "Take the bridge, then hold.");

        let (side, o) = order("russia R2 hold on contact withdraw");
        assert_eq!(side, Side::Russia);
        let mut hold = OrderText::new("R2", ActionKind::Hold);
        hold.on_contact = Some(OnContactText {
            response: Response::Withdraw,
            withdraw_at: None,
            withdraw_to: None,
        });
        assert_eq!(o, hold);

        let (_, o) = order("nato N6 leave road 653 west, toward Suwałki");
        assert_eq!(o.by.as_deref(), Some("road 653 west, toward Suwałki"));
        let (_, o) = order(r#"nato N6 leave "the way on to the north" via FE 5300 9700"#);
        assert_eq!(o.by.as_deref(), Some("the way on to the north"));
        assert_eq!(o.via, vec!["FE 5300 9700"]);

        let (_, o) = order(r#"{"side":"nato","order":{"unit":"N1","action":"hold"}}"#);
        assert_eq!(o, OrderText::new("N1", ActionKind::Hold));

        let (_, o) = order("nato N3 observe on contact withdraw");
        let mut observe = OrderText::new("N3", ActionKind::Observe);
        observe.on_contact = hold.on_contact.clone();
        assert_eq!(o, observe);
        let (_, o) = order(
            "nato N1 move FE 5371 9758 after contact go on on contact hold purpose Take the bridge.",
        );
        assert_eq!(o.to.as_deref(), Some("FE 5371 9758"));
        assert_eq!(o.after_contact, Some(AfterContact::GoOn));
        assert_eq!(o.on_contact.map(|c| c.response), Some(Response::Hold));
        assert_eq!(o.purpose, "Take the bridge.");
        let (_, o) = order("nato N1 instruct on contact withdraw after contact wait");
        assert_eq!(o.action, ActionKind::Instruct);
        assert_eq!(o.after_contact, Some(AfterContact::Wait));
        for line in ["nato N5 reorganize", "nato N5 Reorganise"] {
            assert_eq!(order(line).1, OrderText::new("N5", ActionKind::Reorganize));
        }
        let (_, o) = order(r#"{"side":"nato","order":{"unit":"N5","action":"reorganize"}}"#);
        assert_eq!(o.action, ActionKind::Reorganize);

        assert_eq!(parse_command("  "), Ok(Command::Nothing));
        assert_eq!(parse_command("help"), Ok(Command::Help));
        assert_eq!(parse_command("quit"), Ok(Command::Quit));
        assert_eq!(parse_command("units"), Ok(Command::Units(None)));
        assert_eq!(
            parse_command("units russia"),
            Ok(Command::Units(Some(Side::Russia)))
        );
        for (bad, error) in [
            (
                "blue N1 hold",
                "\"blue\" is not a side: an order starts with nato or russia",
            ),
            ("nato", "name the unit after the side"),
            (
                "nato N1",
                "say what the unit does: move, hold, observe, reorganize, leave or instruct",
            ),
            (
                "nato N1 dig",
                "\"dig\" is not an order: move, hold, observe, reorganize, leave or instruct",
            ),
            (
                "nato N1 move",
                "say where to move: a grid reference, such as FE 5371 9758",
            ),
            (
                "nato N1 move FE 5371 9758 taking soon",
                "\"soon\" is not a number of minutes",
            ),
            (
                "nato N1 hold on contact dance",
                "\"dance\" is not a response: hold, probe, attack, prepare, reserve, commit or withdraw",
            ),
            (
                "nato N1 hold withdraw at depleted",
                "withdraw at and withdraw to come after on contact",
            ),
            (
                "nato N1 move FE 5371 9758 after contact rest",
                "write after contact go on or after contact wait",
            ),
            (
                "nato N1 hold dig in",
                "\"dig\" is not part of an order here",
            ),
            ("nato N1 leave \"north", "a quote is not closed"),
        ] {
            assert_eq!(parse_command(bad), Err(error.to_string()), "{bad}");
        }
    }

    #[test]
    fn a_world_saves_as_it_goes_and_resumes_where_it_was() {
        let folder = scratch("resume");
        // A world whose clock began an hour ago, a minute of world time
        // to each real second: its three hours are long over by now.
        let began = real_now().floor() as i64 - 3600;
        let made = make(&folder, began, 60);
        assert!(
            made.starts_with(&format!("World made in {}: ", folder.display())),
            "{made}"
        );
        assert!(
            made.contains(" and runs 60 seconds each second to D1 11:00, at "),
            "{made}"
        );
        let e = new(
            &NewArgs {
                scenario: scenario("sejny-movement.toml"),
                folder: folder.clone(),
                speed: 1,
                begins: Begins::Now,
                scripted: None,
            },
            &mut Vec::new(),
        )
        .expect_err("refused");
        assert!(
            e.to_string()
                .ends_with("holds a world already; give a new folder")
        );
        let e = new(
            &NewArgs {
                scenario: scenario("brackenford-day1.toml"),
                folder: scratch("sectors"),
                speed: 1,
                begins: Begins::Now,
                scripted: None,
            },
            &mut Vec::new(),
        )
        .expect_err("refused");
        assert!(
            e.to_string()
                .ends_with("is a scenario on sectors; a world plays a scenario on a terrain map"),
            "{e}"
        );

        // A session at the world's first moment, with a clock the test
        // drives.
        let mut saved = Saved::open(&folder).expect("it opens");
        let (mut world, _) = saved.resume(false).expect("it resumes");
        let start = world.start();
        assert_eq!(
            saved.world_time(world.scenario(), began as f64 - 5.0),
            start
        );
        assert_eq!(
            saved.world_time(world.scenario(), began as f64 + 90.5),
            start.plus_seconds(5430)
        );
        let now = Cell::new(began as f64);
        let clock = || now.get();
        let (tx, input) = mpsc::channel();
        for line in [
            "nato N1 move FE 5371 9758",
            "nato N9 hold",
            "russia R1 hold as wait",
            "nonsense",
            "units russia",
            "quit",
        ] {
            tx.send(line.to_string()).expect("sent");
        }
        let mut log = Vec::new();
        session(
            &mut saved,
            &mut world,
            None,
            &clock,
            &input,
            Duration::ZERO,
            &mut log,
        )
        .expect("the session runs");
        let log = String::from_utf8(log).expect("text");
        assert!(log.contains("D1 08:00  nato    Order N1-"), "{log}");
        assert!(
            log.contains("Refused: NATO has no unit called N9."),
            "{log}"
        );
        assert!(log.contains("D1 08:00  russia  Order wait "), "{log}");
        assert!(log.contains("\"nonsense\" is not a side"), "{log}");
        assert!(
            log.contains("Units at D1 08:00:\n  R1    Russia  FE 5650 9400  fresh, steady, "),
            "{log}"
        );
        assert!(
            log.ends_with("Stopped at D1 08:00. Everything is saved; the world's clock runs on, and `world run` catches it up.\n"),
            "{log}"
        );
        // The journal holds the two orders taken, between checks.
        assert_eq!(kinds(&folder), ["check", "order", "order", "check"]);

        // Resumed now, an hour later, it plays the orders again and
        // catches up to the end of its day, the same as one run through.
        let mut out = Vec::new();
        let (_, resumed) =
            open_and_catch_up(&args(&folder), real_now(), true, &mut out).expect("it resumes");
        let said = String::from_utf8(out).expect("text");
        assert!(
            said.contains(" s: 2 orders, and 2 checks on its history that matched."),
            "{said}"
        );
        assert!(
            said.contains("Its clock reads D1 11:00: 3 h 00 min of world time passed since it last ran, at D1 08:00."),
            "{said}"
        );
        assert!(resumed.has_ended());
        let text = std::fs::read_to_string(folder.join(JOURNAL_FILE)).expect("a journal");
        let mut straight =
            World::from_scenario(Scenario::load(&scenario("sejny-movement.toml")).expect("loads"));
        for line in journal::read(&text).expect("it reads") {
            if let Line::Order { at, side, order } = line {
                straight.advance_to(at);
                straight.give(side, order).expect("taken");
            }
        }
        straight.run();
        assert_eq!(resumed.check(), straight.check());

        // Run again, an ended world says what happened since and ends,
        // with one check at its end however often it is run.
        for _ in 0..2 {
            let mut saved = Saved::open(&folder).expect("it opens");
            let (mut world, _) = saved.resume(false).expect("it resumes");
            world.run();
            let mut log = Vec::new();
            let (_tx, input) = mpsc::channel();
            session(
                &mut saved,
                &mut world,
                Some(Side::Nato),
                &real_now,
                &input,
                Duration::ZERO,
                &mut log,
            )
            .expect("the session runs");
            assert!(
                String::from_utf8(log)
                    .expect("text")
                    .ends_with("The world has ended.\n")
            );
        }
        assert_eq!(
            kinds(&folder),
            ["check", "order", "order", "check", "check"]
        );
    }

    #[test]
    fn a_world_runs_on_when_its_input_closes() {
        let folder = scratch("unattended");
        let began = 1_800_000_000;
        make(&folder, began, 1);
        let mut saved = Saved::open(&folder).expect("it opens");
        let (mut world, _) = saved.resume(false).expect("it resumes");
        // Each look at the clock finds twenty minutes gone.
        let now = Cell::new(began as f64);
        let clock = || {
            now.set(now.get() + 1200.0);
            now.get()
        };
        let (tx, input) = mpsc::channel();
        tx.send("nato N1 hold".into()).expect("sent");
        drop(tx);
        let mut log = Vec::new();
        session(
            &mut saved,
            &mut world,
            Some(Side::Russia),
            &clock,
            &input,
            Duration::ZERO,
            &mut log,
        )
        .expect("the session runs");
        let log = String::from_utf8(log).expect("text");
        assert!(
            log.contains("Refused: you command Russia here, not NATO."),
            "{log}"
        );
        assert!(
            log.contains("No more input: the world runs on without orders until it ends."),
            "{log}"
        );
        assert!(log.ends_with("The world has ended.\n"), "{log}");
        assert!(!log.contains("  nato    "), "only what Russia sees: {log}");
        assert!(!log.contains("is stuck"), "nothing is stuck: {log}");
        assert!(world.has_ended());
        // A check when the session starts, one each time the clock has
        // passed a whole ten minutes (here, at each look but the one the
        // order came in at), and one at the end.
        let text = std::fs::read_to_string(folder.join(JOURNAL_FILE)).expect("a journal");
        let checks: Vec<String> = journal::read(&text)
            .expect("it reads")
            .iter()
            .map(|l| match l {
                Line::Check { at, .. } => clock::format(*at),
                Line::Order { .. } => "an order".into(),
            })
            .collect();
        assert_eq!(
            checks,
            [
                "D1 08:20", "D1 08:40", "D1 09:20", "D1 09:40", "D1 10:00", "D1 10:20", "D1 10:40",
                "D1 11:00"
            ]
        );
    }

    #[test]
    fn a_world_that_waits_takes_orders_at_its_start_and_begins_when_told_to() {
        let folder = scratch("waits");
        let mut out = Vec::new();
        new(
            &NewArgs {
                scenario: scenario("sejny-movement.toml"),
                folder: folder.clone(),
                speed: 60,
                begins: Begins::OnceToldTo,
                scripted: None,
            },
            &mut out,
        )
        .expect("the world is made");
        let said = String::from_utf8(out).expect("text");
        assert!(
            said.contains("Its clock waits at D1 08:00 until you type begin where it is run or served. Then it runs 60 seconds each second to D1 11:00: 3 min of real time."),
            "{said}"
        );

        // Each look at the clock finds a second gone.
        let now = Cell::new(1_800_000_000.0);
        let clock = || {
            now.set(now.get() + 1.0);
            now.get()
        };
        let run = |lines: &[&str]| {
            let mut saved = Saved::open(&folder).expect("it opens");
            let (mut world, _) = saved.resume(false).expect("it resumes");
            let (tx, input) = mpsc::channel();
            for line in lines {
                tx.send(line.to_string()).expect("sent");
            }
            drop(tx);
            let mut log = Vec::new();
            session(
                &mut saved,
                &mut world,
                None,
                &clock,
                &input,
                Duration::ZERO,
                &mut log,
            )
            .expect("the session runs");
            (String::from_utf8(log).expect("text"), saved, world)
        };

        // Left before it began, it is as it was, and so when nobody is
        // there to begin it.
        let (log, saved, world) = run(&["quit"]);
        assert!(
            log.contains("The world waits at D1 08:00. Type begin to start its clock. Type an order, such as "),
            "{log}"
        );
        assert!(
            log.ends_with("Stopped at D1 08:00, before the world began. Everything is saved, and `world run` opens it again.\n"),
            "{log}"
        );
        assert_eq!((saved.began(), world.now()), (None, world.start()));
        let (log, saved, _) = run(&[]);
        assert!(
            log.ends_with("No more input, so nobody can begin the world here. Everything is saved: `world run` opens it again.\n"),
            "{log}"
        );
        assert_eq!(saved.began(), None);

        // An order given while it waits counts from its start. Told to
        // begin, its clock runs, and it can't begin twice.
        let (log, saved, world) = run(&["nato N1 move FE 5371 9758", "begin", "begin", "quit"]);
        assert!(log.contains("D1 08:00  nato    Order N1-"), "{log}");
        assert!(log.contains("The world begins.\n"), "{log}");
        assert!(
            log.contains("Refused: the world has begun already.\n"),
            "{log}"
        );
        assert!(
            log.ends_with(
                "Everything is saved; the world's clock runs on, and `world run` catches it up.\n"
            ),
            "{log}"
        );
        assert!(world.now() > world.start());
        let began = saved.began().expect("it has begun");
        assert_eq!(kinds(&folder), ["check", "order", "check"]);

        // Opened again, it is under way.
        let (log, saved, _) = run(&["quit"]);
        assert!(log.contains("The world runs. Type an order"), "{log}");
        assert_eq!(saved.began(), Some(began));
    }

    #[test]
    fn a_running_world_is_locked_and_a_cut_line_is_left_out() {
        let folder = scratch("locked");
        let began = 1_800_000_000;
        make(&folder, began, 1);
        let held = lock(&folder).expect("locked");
        let e = lock(&folder).expect_err("refused").to_string();
        assert!(
            e.ends_with("is running already, in another window or program: stop that one first"),
            "{e}"
        );
        drop(held);
        lock(&folder).expect("free again");

        // A stop while a line was written leaves it cut off.
        let path = folder.join(JOURNAL_FILE);
        std::fs::write(
            &path,
            "{\"at\":\"08:00\",\"side\":\"nato\",\"order\":{\"unit\":\"N1\",\"action\":\"hold\"}}\n{\"at\":\"08:00\",\"side\":\"nato\",\"ord",
        )
        .expect("written");
        let mut out = Vec::new();
        open_and_catch_up(&args(&folder), began as f64, false, &mut out).expect("it opens");
        let said = String::from_utf8(out).expect("text");
        assert!(
            said.contains("The journal's last line was cut off"),
            "{said}"
        );
        assert!(
            said.contains(" s: 1 order, and 0 checks on its history that matched."),
            "{said}"
        );
        // `show` leaves the file as it is; `run` writes it again whole.
        assert!(
            std::fs::read_to_string(&path)
                .expect("read")
                .ends_with("\"ord")
        );
        open_and_catch_up(&args(&folder), began as f64, true, &mut Vec::new()).expect("it opens");
        assert_eq!(kinds(&folder), ["order"]);

        // A journal that is wrong further up is not for guessing at.
        std::fs::write(&path, "not json\n{\"at\":\"08:00\",\"side\":\"nato\"").expect("written");
        let e = open_and_catch_up(&args(&folder), began as f64, true, &mut Vec::new())
            .err()
            .expect("refused")
            .to_string();
        assert!(e.contains("journal line 1: "), "{e}");
    }

    #[test]
    fn a_changed_history_is_refused_until_accepted() {
        let folder = scratch("changed");
        let began = 1_800_000_000;
        make(&folder, began, 1);
        // A check that does not match what the world does.
        let path = folder.join(JOURNAL_FILE);
        std::fs::write(
            &path,
            "{\"at\":\"08:00\",\"side\":\"nato\",\"order\":{\"unit\":\"N1\",\"action\":\"hold\"}}\n{\"at\":\"08:00\",\"check\":{\"entries\":1,\"digest\":\"0000000000000000\"}}\n",
        )
        .expect("written");
        let mut changed = args(&folder);
        let e = open_and_catch_up(&changed, began as f64, true, &mut Vec::new())
            .err()
            .expect("refused")
            .to_string();
        assert!(
            e.contains("journal line 2: at D1 08:00 the log has "),
            "{e}"
        );
        assert!(e.ends_with("give --accept-changes."), "{e}");

        changed.accept_changes = true;
        // `show` takes the history as it now is, and writes nothing.
        let mut out = Vec::new();
        open_and_catch_up(&changed, began as f64, false, &mut out).expect("accepted");
        let said = String::from_utf8(out).expect("text");
        assert!(said.contains("1 of its checks differed"), "{said}");
        assert_eq!(kinds(&folder), ["order", "check"]);
        // `run` writes the journal again without the old check.
        let mut out = Vec::new();
        open_and_catch_up(&changed, began as f64, true, &mut out).expect("accepted");
        let said = String::from_utf8(out).expect("text");
        assert!(
            said.contains("The journal is written again to match."),
            "{said}"
        );
        assert_eq!(kinds(&folder), ["order"]);
    }
}
