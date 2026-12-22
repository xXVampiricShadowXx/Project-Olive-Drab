// SPDX-License-Identifier: AGPL-3.0-or-later
//! `olive-drab`: runs a scenario headless and prints its event log, runs
//! a world live and saves it as it goes, serves a world to players over
//! the network and joins one, and answers questions about a map's ground
//! and the routes over it.
//!
//! ```text
//! olive-drab run <scenario.toml> [--seed N] [--side nato|russia] [--json FILE] [--replay FILE]
//! olive-drab world new <scenario.toml> <folder> [--speed N] [--begins TIME|wait] [--script all|none|nato|russia]
//! olive-drab world run <folder> [--side nato|russia] [--accept-changes]
//! olive-drab world show <folder> [--side nato|russia] [--json FILE] [--replay FILE] [--accept-changes]
//! olive-drab world serve <folder> [--listen ADDRESS] [--accept-changes]
//! olive-drab world invite <folder> nato|russia [--units N1,N2] [--name NAME]
//! olive-drab world invite <folder> --seat NAME
//! olive-drab world seats <folder>
//! olive-drab join <address> --invite CODE|--token TOKEN [--player NAME] [--bot] [--record FILE]
//! olive-drab solo <folder> [--scenario FILE] [--side nato|russia] [--speed N] [--accept-changes]
//! olive-drab at <grid reference> [--map DIR]
//! olive-drab between <grid reference> to <grid reference> [--eye M] [--target M] [--map DIR]
//! olive-drab route <grid reference> to <grid reference> [--as TYPE] [--via REF] [--weather KIND] [--map DIR] [--stats FILE]
//! olive-drab client-map [<map folder> [<out folder>]]
//! ```

mod client_map;
mod field;
mod ground;
mod host;
mod join;
mod live;
mod replay;
mod solo;

use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use olive_drab_sim::rules::ConditionKind;
use olive_drab_sim::units::Side;
use olive_drab_sim::{GameResult, Scenario, World, clock};
use olive_drab_terrain::query::EYE_M;

use olive_drab_server::client::Join;

use crate::client_map::ClientMapArgs;
use crate::field::RouteArgs;
use crate::host::{Invite, InviteArgs, ServeArgs};
use crate::join::JoinArgs;
use crate::live::{Begins, NewArgs, WorldArgs};
use crate::solo::SoloArgs;

const USAGE: &str = "\
Usage:
  olive-drab run <scenario.toml> [--seed N] [--side SIDE] [--json FILE] [--replay FILE]
      Run a scenario headless, from its start to its end, and print the
      event log. A scenario on sectors or on a terrain map both work.
  olive-drab world new <scenario.toml> <folder> [options]
      Make a world in a folder of its own: it plays a scenario on a
      terrain map live, a second of world time to each real second, and
      saves as it goes.
  olive-drab world run <folder> [--side SIDE] [--accept-changes]
      Run a world: catch it up to now, then print what happens as it
      happens and take orders typed one a line. Type help there for how to
      write them, and quit to stop. Its clock runs on while nothing runs
      it, and the next run catches it up.
  olive-drab world show <folder> [options]
      Catch a world up to now, and print its log, its units and its
      objectives, as run does for a scenario. It changes nothing.
  olive-drab world serve <folder> [--listen ADDRESS] [--accept-changes]
      Serve a world to its players over the network: catch it up, then
      run it for the players who join, each in a seat on one side. The
      window says who comes and goes, never what happens in the world.
      Type help there for what it takes, and quit to stop.
  olive-drab world invite <folder> <side> [--units UNITS] [--name NAME]
      Add a seat to a world, for a side's units, and print its invite
      code. A player joins with the code once.
  olive-drab world invite <folder> --seat NAME
      Give a seat a new invite code; its old code and token stop working.
  olive-drab world seats <folder>
      List a world's seats: who holds each, or its invite code.
  olive-drab join <address> --invite CODE [--player NAME] [--bot] [--record FILE]
  olive-drab join <address> --token TOKEN [--bot] [--record FILE]
      Join a served world, at an address such as ws://100.64.0.7:7820:
      take a seat with an invite code the first time, and with the token
      the server gives for it after that. Print what the seat's side
      learns as it learns it, and send the orders typed for the seat's
      units. Type help there for how to write them, and quit to leave.
  olive-drab solo <folder> [--scenario FILE] [--side SIDE] [options]
      Run a world for one player against the scenario's script, as the
      desktop client does for you when you play alone there. It makes the
      world if the folder holds none, says where to join it in lines of
      JSON, and takes begin and quit, one a line.
  olive-drab at <grid reference> [--map DIR]
      Say what is at a point of a map: the ground's height and slope, what
      covers it, any building or water, and the roads, sites and places
      nearby.
  olive-drab between <grid reference> to <grid reference> [options]
      Say what lies on the straight line between two points: its length
      and bearing, the ground and cover along it, what it crosses, and
      whether the first point can see the second.
  olive-drab route <grid reference> to <grid reference> [options]
      Find the way a type of unit would take from one point to the other,
      and how long it takes: where it crosses rivers and lakes, and the
      ground it covers on the way.
  olive-drab client-map [<map folder> [<out folder>]]
      Write a terrain map's files for the desktop client to draw: its
      cover, its relief and its features. The default map is
      data/map/sejny, and the default out folder is client/map/ and the
      map's folder name, such as client/map/sejny.

