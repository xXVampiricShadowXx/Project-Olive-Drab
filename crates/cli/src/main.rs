// SPDX-License-Identifier: AGPL-3.0-or-later
//! `olive-drab`: runs a scenario headless and prints its event log.
//!
//! ```text
//! olive-drab run <scenario.toml> [--seed N] [--side nato|russia] [--json FILE]
//! ```

use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use olive_drab_sim::units::Side;
use olive_drab_sim::{GameResult, Scenario, World, clock};

const USAGE: &str = "\
Usage: olive-drab run <scenario.toml> [options]

Runs a scenario headless, from its start to its end, and prints the event log.

Options:
  --seed N       Use seed N instead of the scenario's own seed.
  --side SIDE    Show only what one commander sees: nato or russia.
                 Without it, the whole master record is shown.
  --json FILE    Also write the shown log to FILE as JSON Lines.
  -h, --help     Show this help.";

struct Args {
    scenario: PathBuf,
    seed: Option<u64>,
    side: Option<Side>,
    json: Option<PathBuf>,
}

/// Reads the command line. `Ok(None)` means help was asked for.
fn parse_args(mut args: impl Iterator<Item = String>) -> Result<Option<Args>, String> {
    let command = args.next().ok_or("no command given")?;
    match command.as_str() {
        "-h" | "--help" | "help" => return Ok(None),
        "run" => {}
        other => return Err(format!("unknown command \"{other}\"")),
    }
    let (mut scenario, mut seed, mut side, mut json) = (None, None, None, None);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => return Ok(None),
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
            other if other.starts_with('-') => return Err(format!("unknown option \"{other}\"")),
            path => {
                if scenario.replace(PathBuf::from(path)).is_some() {
                    return Err("give only one scenario file".into());
                }
            }
        }
    }
    let scenario = scenario.ok_or("no scenario file given")?;
    Ok(Some(Args {
        scenario,
        seed,
        side,
        json,
    }))
}

fn main() -> ExitCode {
    let args = match parse_args(std::env::args().skip(1)) {
        Ok(Some(args)) => args,
        Ok(None) => {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Err(e) => {
            eprintln!("error: {e}\n\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    match run(&args) {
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

fn run(args: &Args) -> Result<(), Failure> {
    let scenario = Scenario::load(&args.scenario).map_err(|e| Failure::Other(e.to_string()))?;
    let mut world = World::from_scenario(scenario, args.seed);
    let outcome = world.run();
    let view = world.view(args.side);

    let mut out = BufWriter::new(io::stdout().lock());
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
    out.flush()?;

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
