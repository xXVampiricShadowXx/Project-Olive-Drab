// SPDX-License-Identifier: AGPL-3.0-or-later
//! Joining a served world: `olive-drab join`.
//!
//! The console client takes a seat with an invite code, or with the
//! token the server gave for one. Then it prints what the seat's side
//! learns as it learns it, and sends the orders typed for the seat's
//! units. It knows only what the server tells the seat. With `--bot`, a
//! bot plays the seat until the world ends ([`olive_drab_server::bot`]).

use std::fs::File;
use std::io::{self, BufRead, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, TryRecvError};
use std::time::Duration;

use olive_drab_server::bot::{self, Bot};
use olive_drab_server::client::{Client, Join, Seated};
use olive_drab_server::program;
use olive_drab_server::protocol::{LogEntry, Snapshot, Status, ToClient, Unit, View};
use olive_drab_sim::clock::Time;
use olive_drab_sim::field::route::duration;
use olive_drab_sim::field::scenario::OrderText;
use olive_drab_sim::units::Side;

use crate::Failure;
use crate::live::{Command, parse_command};

/// How many of the log's latest entries joining shows.
const SHOWN_AT_JOIN: usize = 20;
/// How long the console waits for a message from the server before it
/// looks for a typed line.
const POLL: Duration = Duration::from_millis(50);

/// What `join` asks for.
#[derive(Debug, PartialEq)]
pub struct JoinArgs {
    /// The server's address, such as `ws://100.64.0.7:7820`.
    pub address: String,
    pub how: Join,
    pub player: Option<String>,
    /// Let a bot play the seat.
    pub bot: bool,
    /// Also write every message from the server here.
    pub record: Option<PathBuf>,
}

/// `join`: takes a seat in a served world and plays it from the console,
/// or lets a bot play it.
pub fn join(args: &JoinArgs, out: &mut impl Write) -> Result<(), Failure> {
    let mut client = Client::connect(&args.address, &program())?;
    let seated = client.join(args.how.clone(), args.player.as_deref(), 0)?;
    let mut record = match &args.record {
        Some(path) => Some(start_record(path, &seated)?),
        None => None,
    };
    let seat = &seated.seat;
    let commands = if seat.units.is_empty() {
        "all its units".to_string()
    } else {
        seat.units.join(", ")
    };
    writeln!(
        out,
        "Joined {} at {}, served by {}.",
        client.world, args.address, client.server
    )?;
    writeln!(
        out,
        "You hold the seat {}: {}, {commands}.",
        seat.name, seat.side
    )?;
    if let Some(token) = &seated.token {
        writeln!(
            out,
            "The invite code is used up now. To take the seat again later, join with:"
        )?;
        writeln!(out, "  olive-drab join {} --token {token}", args.address)?;
        writeln!(
            out,
            "Keep the token to yourself: whoever has it can take the seat."
        )?;
    }
    let done = if args.bot {
        play_bot(&mut client, &seated, &mut record, out)
    } else {
        console(&mut client, &seated, &mut record, out)
    };
    if let Some(file) = &mut record {
        file.flush()?;
    }
    client.close();
    done
}

/// Starts the record: the seat and the snapshot first. The token is
/// left out of it.
fn start_record(path: &Path, seated: &Seated) -> Result<BufWriter<File>, Failure> {
    let file = File::create(path)
        .map_err(|e| Failure::Other(format!("could not create {}: {e}", path.display())))?;
    let mut file = BufWriter::new(file);
    let seat = ToClient::Seated {
        seat: seated.seat.clone(),
        token: None,
    };
    let snapshot = ToClient::Snapshot(Box::new(seated.snapshot.clone()));
    for message in [seat, snapshot] {
        let text = serde_json::to_string(&message).map_err(|e| Failure::Other(e.to_string()))?;
        writeln!(file, "{text}")?;
    }
    Ok(file)
}