A grid reference is an MGRS reference such as 34U FE 5361 9783, with 1 to
5 digits each way. Inside one map the zone and band can be left out, as
in FE 5361 9783, and no quotes are needed.

Options for run:
  --seed N       Use seed N instead of the scenario's own seed.
  --side SIDE    Show only what one commander sees: nato or russia.
                 Without it, the whole master record is shown.
  --json FILE    Also write the shown log to FILE as JSON Lines.
  --replay FILE  For a scenario on a terrain map: also write FILE, a web
                 page that plays the run back on the map. With --side,
                 it holds only what that commander sees.

Options for world:
  --speed N      For new: N world seconds to each real second. The
                 default is 1.
  --begins TIME  For new: the real moment the scenario's start time comes,
                 such as 2026-12-08T08:00:00+01:00. The default is now.
                 With wait, the world waits at its start until you type
                 begin where it is served or run: its players can join it
                 and give their first orders before then.
  --script SIDES For new: whose scripted orders the world plays: all, the
                 default, none, nato or russia. Leave out a side that
                 players command.
  --side SIDE    Show only what one commander sees: nato or russia. For
                 run, take orders only for that side.
  --accept-changes
                 Carry on when the world's history has changed since it
                 ran, because the engine, the map or the rules changed:
                 its orders play out as the world now plays them. For run
                 and serve, the journal is written again to match.
  --json FILE    For show: as for run.
  --replay FILE  For show: as for run, up to now.
  --listen ADDRESS
                 For serve: where to take connections, as ADDRESS:PORT,
                 or a port alone. The default, 127.0.0.1:7820, takes them
                 from this computer only. 0.0.0.0:7820 takes them from
                 every network the computer is on: use it only on a
                 private network, such as Tailscale.
  --units UNITS  For invite: the units the seat commands, such as
                 N1,N2,N3. The default is every unit of the side.
  --name NAME    For invite: the seat's name. The default is the side and
                 a number, such as NATO 1.
  --seat NAME    For invite: give this seat a new invite code.

Options for join:
  --invite CODE  The invite code the host gave, such as QF7M-2KXD-9TWB.
  --token TOKEN  The token the server gave for the code, to take the seat
                 again.
  --player NAME  Your name, for the host's list of seats.
  --bot          Let a bot play the seat until the world ends, then say
                 what it did.
  --record FILE  Also write every message from the server to FILE, one
                 JSON object a line.

Options for solo:
  --scenario FILE
                 The scenario a new world plays. For a world made before,
                 where its scenario's file is now, if it moved.
  --side SIDE    The player's side in a new world: nato or russia. The
                 script commands the other.
  --speed N      For a new world: as for world.
  --accept-changes
                 As for world.

Options for at and between:
  --map DIR      The map to read: a terrain package folder. The default
                 is data/map/sejny, from the repository's top folder.
  --eye M        For between: the eye's height above the ground at the
                 first point, in metres. The default is 1.7, a standing
                 person.
  --target M     For between: the height above the ground the eye looks
                 at, at the second point, in metres. The default is 1.7.

Options for route:
  --as TYPE      The unit type, from the stats file, such as infantry,
                 truck or tank. The default is infantry.
  --via REF      A grid reference to pass on the way. Give it more than
                 once to pass several, in order.
  --weather KIND heavy_rain or poor_visibility. The default is clear.
  --map DIR      The map, as for at and between.
  --stats FILE   The unit and terrain stats. The default is
                 data/rules/stats.toml, from the repository's top folder.

  -h, --help     Show this help.";

/// The map the ground questions read unless `--map` names another.
const DEFAULT_MAP: &str = "data/map/sejny";
/// The stats `route` reads unless `--stats` names another file.
const DEFAULT_STATS: &str = "data/rules/stats.toml";

/// What the command line asks for.
#[derive(Debug, PartialEq)]
enum Command {
    Help,
    Run(RunArgs),
    At {
        map: PathBuf,
        reference: String,
    },
    Between {
        map: PathBuf,
        from: String,
        to: String,
        eye_m: f64,
        target_m: f64,
    },
    Route(RouteArgs),
    ClientMap(ClientMapArgs),
    WorldNew(NewArgs),
    WorldRun(WorldArgs),
    WorldShow(WorldArgs),
    WorldServe(ServeArgs),
    WorldInvite(InviteArgs),
    WorldSeats(PathBuf),
    Join(JoinArgs),
    Solo(SoloArgs),
}

#[derive(Debug, PartialEq)]
struct RunArgs {
    scenario: PathBuf,
    seed: Option<u64>,
    side: Option<Side>,
    json: Option<PathBuf>,
    replay: Option<PathBuf>,
}

/// Reads the command line.
fn parse_args(mut args: impl Iterator<Item = String>) -> Result<Command, String> {
    let command = args.next().ok_or("no command given")?;
    match command.as_str() {
        "-h" | "--help" | "help" => Ok(Command::Help),
        "run" => parse_run(args),
        "at" | "between" => parse_ground(&command, args),
        "route" => parse_route(args),
        "client-map" => parse_client_map(args),
        "world" => parse_world(args),
        "join" => parse_join(args),
        "solo" => parse_solo(args),
        other => Err(format!("unknown command \"{other}\"")),
    }
}

