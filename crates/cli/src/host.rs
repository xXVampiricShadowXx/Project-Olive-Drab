// SPDX-License-Identifier: AGPL-3.0-or-later
//! Serving a world to players over the network: `olive-drab world
//! serve`, `world invite` and `world seats`.
//!
//! The host makes a world, invites each player to a seat with an invite
//! code, and serves the world. Players join with `olive-drab join`, or
//! with any client that speaks the protocol
//! (`docs/reference/protocol.md`). The server's window says who comes
//! and goes, and never shows the world's log, so a host who also plays
//! sees only what their own seat shows.

use std::io::{self, BufRead, Write};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::Duration;

use olive_drab_server::folder::{self, Saved, readable_utc, real_now};
use olive_drab_server::seats::Seats;
use olive_drab_server::serve::{DEFAULT_PORT, Save, SeatState, Server, Setup};
use olive_drab_sim::clock;
use olive_drab_sim::units::Side;

use crate::Failure;
use crate::live::stopped_at;

/// Where a server listens unless told otherwise: on this computer only.
pub const DEFAULT_LISTEN: &str = "127.0.0.1:7820";

/// What `world serve` asks for.
#[derive(Debug, PartialEq)]
pub struct ServeArgs {
    pub folder: PathBuf,
    pub listen: String,
    pub accept_changes: bool,
}

/// What `world invite` asks for.
#[derive(Debug, PartialEq)]
pub struct InviteArgs {
    pub folder: PathBuf,
    pub what: Invite,
}

/// A new seat, or a new code for a seat.
#[derive(Debug, PartialEq)]
pub enum Invite {
    New {
        side: Side,
        units: Vec<String>,
        name: Option<String>,
    },
    Reopen {
        seat: String,
    },
}

/// `world invite`: adds a seat, or gives one a new invite code, and
/// prints the code.
pub fn invite(args: &InviteArgs, out: &mut impl Write) -> Result<(), Failure> {
    let saved = Saved::open(&args.folder)?;
    if folder::running(&args.folder) {
        return Err(Failure::Other(format!(
            "{} is running: if it is served, type invite in the window that serves it",
            args.folder.display()
        )));
    }
    let scenario = saved.scenario()?;
    let mut seats = Seats::load(&args.folder)?;
    let (name, code) = match &args.what {
        Invite::New { side, units, name } => {
            let (i, code) = seats.add(*side, units.clone(), name.clone())?;
            seats.check(&scenario)?;
            (seats.seats[i].name.clone(), code)
        }
        Invite::Reopen { seat } => (seat.clone(), seats.reopen(seat)?),
    };
    seats.save(&args.folder)?;
    let seat = seats
        .seats
        .iter()
        .find(|s| s.name == name)
        .expect("the seat is there");
    writeln!(
        out,
        "The seat {} ({}) in {} has the invite code {code}.",
        seat.name,
        commands(seat.side, &seat.units),
        scenario.name
    )?;
    if matches!(args.what, Invite::Reopen { .. }) {
        writeln!(out, "Its old code and token no longer work.")?;
    }
    writeln!(
        out,
        "The code works once. The player joins with: olive-drab join ws://ADDRESS:{DEFAULT_PORT} --invite {code}"
    )?;
    Ok(())
}

/// What a seat commands, in words: `NATO: N1, N2`, or `Russia: all units`.
fn commands(side: Side, units: &[String]) -> String {
    if units.is_empty() {
        format!("{side}: all units")
    } else {
        format!("{side}: {}", units.join(", "))
    }
}

/// `world seats`: lists a world's seats.
pub fn seats(folder: &std::path::Path, out: &mut impl Write) -> Result<(), Failure> {
    let saved = Saved::open(folder)?;
    let seats = Seats::load(folder)?;
    let states: Vec<SeatState> = seats
        .seats
        .iter()
        .map(|s| SeatState {
            name: s.name.clone(),
            side: s.side,
            units: s.units.clone(),
            state: s.state(),
            connected: false,
        })
        .collect();
    let name = saved.scenario()?.name;
    list(&name, &states, false, out)
}