fn write_record(record: &mut Option<BufWriter<File>>, text: &str) -> io::Result<()> {
    match record {
        Some(file) => writeln!(file, "{text}"),
        None => Ok(()),
    }
}

/// A bot plays the seat until the world ends, and says what it did.
fn play_bot(
    client: &mut Client,
    seated: &Seated,
    record: &mut Option<BufWriter<File>>,
    out: &mut impl Write,
) -> Result<(), Failure> {
    let mut bot = Bot::new(seated);
    writeln!(
        out,
        "A bot plays the seat until the world ends, at {}.",
        Time::from_seconds(seated.snapshot.world.end)
    )?;
    out.flush()?;
    let mut failed = None;
    bot::play(client, &mut bot, &mut |text| {
        if let Err(e) = write_record(record, text) {
            failed.get_or_insert(e);
        }
    })?;
    if let Some(e) = failed {
        return Err(Failure::Io(e));
    }
    let tally = &bot.tally;
    writeln!(out, "The world has ended, at {}.", bot.view().clock.time)?;
    if let Some(result) = &bot.result {
        writeln!(out, "{result}")?;
    }
    let unanswered = match bot.unanswered() {
        0 => String::new(),
        n => format!(", and {n} still waiting for an answer when the world ended"),
    };
    writeln!(
        out,
        "The bot gave {} orders: {} taken, {} refused{unanswered}. It read {} log entries, {} of them contact reports.",
        tally.orders, tally.taken, tally.refused, tally.log_entries, tally.contact_reports
    )?;
    if let Some(reason) = &bot.last_refusal {
        writeln!(out, "The last order refused: {reason}.")?;
    }
    if tally.gaps > 0 {
        return Err(Failure::Other(format!(
            "the side's log skipped entries {} times: a fault in the server",
            tally.gaps
        )));
    }
    Ok(())
}

/// A line typed into the console.
#[derive(Debug, PartialEq)]
enum Typed {
    Nothing,
    Help,
    Quit,
    Units,
    Enemies,
    Objectives,
    Ways,
    Order(OrderText),
}

/// Reads a typed line. Orders are written as in `world run`, with the
/// side left out: it is the seat's.
fn typed(line: &str, side: Side) -> Result<Typed, String> {
    let line = line.trim();
    if line.starts_with('{') {
        // An order as the protocol sends it, or with its side, as in
        // `world run`.
        if let Ok(order) = serde_json::from_str::<OrderText>(line) {
            return Ok(Typed::Order(order));
        }
    }
    let first = line
        .split_whitespace()
        .next()
        .map(str::to_lowercase)
        .unwrap_or_default();
    match first.as_str() {
        "enemies" => return Ok(Typed::Enemies),
        "objectives" => return Ok(Typed::Objectives),
        "ways" => return Ok(Typed::Ways),
        _ => {}
    }
    let as_typed = line.starts_with('{')
        || matches!(
            first.as_str(),
            "" | "help" | "?" | "begin" | "quit" | "exit" | "units" | "nato" | "russia"
        );
    let command = if as_typed {
        parse_command(line)?
    } else {
        parse_command(&format!("{side} {line}"))?
    };
    Ok(match command {
        Command::Nothing => Typed::Nothing,
        Command::Help => Typed::Help,
        Command::Begin => return Err("only the world's host can begin it".into()),
        Command::Quit => Typed::Quit,
        Command::Units(Some(s)) if s != side => {
            return Err(format!(
                "this seat sees only {side}'s own units: type enemies for what {side} has seen of the enemy"
            ));
        }
        Command::Units(_) => Typed::Units,
        Command::Order(s, _) if s != side => {
            return Err(format!("this seat gives {side}'s orders, not {s}'s"));
        }
        Command::Order(_, order) => Typed::Order(order),
    })
}

const JOIN_HELP: &str = "\
Orders, one a line, for the seat's units: the unit, then what it does.
  {unit} move FE 5371 9758
  {unit} move FE 5371 9758 via FE 5300 9700 taking 30
  {unit} hold on contact withdraw
  {unit} hold on contact hold withdraw at depleted withdraw to FE 5300 9800
  {unit} observe on contact withdraw
  {unit} reorganize
  {unit} leave {way}
  {unit} instruct on contact withdraw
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
  purpose TEXT          the commander's intent, to the end of the line