/// Reads `--side`'s value.
fn side_arg(value: Option<String>) -> Result<Side, String> {
    let value = value.ok_or("--side needs nato or russia")?;
    match value.as_str() {
        "nato" => Ok(Side::Nato),
        "russia" => Ok(Side::Russia),
        _ => Err(format!("\"{value}\" is not a side; use nato or russia")),
    }
}

/// Reads `--speed`'s value.
fn speed_arg(value: Option<String>) -> Result<u32, String> {
    let value = value.ok_or("--speed needs a number")?;
    value
        .parse()
        .ok()
        .filter(|s| *s >= 1)
        .ok_or(format!("\"{value}\" is not a speed: a whole number from 1"))
}

/// Reads `--script`'s value: the sides whose scripted orders a world
/// plays, `None` for every side's.
fn script_arg(value: Option<String>) -> Result<Option<Vec<Side>>, String> {
    let value = value.ok_or("--script needs all, none, nato or russia")?;
    match value.as_str() {
        "all" => Ok(None),
        "none" => Ok(Some(Vec::new())),
        "nato" => Ok(Some(vec![Side::Nato])),
        "russia" => Ok(Some(vec![Side::Russia])),
        _ => Err(format!(
            "\"{value}\" is not whose script to play: use all, none, nato or russia"
        )),
    }
}

/// Reads `world new`, `run`, `show`, `serve`, `invite` and `seats`.
fn parse_world(mut args: impl Iterator<Item = String>) -> Result<Command, String> {
    let what = args
        .next()
        .ok_or("give world new, world run, world show, world serve, world invite or world seats")?;
    let mut paths = Vec::new();
    let (mut speed, mut begins, mut scripted) = (1, Begins::Now, None);
    let (mut side, mut accept_changes, mut json, mut replay) = (None, false, None, None);
    let mut listen = host::DEFAULT_LISTEN.to_string();
    let (mut units, mut name, mut seat) = (Vec::new(), None, None);
    let file = |value: Option<String>, option: &str| {
        value
            .map(PathBuf::from)
            .ok_or(format!("{option} needs a file name"))
    };
    match what.as_str() {
        "-h" | "--help" => return Ok(Command::Help),
        "new" | "run" | "show" | "serve" | "invite" | "seats" => {}
        other => {
            return Err(format!(
                "unknown world command \"{other}\"; use new, run, show, serve, invite or seats"
            ));
        }
    }
    while let Some(arg) = args.next() {
        match (what.as_str(), arg.as_str()) {
            (_, "-h" | "--help") => return Ok(Command::Help),
            ("new", "--speed") => speed = speed_arg(args.next())?,
            ("new", "--begins") => {
                let value = args
                    .next()
                    .ok_or("--begins needs a time, such as 2026-12-08T08:00:00+01:00, or wait")?;
                begins = match value.as_str() {
                    "wait" => Begins::OnceToldTo,
                    _ => Begins::At(value),
                };
            }
            ("new", "--script") => scripted = script_arg(args.next())?,
            ("run" | "show", "--side") => side = Some(side_arg(args.next())?),
            ("run" | "show" | "serve", "--accept-changes") => accept_changes = true,
            ("show", "--json") => json = Some(file(args.next(), "--json")?),
            ("show", "--replay") => replay = Some(file(args.next(), "--replay")?),
            ("serve", "--listen") => {
                let value = args
                    .next()
                    .ok_or("--listen needs an address, such as 0.0.0.0:7820")?;
                listen = host::listen_arg(&value)?;
            }
            ("invite", "--units") => {
                let value = args.next().ok_or("--units needs units, such as N1,N2,N3")?;
                units.extend(
                    value
                        .split(|c: char| c == ',' || c.is_whitespace())
                        .filter(|u| !u.is_empty())
                        .map(String::from),
                );
            }
            ("invite", "--name") => name = Some(args.next().ok_or("--name needs the seat's name")?),
            ("invite", "--seat") => seat = Some(args.next().ok_or("--seat needs a seat's name")?),
            (_, other) if other.starts_with('-') => {
                return Err(format!("unknown option \"{other}\" for world {what}"));
            }
            (_, path) => paths.push(path.to_string()),
        }
    }
    if what == "new" {
        let [scenario, folder]: [String; 2] = paths
            .try_into()
            .map_err(|_| "world new needs a scenario file and a folder for the world")?;
        return Ok(Command::WorldNew(NewArgs {
            scenario: PathBuf::from(scenario),
            folder: PathBuf::from(folder),
            speed,
            begins,
            scripted,
        }));
    }
    if what == "invite" {
        let mut paths = paths.into_iter();
        let folder = paths
            .next()
            .ok_or("world invite needs a world's folder, then a side")?;
        let side_word = paths.next();
        if paths.next().is_some() {
            return Err("world invite takes a world's folder and a side, and no more".into());
        }
        let what = match (side_word, seat) {
            (Some(word), None) => Invite::New {
                side: side_arg(Some(word))?,
                units,
                name,
            },
            (None, Some(seat)) if units.is_empty() && name.is_none() => Invite::Reopen { seat },
            (None, Some(_)) => {
                return Err(
                    "--seat gives a seat a new invite code; --units and --name go with a side, for a new seat"
                        .into(),
                );
            }
            (None, None) => {
                return Err(
                    "world invite needs a side, nato or russia, for a new seat, or --seat and a seat's name"
                        .into(),
                );
            }
            (Some(_), Some(_)) => {
                return Err(
                    "give world invite a side for a new seat, or --seat for a new code: not both"
                        .into(),
                );
            }
        };
        return Ok(Command::WorldInvite(InviteArgs {
            folder: PathBuf::from(folder),
            what,
        }));
    }
    let [folder]: [String; 1] = paths
        .try_into()
        .map_err(|_| format!("world {what} needs one world's folder"))?;
    let folder = PathBuf::from(folder);
    Ok(match what.as_str() {
        "serve" => Command::WorldServe(ServeArgs {
            folder,
            listen,
            accept_changes,
        }),
        "seats" => Command::WorldSeats(folder),
        _ => {
            let args = WorldArgs {
                folder,
                side,
                accept_changes,
                json,
                replay,
            };
            if what == "run" {
                Command::WorldRun(args)
            } else {
                Command::WorldShow(args)
            }
        }
    })
}

