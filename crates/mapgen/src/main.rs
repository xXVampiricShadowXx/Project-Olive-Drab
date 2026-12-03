// SPDX-License-Identifier: AGPL-3.0-or-later
//! `olive-drab-mapgen`: builds a sector map from OpenStreetMap data.
//!
//! ```text
//! olive-drab-mapgen query <settings.toml>
//! olive-drab-mapgen fetch <settings.toml> <answer.json>
//! olive-drab-mapgen build <settings.toml> <answer.json> [--out DIR]
//! ```

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use olive_drab_mapgen::settings::Settings;
use olive_drab_mapgen::{build, overpass_query};

const USAGE: &str = "\
Usage:
  olive-drab-mapgen query <settings.toml>
      Print the Overpass query for the settings' area and snapshot.
  olive-drab-mapgen fetch <settings.toml> <answer.json>
      Send that query to the Overpass API with curl and save the answer.
  olive-drab-mapgen build <settings.toml> <answer.json> [--out DIR]
      Build the map from a saved answer. Writes map.toml, report.md and
      preview.svg into DIR, by default the settings file's folder.";

/// Why the program stopped: a wrong command line, which also shows the
/// usage, or a failure while working.
enum Failure {
    Usage(String),
    Run(String),
}

impl From<String> for Failure {
    fn from(e: String) -> Failure {
        Failure::Run(e)
    }
}

fn usage(what: &str) -> Failure {
    Failure::Usage(what.to_string())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(Failure::Usage(e)) => {
            eprintln!("olive-drab-mapgen: {e}\n\n{USAGE}");
            ExitCode::FAILURE
        }
        Err(Failure::Run(e)) => {
            eprintln!("olive-drab-mapgen: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: &[String]) -> Result<(), Failure> {
    let command = args.first().ok_or_else(|| usage("no command given"))?;
    let rest = &args[1..];
    let settings_at = |i: usize| -> Result<(PathBuf, Settings), Failure> {
        let path = PathBuf::from(rest.get(i).ok_or_else(|| usage("no settings file given"))?);
        let settings = Settings::load(&path).map_err(|e| e.to_string())?;
        Ok((path, settings))
    };
    match command.as_str() {
        "-h" | "--help" | "help" => {
            println!("{USAGE}");
            Ok(())
        }
        "query" => {
            let (_, settings) = settings_at(0)?;
            print!("{}", overpass_query(&settings));
            Ok(())
        }
        "fetch" => {
            let (_, settings) = settings_at(0)?;
            let out = PathBuf::from(rest.get(1).ok_or_else(|| usage("no answer file given"))?);
            Ok(fetch(&settings, &out)?)
        }
        "build" => {
            let (path, settings) = settings_at(0)?;
            let answer = PathBuf::from(rest.get(1).ok_or_else(|| usage("no answer file given"))?);
            let out = match rest.get(2).map(String::as_str) {
                Some("--out") => {
                    PathBuf::from(rest.get(3).ok_or_else(|| usage("--out needs a folder"))?)
                }
                Some(other) => return Err(usage(&format!("unknown option \"{other}\""))),
                None => path.parent().unwrap_or(Path::new(".")).to_path_buf(),
            };
            let json = std::fs::read_to_string(&answer)
                .map_err(|e| format!("could not read {}: {e}", answer.display()))?;
            let built = build(&settings, &json).map_err(|e| e.to_string())?;
            std::fs::create_dir_all(&out)
                .map_err(|e| format!("could not make {}: {e}", out.display()))?;
            for (name, text) in [
                ("map.toml", &built.map),
                ("report.md", &built.report),
                ("preview.svg", &built.svg),
            ] {
                let file = out.join(name);
                std::fs::write(&file, text)
                    .map_err(|e| format!("could not write {}: {e}", file.display()))?;
                println!("wrote {}", file.display());
            }
            for note in &built.plan.notes {
                println!("check: {note}");
            }
            Ok(())
        }
        other => Err(usage(&format!("unknown command \"{other}\""))),
    }
}

/// How the fetch names itself to the Overpass API. The public server
/// refuses curl's own name, and its rules ask every script for a name of
/// its own.
const USER_AGENT: &str = concat!("olive-drab-mapgen/", env!("CARGO_PKG_VERSION"));

/// Sends the query with curl, which comes with Windows 10 and later, macOS
/// and most Linux systems.
///
/// When the server is busy it answers 429, 502, 503 or 504. curl then
/// waits a second and tries again, doubling the wait each time, as the
/// server asks: 8 more tries over about 4 minutes.
fn fetch(settings: &Settings, out: &Path) -> Result<(), String> {
    if let Some(folder) = out.parent().filter(|f| !f.as_os_str().is_empty()) {
        std::fs::create_dir_all(folder)
            .map_err(|e| format!("could not make {}: {e}", folder.display()))?;
    }
    let query = std::env::temp_dir().join(format!(
        "olive-drab-query-{}.overpassql",
        std::process::id()
    ));
    std::fs::write(&query, overpass_query(settings))
        .map_err(|e| format!("could not write {}: {e}", query.display()))?;
    println!(
        "asking {} for the data; this can take a few minutes, and curl tries again if the server is busy",
        settings.osm.overpass_url
    );
    let status = Command::new("curl")
        .args(["--fail", "--silent", "--show-error", "--max-time", "600"])
        .args(["--retry", "8", "--user-agent", USER_AGENT])
        .arg("--data-urlencode")
        .arg(format!("data@{}", query.display()))
        .arg("--output")
        .arg(out)
        .arg(&settings.osm.overpass_url)
        .status()
        .map_err(|e| format!("could not run curl: {e}"))?;
    let _ = std::fs::remove_file(&query);
    if !status.success() {
        return Err(format!(
            "curl failed ({status}) fetching from {}",
            settings.osm.overpass_url
        ));
    }
    let size = std::fs::metadata(out).map(|m| m.len()).unwrap_or(0);
    println!("saved {} ({size} bytes)", out.display());
    Ok(())
}