/// Lists seats, with whether each is connected if the world is served.
fn list(
    world: &str,
    seats: &[SeatState],
    served: bool,
    out: &mut impl Write,
) -> Result<(), Failure> {
    if seats.is_empty() {
        writeln!(
            out,
            "{world} has no seats yet: add one with olive-drab world invite, or type invite here."
        )?;
        return Ok(());
    }
    writeln!(out, "Seats in {world}:")?;
    let width = seats
        .iter()
        .map(|s| s.name.chars().count())
        .max()
        .unwrap_or(0);
    let what: Vec<String> = seats.iter().map(|s| commands(s.side, &s.units)).collect();
    let what_width = what.iter().map(|w| w.chars().count()).max().unwrap_or(0);
    for (s, what) in seats.iter().zip(&what) {
        let here = if served && s.connected {
            ", connected"
        } else {
            ""
        };
        writeln!(
            out,
            "  {:<width$}  {what:<what_width$}  {}{here}",
            s.name, s.state
        )?;
    }
    Ok(())
}

const HOST_HELP: &str = "\
The server runs the world for its players. Type:
  seats                          list the seats: who holds each, or its
                                 invite code
  invite SIDE                    add a seat for every unit of a side, nato
                                 or russia, and print its invite code
  invite SIDE UNITS as NAME      add a seat for some units, such as
                                 invite nato N1 N2 N3 as A Company
  reopen NAME                    give a seat a new invite code; its old
                                 code and token stop working, and whoever
                                 holds it now is let go
  begin                          start the clock of a world that waits for
                                 it: its players can join and give their
                                 first orders before then
  quit                           stop the server; the world is saved
The world's log is never shown here: only who comes and goes.";

/// A line typed into the server's window.
#[derive(Debug, PartialEq)]
enum Host {
    Nothing,
    Help,
    Seats,
    Invite {
        side: Side,
        units: Vec<String>,
        name: Option<String>,
    },
    Reopen(String),
    Begin,
    Quit,
}

fn parse_host(line: &str) -> Result<Host, String> {
    let words: Vec<&str> = line.split_whitespace().collect();
    let Some(first) = words.first() else {
        return Ok(Host::Nothing);
    };
    match first.to_lowercase().as_str() {
        "help" | "?" => Ok(Host::Help),
        "seats" => Ok(Host::Seats),
        "begin" => Ok(Host::Begin),
        "quit" | "exit" => Ok(Host::Quit),
        "reopen" => {
            let name = words[1..].join(" ");
            if name.is_empty() {
                return Err("name the seat to reopen".into());
            }
            Ok(Host::Reopen(name))
        }
        "invite" => {
            let side = match words.get(1).map(|w| w.to_lowercase()).as_deref() {
                Some("nato") => Side::Nato,
                Some("russia") => Side::Russia,
                _ => return Err("invite takes a side: invite nato, or invite russia".into()),
            };
            let rest = &words[2..];
            let (units, name) = match rest.iter().position(|w| w.eq_ignore_ascii_case("as")) {
                Some(i) => {
                    let name = rest[i + 1..].join(" ");
                    if name.is_empty() {
                        return Err("give the seat's name after as".into());
                    }
                    (&rest[..i], Some(name))
                }
                None => (rest, None),
            };
            let units = units
                .iter()
                .flat_map(|w| w.split(','))
                .filter(|u| !u.is_empty())
                .map(str::to_string)
                .collect();
            Ok(Host::Invite { side, units, name })
        }
        other => Err(format!("\"{other}\" is not something the server does")),
    }
}