/// Reads `client-map`: the map's folder, then where to write, both left
/// out for the defaults.
fn parse_client_map(args: impl Iterator<Item = String>) -> Result<Command, String> {
    let mut paths = Vec::new();
    for arg in args {
        match arg.as_str() {
            "-h" | "--help" => return Ok(Command::Help),
            other if other.starts_with('-') => {
                return Err(format!("unknown option \"{other}\" for client-map"));
            }
            path => paths.push(PathBuf::from(path)),
        }
    }
    let mut paths = paths.into_iter();
    let map = paths.next().unwrap_or_else(|| PathBuf::from(DEFAULT_MAP));
    let out = paths.next();
    if paths.next().is_some() {
        return Err("client-map takes a map's folder and a folder to write to, and no more".into());
    }
    Ok(Command::ClientMap(ClientMapArgs { map, out }))
}

/// Reads `join`.
fn parse_join(mut args: impl Iterator<Item = String>) -> Result<Command, String> {
    let (mut address, mut invite, mut token, mut player) = (None, None, None, None);
    let (mut bot, mut record) = (false, None);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => return Ok(Command::Help),
            "--invite" => invite = Some(args.next().ok_or("--invite needs the invite code")?),
            "--token" => token = Some(args.next().ok_or("--token needs the token")?),
            "--player" => player = Some(args.next().ok_or("--player needs your name")?),
            "--bot" => bot = true,
            "--record" => {
                record = Some(PathBuf::from(
                    args.next().ok_or("--record needs a file name")?,
                ));
            }
            other if other.starts_with('-') => {
                return Err(format!("unknown option \"{other}\" for join"));
            }
            word => {
                if address.replace(word.to_string()).is_some() {
                    return Err("give join one server's address".into());
                }
            }
        }
    }
    let address = address.ok_or("join needs the server's address, such as ws://100.64.0.7:7820")?;
    let how = match (invite, token) {
        (Some(code), None) => Join::Invite(code),
        (None, Some(token)) => Join::Token(token),
        _ => {
            return Err(
                "join with --invite CODE the first time, or --token TOKEN after it: one of them"
                    .into(),
            );
        }
    };
    Ok(Command::Join(JoinArgs {
        address,
        how,
        player,
        bot,
        record,
    }))
}

/// Reads `solo`.
fn parse_solo(mut args: impl Iterator<Item = String>) -> Result<Command, String> {
    let (mut folder, mut scenario, mut side) = (None, None, None);
    let (mut speed, mut accept_changes) = (1, false);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => return Ok(Command::Help),
            "--scenario" => {
                let value = args.next().ok_or("--scenario needs a scenario file")?;
                scenario = Some(PathBuf::from(value));
            }
            "--side" => side = Some(side_arg(args.next())?),
            "--speed" => speed = speed_arg(args.next())?,
            "--accept-changes" => accept_changes = true,
            other if other.starts_with('-') => {
                return Err(format!("unknown option \"{other}\" for solo"));
            }
            path => {
                if folder.replace(PathBuf::from(path)).is_some() {
                    return Err("give solo one world's folder".into());
                }
            }
        }
    }
    Ok(Command::Solo(SoloArgs {
        folder: folder.ok_or("solo needs a folder for the world")?,
        scenario,
        side,
        speed,
        accept_changes,
    }))
}

fn parse_run(mut args: impl Iterator<Item = String>) -> Result<Command, String> {
    let (mut scenario, mut seed, mut side, mut json, mut replay) = (None, None, None, None, None);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => return Ok(Command::Help),
            "--seed" => {
                let value = args.next().ok_or("--seed needs a number")?;
                seed = Some(
                    value
                        .parse()
                        .map_err(|_| format!("\"{value}\" is not a seed number"))?,
                );
            }
            "--side" => side = Some(side_arg(args.next())?),
            "--json" => {
                json = Some(PathBuf::from(
                    args.next().ok_or("--json needs a file name")?,
                ))
            }
            "--replay" => {
                replay = Some(PathBuf::from(
                    args.next().ok_or("--replay needs a file name")?,
                ))
            }
            other if other.starts_with('-') => return Err(format!("unknown option \"{other}\"")),
            path => {
                if scenario.replace(PathBuf::from(path)).is_some() {
                    return Err("give only one scenario file".into());
                }
            }
        }
    }
    let scenario = scenario.ok_or("no scenario file given")?;
    Ok(Command::Run(RunArgs {
        scenario,
        seed,
        side,
        json,
        replay,
    }))
}