The server names each order. Put a way's name in double quotes if it holds
one of those words.
Also: units lists the side's units now, enemies what the side knows of the
enemy, objectives who holds each, and ways the side's ways on and off the
map. quit leaves the seat; the world runs on.";

/// The help, with the seat's own unit and way in its examples.
fn help(snapshot: &Snapshot, seat_units: &[String]) -> String {
    let unit = seat_units
        .first()
        .or_else(|| snapshot.view.units.first().map(|u| &u.id))
        .map_or("N1", String::as_str);
    let way = snapshot
        .side
        .ways
        .first()
        .map_or("\"the way's name\"".to_string(), |w| {
            format!("\"{}\"", w.name)
        });
    JOIN_HELP.replace("{unit}", unit).replace("{way}", &way)
}

/// The console: prints what comes, sends what is typed.
fn console(
    client: &mut Client,
    seated: &Seated,
    record: &mut Option<BufWriter<File>>,
    out: &mut impl Write,
) -> Result<(), Failure> {
    let side = seated.seat.side;
    let snapshot = &seated.snapshot;
    let mut view = snapshot.view.clone();
    writeln!(out)?;
    writeln!(out, "It is {}: {}.", view.clock.time, weather(&view))?;
    if let Some(waits) = waits(&view) {
        writeln!(out, "{waits}")?;
    }
    let log = &snapshot.log;
    let first = log.len().saturating_sub(SHOWN_AT_JOIN);
    if first > 0 {
        writeln!(
            out,
            "The side's log so far has {} entries; the last {SHOWN_AT_JOIN}:",
            log.len()
        )?;
    }
    for entry in &log[first..] {
        print_entry(entry, out)?;
    }
    if view.clock.ended {
        writeln!(out, "The world has ended.")?;
        return Ok(());
    }
    let help = help(snapshot, &seated.seat.units);
    let example = help
        .lines()
        .nth(1)
        .map(str::trim)
        .unwrap_or("N1 move FE 5371 9758")
        .to_string();
    writeln!(
        out,
        "Type an order for one of the seat's units, such as `{example}`, or help."
    )?;
    out.flush()?;
    let (tx, input) = mpsc::channel();
    std::thread::spawn(move || {
        for line in io::stdin().lock().lines() {
            let Ok(line) = line else { break };
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    let mut open = true;
    let mut next_ref = 1;
    loop {
        // One message at a time, so that typed lines are never kept
        // waiting behind a busy server.
        if let Some((message, text)) = client.next(POLL)? {
            write_record(record, &text)?;
            match message {
                ToClient::Update(update) => {
                    let begins = update.clock.begun && !view.clock.begun;
                    view.apply(&update);
                    if begins {
                        writeln!(out, "The world has begun: its clock runs.")?;
                    }
                    for entry in &update.log {
                        print_entry(entry, out)?;
                    }
                }
                ToClient::Snapshot(snapshot) => view = snapshot.view,
                ToClient::OrderTaken { order, .. } => writeln!(out, "Order {order} taken.")?,
                ToClient::OrderRefused { reason, .. } => writeln!(out, "Refused: {reason}.")?,
                ToClient::Refused { reason } => {
                    return Err(Failure::Other(format!(
                        "the server let this connection go: {reason}"
                    )));
                }
                ToClient::Welcome { .. }
                | ToClient::Seated { .. }
                | ToClient::Preview { .. }
                | ToClient::PreviewRefused { .. } => {}
            }
            out.flush()?;
        }
        if view.clock.ended {
            writeln!(out, "The world has ended.")?;
            return Ok(());
        }
        let line = match input.try_recv() {
            Ok(line) => line,
            Err(TryRecvError::Empty) => continue,
            Err(TryRecvError::Disconnected) => {
                if open {
                    open = false;
                    writeln!(
                        out,
                        "No more input: this shows what the side learns until the world ends."
                    )?;
                }
                continue;
            }
        };
        match typed(&line, side) {
            Ok(Typed::Nothing) => {}
            Ok(Typed::Help) => writeln!(out, "{help}")?,
            Ok(Typed::Quit) => {
                writeln!(
                    out,
                    "You left the seat {}. The world runs on.",
                    seated.seat.name
                )?;
                return Ok(());
            }
            Ok(Typed::Units) => units(&view, &seated.seat.units, out)?,
            Ok(Typed::Enemies) => enemies(&view, side, out)?,
            Ok(Typed::Objectives) => objectives(snapshot, &view, out)?,
            Ok(Typed::Ways) => ways(snapshot, out)?,
            Ok(Typed::Order(order)) => {
                client.order(next_ref, order)?;
                next_ref += 1;
            }
            Err(e) => writeln!(out, "{e}. Type help for how to write orders.")?,
        }
        out.flush()?;
    }
}

/// What a world that has not begun waits for, in words.
fn waits(view: &View) -> Option<String> {
    if view.clock.begun {
        return None;
    }
    let when = match view.clock.begins_in_s {
        Some(s) => format!("begins in {}", duration(f64::from(s))),
        None => "waits for its host to begin it".into(),
    };
    Some(format!(
        "The world {when}. Orders you give before then count from its start."
    ))
}

/// The light and the weather, in words: `day, clear`.
fn weather(view: &View) -> String {
    let mut words = vec![view.light.label().to_string()];
    if view.conditions.is_empty() {
        words.push("clear".into());
    }
    words.extend(view.conditions.iter().map(|c| c.label().to_string()));
    words.join(", ")
}

fn print_entry(entry: &LogEntry, out: &mut impl Write) -> Result<(), Failure> {
    writeln!(out, "{}  {:<7} {}", entry.time, entry.to, entry.text)?;
    Ok(())
}

/// Where a unit is, in words.
fn place(unit: &Unit) -> String {
    match unit.status {
        Status::Coming => match unit.arrives {
            Some(t) => format!("comes onto the map at {}", Time::from_seconds(t)),
            None => "comes onto the map later".into(),
        },
        Status::Left => match &unit.left {
            Some(left) => format!(
                "left the map by {} at {}",
                left.way,
                Time::from_seconds(left.at)
            ),
            None => "left the map".into(),
        },
        Status::OnMap => match &unit.route {
            Some(route) => format!(
                "moving to {}, there at {}",
                route.to.grid,
                Time::from_seconds(route.arrives)
            ),
            None => format!("at {}", unit.at.grid),
        },
    }
}

/// Lists the side's units now.
fn units(view: &View, seat_units: &[String], out: &mut impl Write) -> Result<(), Failure> {
    writeln!(out, "Units at {}:", view.clock.time)?;
    if !seat_units.is_empty() {
        writeln!(out, "  (the seat commands {})", seat_units.join(", "))?;
    }
    let places: Vec<String> = view.units.iter().map(place).collect();
    let width = places.iter().map(|p| p.chars().count()).max().unwrap_or(0);
    for (u, place) in view.units.iter().zip(&places) {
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
        writeln!(out, "  {:<5} {place:<width$}  {state}", u.id)?;
    }
    Ok(())
}

/// Lists what the side knows of the enemy.
fn enemies(view: &View, side: Side, out: &mut impl Write) -> Result<(), Failure> {
    if view.enemies.is_empty() {
        writeln!(out, "{side} knows of no enemy unit yet.")?;
        return Ok(());
    }
    writeln!(
        out,
        "What {side} knows of the enemy, at {}:",
        view.clock.time
    )?;
    let width = view
        .enemies
        .iter()
        .map(|e| e.label.chars().count())
        .max()
        .unwrap_or(0);
    let grid_width = view
        .enemies
        .iter()
        .map(|e| e.grid.chars().count())
        .max()
        .unwrap_or(0);
    for e in &view.enemies {
        let mut said = format!("{} at {}", e.sight.label(), Time::from_seconds(e.reported));
        if e.moving {
            said.push_str(", moving");
        }
        if e.now != e.sight {
            said.push_str(&format!("; {} now", e.now.label()));
        }
        if e.in_view {
            said.push_str("; in view");
        }
        writeln!(
            out,
            "  {:<width$}  {:<grid_width$}  {said}",
            e.label, e.grid
        )?;
    }
    Ok(())
}

/// Lists the objectives, and who holds each.
fn objectives(snapshot: &Snapshot, view: &View, out: &mut impl Write) -> Result<(), Failure> {
    writeln!(out, "Objectives at {}:", view.clock.time)?;
    let holders: Vec<String> = view
        .holds
        .iter()
        .map(|hold| {
            if hold.contested {
                format!("{} holds it, contested", hold.holder)
            } else {
                format!("{} holds it", hold.holder)
            }
        })
        .collect();
    let grid_width = snapshot
        .objectives
        .iter()
        .map(|o| o.at.grid.chars().count())
        .max()
        .unwrap_or(0);
    let width = holders.iter().map(|h| h.chars().count()).max().unwrap_or(0);
    for (site, holder) in snapshot.objectives.iter().zip(&holders) {
        writeln!(
            out,
            "  {:<grid_width$}  {holder:<width$}  {} ({})",
            site.at.grid,
            site.name,
            site.tier.label()
        )?;
    }
    Ok(())
}

/// Lists the side's ways on and off the map.
fn ways(snapshot: &Snapshot, out: &mut impl Write) -> Result<(), Failure> {
    let side = &snapshot.side;
    if side.ways.is_empty() {
        writeln!(out, "{} has no ways off the map.", side.side)?;
        return Ok(());
    }
    writeln!(out, "{}'s ways on and off the map:", side.side)?;
    for way in &side.ways {
        if way.from.grid == way.to.grid {
            writeln!(out, "  {}: at {}", way.name, way.from.grid)?;
        } else {
            writeln!(
                out,
                "  {}: from {} to {}",
                way.name, way.from.grid, way.to.grid
            )?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use olive_drab_sim::field::scenario::ActionKind;

    #[test]
    fn a_seat_types_orders_without_its_side() {
        let order = |line: &str| match typed(line, Side::Nato) {
            Ok(Typed::Order(order)) => order,
            other => panic!("{line}: {other:?}"),
        };
        let move_ = order("N1 move FE 5371 9758 purpose hold the bridge");
        assert_eq!(move_.unit, "N1");
        assert_eq!(move_.action, ActionKind::Move);
        assert_eq!(move_.to.as_deref(), Some("FE 5371 9758"));
        assert_eq!(move_.purpose, "hold the bridge");
        // The side may still come first, as in `world run`.
        assert_eq!(order("nato N2 hold").unit, "N2");
        assert_eq!(order(r#"{"unit":"N3","action":"observe"}"#).unit, "N3");
        assert_eq!(
            order(r#"{"side":"nato","order":{"unit":"N4","action":"hold"}}"#).unit,
            "N4"
        );
        assert_eq!(typed("  ", Side::Nato), Ok(Typed::Nothing));
        assert_eq!(typed("enemies", Side::Nato), Ok(Typed::Enemies));
        assert_eq!(typed("units", Side::Nato), Ok(Typed::Units));
        assert_eq!(typed("units nato", Side::Nato), Ok(Typed::Units));
        assert_eq!(typed("quit", Side::Russia), Ok(Typed::Quit));
        let refused = |line: &str| typed(line, Side::Nato).unwrap_err();
        assert!(refused("russia R1 hold").contains("not Russia's"));
        assert!(refused("units russia").contains("only NATO's own units"));
        assert!(refused("N1 dance").contains("\"dance\" is not an order"));
    }
}