/// `world serve`: catches the world up, then runs it for its players
/// until `quit`.
pub fn serve(args: &ServeArgs, out: &mut impl Write) -> Result<(), Failure> {
    // Before anything is read or written: another program may be running
    // the world now.
    let _lock = folder::lock(&args.folder)?;
    let caught = folder::catch_up(&args.folder, args.accept_changes, real_now(), true)?;
    // Never the world's log, nor anything else of it that a seat's side
    // may not know: the host may play too.
    for note in &caught.host_notes {
        writeln!(out, "{note}")?;
    }
    let seats = Seats::load(&args.folder)?;
    let journal = caught.saved.journal()?;
    let name = caught.world.name().to_string();
    let mut began = caught.saved.began();
    let start = clock::format(caught.world.start());
    let server = Server::start(
        Setup {
            began: began.map(|t| t as f64),
            speed: caught.saved.speed(),
            world: caught.world,
            seats,
            save: Some(Save {
                folder: args.folder.clone(),
                journal,
            }),
        },
        &args.listen,
    )?;
    let addr = server.addr();
    writeln!(out)?;
    writeln!(out, "Serving {name} at ws://{addr}.")?;
    if addr.ip().is_loopback() {
        writeln!(
            out,
            "Only this computer can join. To let players on other computers join, serve it with --listen 0.0.0.0:{}, on a private network such as Tailscale.",
            addr.port()
        )?;
    }
    list(&name, &server.seats()?, true, out)?;
    match began {
        Some(began) if began as f64 <= real_now() => {}
        Some(began) => writeln!(
            out,
            "The world waits at {start}: it begins at {}. Type begin to begin it now.",
            readable_utc(began)
        )?,
        None => writeln!(
            out,
            "The world waits at {start} for you to type begin. Until then, players can join it and give their first orders."
        )?,
    }
    writeln!(out, "Type help for what the server takes.")?;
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
    loop {
        for note in server.notes().try_iter() {
            writeln!(out, "{note}")?;
        }
        out.flush()?;
        if !server.is_running() {
            server.stop()?;
            return Err(Failure::Other("the server stopped".into()));
        }
        let line = if open {
            match input.recv_timeout(Duration::from_millis(200)) {
                Ok(line) => line,
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => {
                    open = false;
                    writeln!(
                        out,
                        "No more input: the server runs on until it is stopped."
                    )?;
                    if began.is_none() {
                        writeln!(
                            out,
                            "Nobody can begin the world here now. To begin it, serve it again and type begin."
                        )?;
                    }
                    continue;
                }
            }
        } else {
            std::thread::sleep(Duration::from_millis(200));
            continue;
        };
        // What came while it waited goes first.
        for note in server.notes().try_iter() {
            writeln!(out, "{note}")?;
        }
        match parse_host(&line) {
            Ok(Host::Nothing) => {}
            Ok(Host::Help) => writeln!(out, "{HOST_HELP}")?,
            Ok(Host::Seats) => list(&name, &server.seats()?, true, out)?,
            Ok(Host::Invite { side, units, name }) => match server.invite(side, units, name) {
                Ok((seat, code)) => writeln!(
                    out,
                    "The seat {seat} has the invite code {code}. The player joins with: olive-drab join ws://ADDRESS:{} --invite {code}",
                    addr.port()
                )?,
                Err(e) => writeln!(out, "Refused: {e}.")?,
            },
            Ok(Host::Reopen(seat)) => match server.reopen(&seat) {
                Ok(code) => writeln!(
                    out,
                    "The seat {seat} has the new invite code {code}. Its old code and token no longer work."
                )?,
                Err(e) => writeln!(out, "Refused: {e}.")?,
            },
            // The server notes it when the clock starts.
            Ok(Host::Begin) => match server.begin() {
                Ok(at) => began = Some(at),
                Err(e) => writeln!(out, "Refused: {e}.")?,
            },
            Ok(Host::Quit) => {
                let at = clock::format(server.stop()?);
                let stopped = stopped_at(&at, began.is_some(), "world serve or world run");
                writeln!(out, "{stopped}")?;
                out.flush()?;
                return Ok(());
            }
            Err(e) => writeln!(out, "{e}. Type help for what the server takes.")?,
        }
    }
}

/// The address a server listens at, from what `--listen` says: an
/// address and port, or a port alone.
pub fn listen_arg(text: &str) -> Result<String, String> {
    if let Ok(port) = text.parse::<u16>() {
        return Ok(format!("127.0.0.1:{port}"));
    }
    text.parse::<SocketAddr>()
        .map(|a| a.to_string())
        .map_err(|_| {
            format!("\"{text}\" is not an address to listen at, such as 0.0.0.0:{DEFAULT_PORT}")
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_host_types_seats_and_invites() {
        assert_eq!(parse_host("  "), Ok(Host::Nothing));
        assert_eq!(parse_host("seats"), Ok(Host::Seats));
        assert_eq!(parse_host("begin"), Ok(Host::Begin));
        assert_eq!(
            parse_host("invite nato N1 N2,N3 as A Company"),
            Ok(Host::Invite {
                side: Side::Nato,
                units: vec!["N1".into(), "N2".into(), "N3".into()],
                name: Some("A Company".into()),
            })
        );
        assert_eq!(
            parse_host("invite Russia"),
            Ok(Host::Invite {
                side: Side::Russia,
                units: Vec::new(),
                name: None,
            })
        );
        assert_eq!(
            parse_host("reopen A Company"),
            Ok(Host::Reopen("A Company".into()))
        );
        assert!(parse_host("invite").is_err());
        assert!(parse_host("invite nato as").is_err());
        assert!(parse_host("dance").is_err());
        assert_eq!(listen_arg("7821"), Ok("127.0.0.1:7821".into()));
        assert_eq!(listen_arg("0.0.0.0:7820"), Ok("0.0.0.0:7820".into()));
        assert!(listen_arg("everywhere").is_err());
    }
}