/// Reads `route`. As with `between`, grid references need no quotes; a
/// `--via` reference runs to the next option or `to`.
fn parse_route(args: impl Iterator<Item = String>) -> Result<Command, String> {
    let mut map = PathBuf::from(DEFAULT_MAP);
    let mut stats = PathBuf::from(DEFAULT_STATS);
    let mut kind = "infantry".to_string();
    let mut weather = None;
    let mut via: Vec<String> = Vec::new();
    let mut words: [Vec<String>; 2] = [Vec::new(), Vec::new()];
    let mut part = 0;
    let mut in_via = false;
    let mut args = args.peekable();
    while let Some(arg) = args.next() {
        let mut value = |name: &str, what: &str| {
            args.next()
                .filter(|v| !v.starts_with("--"))
                .ok_or(format!("{name} needs {what}"))
        };
        match arg.as_str() {
            "-h" | "--help" => return Ok(Command::Help),
            "--map" => map = PathBuf::from(value("--map", "a folder")?),
            "--stats" => stats = PathBuf::from(value("--stats", "a file")?),
            "--as" => kind = value("--as", "a unit type, such as truck")?,
            "--weather" => {
                let w = value("--weather", "heavy_rain or poor_visibility")?;
                weather = match w.as_str() {
                    "clear" => None,
                    "heavy_rain" | "heavy-rain" => Some(ConditionKind::HeavyRain),
                    "poor_visibility" | "poor-visibility" => Some(ConditionKind::PoorVisibility),
                    _ => {
                        return Err(format!(
                            "\"{w}\" is not a weather; use heavy_rain or poor_visibility"
                        ));
                    }
                };
            }
            "--via" => {
                via.push(String::new());
                in_via = true;
                continue;
            }
            other if other.starts_with("--") => {
                return Err(format!("unknown option \"{other}\" for route"));
            }
            word if word.eq_ignore_ascii_case("to") => {
                if part == 1 {
                    return Err("give \"to\" only once".into());
                }
                part = 1;
            }
            word if in_via => {
                let last = via.last_mut().expect("--via pushed one");
                if !last.is_empty() {
                    last.push(' ');
                }
                last.push_str(word);
                continue;
            }
            word => words[part].push(word.to_string()),
        }
        in_via = false;
    }
    if via.iter().any(String::is_empty) {
        return Err("--via needs a grid reference".into());
    }
    let [from, to] = words.map(|w| w.join(" "));
    if from.is_empty() || to.is_empty() {
        return Err("give two grid references, with \"to\" between them".into());
    }
    Ok(Command::Route(RouteArgs {
        map,
        stats,
        from,
        via,
        to,
        kind,
        weather,
    }))
}

/// Reads `at` and `between`. A grid reference may come as one argument or
/// as several words, so `FE 5361 9783` needs no quotes.
fn parse_ground(command: &str, mut args: impl Iterator<Item = String>) -> Result<Command, String> {
    let mut map = PathBuf::from(DEFAULT_MAP);
    let (mut eye_m, mut target_m) = (EYE_M, EYE_M);
    let mut words: [Vec<String>; 2] = [Vec::new(), Vec::new()];
    let mut part = 0;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => return Ok(Command::Help),
            "--map" => map = PathBuf::from(args.next().ok_or("--map needs a folder")?),
            "--eye" | "--target" if command == "between" => {
                let value = args
                    .next()
                    .ok_or(format!("{arg} needs a height in metres"))?;
                let height = value
                    .parse::<f64>()
                    .ok()
                    .filter(|h| (0.0..=1_000.0).contains(h))
                    .ok_or(format!("\"{value}\" is not a height from 0 to 1000 metres"))?;
                if arg == "--eye" {
                    eye_m = height;
                } else {
                    target_m = height;
                }
            }
            other if other.starts_with("--") => {
                return Err(format!("unknown option \"{other}\" for {command}"));
            }
            word if command == "between" && word.eq_ignore_ascii_case("to") => {
                if part == 1 {
                    return Err("give \"to\" only once".into());
                }
                part = 1;
            }
            word => words[part].push(word.to_string()),
        }
    }
    let [first, second] = words.map(|w| w.join(" "));
    if command == "at" {
        if first.is_empty() {
            return Err("no grid reference given".into());
        }
        return Ok(Command::At {
            map,
            reference: first,
        });
    }
    if first.is_empty() || second.is_empty() {
        return Err("give two grid references, with \"to\" between them".into());
    }
    Ok(Command::Between {
        map,
        from: first,
        to: second,
        eye_m,
        target_m,
    })
}

