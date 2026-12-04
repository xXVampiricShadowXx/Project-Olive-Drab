// SPDX-License-Identifier: AGPL-3.0-or-later
//! `olive-drab`: runs a scenario headless and prints its event log, and
//! answers questions about a map's ground and the routes over it.
//!
//! ```text
//! olive-drab run <scenario.toml> [--seed N] [--side nato|russia] [--json FILE] [--replay FILE]
//! olive-drab at <grid reference> [--map DIR]
//! olive-drab between <grid reference> to <grid reference> [--eye M] [--target M] [--map DIR]
//! olive-drab route <grid reference> to <grid reference> [--as TYPE] [--via REF] [--weather KIND] [--map DIR] [--stats FILE]
//! ```

mod field;
mod ground;
mod replay;

use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use olive_drab_sim::rules::ConditionKind;
use olive_drab_sim::units::Side;
use olive_drab_sim::{GameResult, Scenario, World, clock};
use olive_drab_terrain::query::EYE_M;

use crate::field::RouteArgs;

const USAGE: &str = "\
Usage:
  olive-drab run <scenario.toml> [--seed N] [--side SIDE] [--json FILE] [--replay FILE]
      Run a scenario headless, from its start to its end, and print the
      event log. A scenario on sectors or on a terrain map both work.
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
        other => Err(format!("unknown command \"{other}\"")),
    }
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
            "--side" => {
                let value = args.next().ok_or("--side needs nato or russia")?;
                side = Some(match value.as_str() {
                    "nato" => Side::Nato,
                    "russia" => Side::Russia,
                    _ => return Err(format!("\"{value}\" is not a side; use nato or russia")),
                });
            }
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

enum Failure {
    Io(io::Error),
    Other(String),
}

impl From<io::Error> for Failure {
    fn from(e: io::Error) -> Failure {
        Failure::Io(e)
    }
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Failure::Io(e) => write!(f, "{e}"),
            Failure::Other(text) => f.write_str(text),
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