fn main() -> ExitCode {
    let command = match parse_args(std::env::args().skip(1)) {
        Ok(Command::Help) => {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Ok(command) => command,
        Err(e) => {
            eprintln!("error: {e}\n\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    let mut out = BufWriter::new(io::stdout().lock());
    let done = match &command {
        Command::Run(args) => run(args, &mut out),
        Command::At { map, reference } => ground::at(map, reference, &mut out),
        Command::Between {
            map,
            from,
            to,
            eye_m,
            target_m,
        } => ground::between(map, from, to, *eye_m, *target_m, &mut out),
        Command::Route(args) => field::route(args, &mut out),
        Command::ClientMap(args) => client_map::client_map(args, &mut out),
        Command::WorldNew(args) => live::new(args, &mut out),
        Command::WorldRun(args) => live::run(args, &mut out),
        Command::WorldShow(args) => live::show(args, &mut out),
        Command::WorldServe(args) => host::serve(args, &mut out),
        Command::WorldInvite(args) => host::invite(args, &mut out),
        Command::WorldSeats(folder) => host::seats(folder, &mut out),
        Command::Join(args) => join::join(args, &mut out),
        Command::Solo(args) => solo::solo(args, &mut out),
        Command::Help => Ok(()),
    }
    .and_then(|()| out.flush().map_err(Failure::Io));
    match done {
        Ok(()) => ExitCode::SUCCESS,
        // Output piped into a program that stopped reading, such as `head`.
        Err(Failure::Io(e)) if e.kind() == io::ErrorKind::BrokenPipe => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

#[derive(Debug)]
enum Failure {
    Io(io::Error),
    /// A world's history changed since it ran, which whoever opens it can
    /// accept.
    Changed(String),
    Other(String),
}

impl From<io::Error> for Failure {
    fn from(e: io::Error) -> Failure {
        Failure::Io(e)
    }
}

impl From<olive_drab_server::Error> for Failure {
    fn from(e: olive_drab_server::Error) -> Failure {
        if e.is_changed_history() {
            Failure::Changed(e.to_string())
        } else {
            Failure::Other(e.to_string())
        }
    }
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Failure::Io(e) => write!(f, "{e}"),
            Failure::Changed(text) | Failure::Other(text) => f.write_str(text),
        }
    }
}

fn run(args: &RunArgs, out: &mut impl Write) -> Result<(), Failure> {
    if field::is_terrain_scenario(&args.scenario)? {
        return field::run(args, out);
    }
    if args.replay.is_some() {
        return Err(Failure::Other(
            "--replay works only for a scenario on a terrain map".into(),
        ));
    }
    let scenario = Scenario::load(&args.scenario).map_err(|e| Failure::Other(e.to_string()))?;
    let mut world = World::from_scenario(scenario, args.seed);
    let outcome = world.run();
    let view = world.view(args.side);

    let whose = match args.side {
        Some(side) => format!("what the {side} commander sees"),
        None => "the master record".to_string(),
    };
    writeln!(out, "{}: {whose}, seed {}", world.name(), world.seed())?;
    writeln!(out)?;
    for entry in &view {
        writeln!(
            out,
            "{}  {:<7} {}",
            entry.time,
            entry.to.label(),
            entry.text
        )?;
    }

    writeln!(out)?;
    writeln!(out, "Units at {}:", clock::format(outcome.ended_at))?;
    writeln!(
        out,
        "  Unit  Side    Sector  Strength   Readiness   Position     Posture"
    )?;
    for unit in world
        .units()
        .filter(|u| args.side.is_none_or(|s| u.side == s))
    {
        writeln!(
            out,
            "  {:<5} {:<7} {:<7} {:<10} {:<11} {:<12} {}",
            unit.id,
            unit.side.label(),
            unit.sector,
            unit.strength.label(),
            unit.readiness.label(),
            unit.preparation.label(),
            unit.posture.label()
        )?;
    }

    writeln!(out)?;
    let result = match outcome.result {
        GameResult::Win(side) => format!("{side} wins"),
        GameResult::Draw => "draw".to_string(),
        GameResult::NoWinner => "no winner".to_string(),
    };
    writeln!(
        out,
        "Result: {result}. The town is {}.",
        outcome.town.label()
    )?;
    if let Some(narrative) = &outcome.stronger_position {
        writeln!(out, "{narrative}")?;
    }
    let s = outcome.stats;
    writeln!(
        out,
        "Contacts: {}. Exchanges: {}. Rule gaps: {}.",
        s.contacts, s.exchanges, s.rule_gaps
    )?;

    if let Some(path) = &args.json {
        let file = File::create(path)
            .map_err(|e| Failure::Other(format!("could not create {}: {e}", path.display())))?;
        let mut file = BufWriter::new(file);
        for entry in &view {
            let line = serde_json::to_string(entry).map_err(|e| Failure::Other(e.to_string()))?;
            writeln!(file, "{line}")?;
        }
        file.flush()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(line: &str) -> Result<Command, String> {
        parse_args(line.split_whitespace().map(String::from))
    }

    #[test]
    fn grid_references_need_no_quotes() {
        assert_eq!(
            parse("at FE 5361 9783").unwrap(),
            Command::At {
                map: PathBuf::from(DEFAULT_MAP),
                reference: "FE 5361 9783".into(),
            }
        );
        assert_eq!(
            parse("between 34U FE 53 97 to FE5400097900 --eye 12 --map maps/x").unwrap(),
            Command::Between {
                map: PathBuf::from("maps/x"),
                from: "34U FE 53 97".into(),
                to: "FE5400097900".into(),
                eye_m: 12.0,
                target_m: EYE_M,
            }
        );
    }

    #[test]
    fn bad_ground_questions_say_why() {
        assert!(parse("at").unwrap_err().contains("no grid reference"));
        assert!(parse("between FE 53 97").unwrap_err().contains("\"to\""));
        assert!(parse("between FE 53 97 to").unwrap_err().contains("\"to\""));
        assert!(
            parse("between FE 53 97 to FE 54 97 --eye -3")
                .unwrap_err()
                .contains("0 to 1000")
        );
        assert!(parse("at FE 53 97 --eye 3").unwrap_err().contains("--eye"));
    }

    #[test]
    fn run_still_reads_its_options() {
        let Command::Run(args) = parse("run day1.toml --seed 7 --side nato").unwrap() else {
            panic!("not a run");
        };
        assert_eq!(args.seed, Some(7));
        assert_eq!(args.side, Some(Side::Nato));
        assert_eq!(args.replay, None);
        assert_eq!(parse("run --help").unwrap(), Command::Help);

        let Command::Run(args) = parse("run sejny.toml --side russia --replay r.html").unwrap()
        else {
            panic!("not a run");
        };
        assert_eq!(args.replay, Some(PathBuf::from("r.html")));
        assert!(
            parse("run sejny.toml --replay")
                .unwrap_err()
                .contains("--replay")
        );
    }

    #[test]
    fn world_reads_its_folder_and_options() {
        assert_eq!(
            parse("world new data/scenarios/sejny-day.toml worlds/sejny --speed 60 --begins 2026-12-08T08:00:00+01:00").unwrap(),
            Command::WorldNew(NewArgs {
                scenario: PathBuf::from("data/scenarios/sejny-day.toml"),
                folder: PathBuf::from("worlds/sejny"),
                speed: 60,
                begins: Begins::At("2026-12-08T08:00:00+01:00".into()),
                scripted: None,
            })
        );
        let Command::WorldNew(args) = parse("world new day.toml w --begins wait").unwrap() else {
            panic!("not a new world");
        };
        assert_eq!((args.speed, args.begins), (1, Begins::OnceToldTo));
        assert_eq!(
            parse("world run worlds/sejny --side russia").unwrap(),
            Command::WorldRun(WorldArgs {
                folder: PathBuf::from("worlds/sejny"),
                side: Some(Side::Russia),
                accept_changes: false,
                json: None,
                replay: None,
            })
        );
        let Command::WorldShow(args) =
            parse("world show --accept-changes worlds/sejny --replay r.html").unwrap()
        else {
            panic!("not a show");
        };
        assert!(args.accept_changes);
        assert_eq!(args.replay, Some(PathBuf::from("r.html")));

        let error = |line: &str| parse(line).unwrap_err();
        assert!(error("world").contains("world serve, world invite or world seats"));
        assert!(error("world start x").contains("\"start\""));
        assert!(error("world new day.toml").contains("a scenario file and a folder"));
        assert!(error("world new day.toml w --speed 0").contains("\"0\" is not a speed"));
        assert!(error("world run").contains("one world's folder"));
        assert!(error("world run a b").contains("one world's folder"));
        assert!(error("world run w --replay r.html").contains("\"--replay\" for world run"));
        assert!(error("world new day.toml w --side nato").contains("\"--side\" for world new"));
        assert_eq!(parse("world run --help").unwrap(), Command::Help);
    }

    #[test]
    fn solo_reads_its_folder_and_options() {
        let world = |scenario: Option<&str>, side, speed, accept_changes| {
            Command::Solo(SoloArgs {
                folder: PathBuf::from("worlds/mine"),
                scenario: scenario.map(PathBuf::from),
                side,
                speed,
                accept_changes,
            })
        };
        assert_eq!(
            parse("solo worlds/mine --scenario day.toml --side russia --speed 60").unwrap(),
            world(Some("day.toml"), Some(Side::Russia), 60, false)
        );
        assert_eq!(
            parse("solo --accept-changes worlds/mine").unwrap(),
            world(None, None, 1, true)
        );
        assert_eq!(parse("solo --help").unwrap(), Command::Help);
        let error = |line: &str| parse(line).unwrap_err();
        assert!(error("solo").contains("a folder for the world"));
        assert!(error("solo a b").contains("one world's folder"));
        assert!(error("solo a --speed 0").contains("\"0\" is not a speed"));
        assert!(error("solo a --side blue").contains("\"blue\" is not a side"));
        assert!(error("solo a --listen 7820").contains("\"--listen\" for solo"));
    }

    #[test]
    fn world_reads_serve_invite_and_seats() {
        let folder = || PathBuf::from("worlds/sejny");
        assert_eq!(
            parse("world serve worlds/sejny").unwrap(),
            Command::WorldServe(ServeArgs {
                folder: folder(),
                listen: host::DEFAULT_LISTEN.into(),
                accept_changes: false,
            })
        );
        assert_eq!(
            parse("world serve worlds/sejny --listen 0.0.0.0:7821 --accept-changes").unwrap(),
            Command::WorldServe(ServeArgs {
                folder: folder(),
                listen: "0.0.0.0:7821".into(),
                accept_changes: true,
            })
        );
        assert_eq!(
            parse("world invite worlds/sejny nato --units N1,N2 --units N3 --name A").unwrap(),
            Command::WorldInvite(InviteArgs {
                folder: folder(),
                what: Invite::New {
                    side: Side::Nato,
                    units: vec!["N1".into(), "N2".into(), "N3".into()],
                    name: Some("A".into()),
                },
            })
        );
        assert_eq!(
            parse("world invite worlds/sejny --seat A").unwrap(),
            Command::WorldInvite(InviteArgs {
                folder: folder(),
                what: Invite::Reopen { seat: "A".into() },
            })
        );
        assert_eq!(
            parse("world seats worlds/sejny").unwrap(),
            Command::WorldSeats(folder())
        );
        let scripted = |line: &str| match parse(line).unwrap() {
            Command::WorldNew(args) => args.scripted,
            other => panic!("not a new world: {other:?}"),
        };
        assert_eq!(scripted("world new day.toml w"), None);
        assert_eq!(scripted("world new day.toml w --script all"), None);
        assert_eq!(scripted("world new day.toml w --script none"), Some(vec![]));
        assert_eq!(
            scripted("world new day.toml w --script russia"),
            Some(vec![Side::Russia])
        );

        let error = |line: &str| parse(line).unwrap_err();
        assert!(error("world invite w").contains("needs a side"));
        assert!(error("world invite w nato --seat A").contains("not both"));
        assert!(error("world invite w --seat A --name B").contains("go with a side"));
        assert!(error("world invite w elves").contains("\"elves\" is not a side"));
        assert!(error("world invite w nato x").contains("and no more"));
        assert!(error("world serve w --listen everywhere").contains("\"everywhere\""));
        assert!(error("world serve w --side nato").contains("\"--side\" for world serve"));
        assert!(error("world new d w --script some").contains("\"some\" is not whose script"));
        assert!(error("world seats").contains("one world's folder"));
    }

    #[test]
    fn join_reads_its_address_and_seat() {
        assert_eq!(
            parse("join ws://100.64.0.7:7820 --invite QF7M-2KXD-9TWB --player Alex").unwrap(),
            Command::Join(JoinArgs {
                address: "ws://100.64.0.7:7820".into(),
                how: Join::Invite("QF7M-2KXD-9TWB".into()),
                player: Some("Alex".into()),
                bot: false,
                record: None,
            })
        );
        let Command::Join(args) =
            parse("join 127.0.0.1:7820 --token abc --bot --record r.jsonl").unwrap()
        else {
            panic!("not a join");
        };
        assert_eq!(args.how, Join::Token("abc".into()));
        assert!(args.bot);
        assert_eq!(args.record, Some(PathBuf::from("r.jsonl")));

        let error = |line: &str| parse(line).unwrap_err();
        assert!(error("join --invite X").contains("the server's address"));
        assert!(error("join a b --invite X").contains("one server's address"));
        assert!(error("join a").contains("one of them"));
        assert!(error("join a --invite X --token Y").contains("one of them"));
        assert!(error("join a --invite").contains("--invite needs"));
        assert!(error("join a --invite X --side nato").contains("\"--side\" for join"));
    }

    #[test]
    fn route_reads_its_points_and_options() {
        assert_eq!(
            parse("route FE 5650 9400 --via FE 5460 9367 --via 34U FE 54 94 to FE 5371 9758 --as tank --weather heavy_rain").unwrap(),
            Command::Route(RouteArgs {
                map: PathBuf::from(DEFAULT_MAP),
                stats: PathBuf::from(DEFAULT_STATS),
                from: "FE 5650 9400".into(),
                via: vec!["FE 5460 9367".into(), "34U FE 54 94".into()],
                to: "FE 5371 9758".into(),
                kind: "tank".into(),
                weather: Some(ConditionKind::HeavyRain),
            })
        );
        // Options can come anywhere, and a --via runs to the next option.
        let Command::Route(args) =
            parse("route --as truck FE 49 98 to FE 53 98 --via FE 51 98 --map m --stats s.toml")
                .unwrap()
        else {
            panic!("not a route");
        };
        assert_eq!(
            (args.from.as_str(), args.to.as_str()),
            ("FE 49 98", "FE 53 98")
        );
        assert_eq!(args.via, ["FE 51 98"]);
        assert_eq!(args.kind, "truck");
        assert_eq!(args.map, PathBuf::from("m"));
        assert_eq!(args.stats, PathBuf::from("s.toml"));
        assert_eq!(args.weather, None);
    }

    #[test]
    fn bad_routes_say_why() {
        let error = |line: &str| parse(line).unwrap_err();
        assert!(error("route FE 53 97").contains("\"to\""));
        assert!(error("route FE 53 97 to FE 54 97 to FE 55 97").contains("only once"));
        assert!(error("route FE 53 97 --via to FE 54 97").contains("--via needs"));
        assert!(error("route FE 53 97 to FE 54 97 --as").contains("--as needs"));
        assert!(error("route FE 53 97 to FE 54 97 --as --map m").contains("--as needs"));
        assert!(error("route FE 53 97 to FE 54 97 --weather snow").contains("\"snow\""));
        assert!(error("route FE 53 97 to FE 54 97 --eye 3").contains("--eye"));
    }
}
