// SPDX-License-Identifier: AGPL-3.0-or-later
//! `olive-drab-mapgen`: builds a terrain package from open data.
//!
//! ```text
//! olive-drab-mapgen query <settings.toml>
//! olive-drab-mapgen fetch <settings.toml> <download folder>
//! olive-drab-mapgen build <settings.toml> <download folder> [--out DIR]
//! ```

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::time::Duration;

use olive_drab_mapgen::elevation::{self, Model};
use olive_drab_mapgen::settings::Settings;
use olive_drab_mapgen::{
    ELEVATION_DIR, OSM_FILE, TOPO_DIR, TOPO_SHAPES_DIR, build, manifest_header, overpass_query,
    sites_header,
};
use olive_drab_terrain::{SITES, sites};

const USAGE: &str = "\
Usage:
  olive-drab-mapgen query <settings.toml>
      Print the OpenStreetMap (Overpass) query for the settings' area.
  olive-drab-mapgen fetch <settings.toml> <download folder>
      Download the data with curl into the folder: OpenStreetMap, the
      county's topographic database, and the terrain and surface models.
      Files already there are kept, so an interrupted fetch can be run
      again. It takes about an hour, mostly for the models.
  olive-drab-mapgen build <settings.toml> <download folder> [--out DIR]
      Build the terrain package from the downloads. Writes it, report.md
      and preview.svg into DIR, by default the settings file's folder.
      sites.toml, the objectives and protected sites, is written only if
      DIR has none: an existing one is kept, as its owner left it.";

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

impl From<olive_drab_terrain::Error> for Failure {
    fn from(e: olive_drab_terrain::Error) -> Failure {
        Failure::Run(e.to_string())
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
        let settings = Settings::load(&path)?;
        Ok((path, settings))
    };
    let folder_at = |i: usize| -> Result<PathBuf, Failure> {
        Ok(PathBuf::from(
            rest.get(i)
                .ok_or_else(|| usage("no download folder given"))?,
        ))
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
            let cache = folder_at(1)?;
            fetch_osm(&settings, &cache)?;
            fetch_topo(&settings, &cache)?;
            fetch_elevation(&settings, &cache)?;
            println!("everything is in {}", cache.display());
            Ok(())
        }
        "build" => {
            let (path, settings) = settings_at(0)?;
            let cache = folder_at(1)?;
            let out = match rest.get(2).map(String::as_str) {
                Some("--out") => {
                    PathBuf::from(rest.get(3).ok_or_else(|| usage("--out needs a folder"))?)
                }
                Some(other) => return Err(usage(&format!("unknown option \"{other}\""))),
                None => path.parent().unwrap_or(Path::new(".")).to_path_buf(),
            };
            let sites_path = out.join(SITES);
            let existing = if sites_path.exists() {
                let text = std::fs::read_to_string(&sites_path)
                    .map_err(|e| format!("could not read {}: {e}", sites_path.display()))?;
                let list =
                    sites::parse(&text).map_err(|e| format!("{}: {e}", sites_path.display()))?;
                println!("keeping {} ({} sites)", sites_path.display(), list.len());
                Some(list)
            } else {
                None
            };
            let keep = existing.is_some();
            let built = build(&settings, &cache, existing)?;
            std::fs::create_dir_all(&out)
                .map_err(|e| format!("could not make {}: {e}", out.display()))?;
            let name = &built.terrain.manifest.name;
            built.terrain.write(&out, &manifest_header(name))?;
            println!("wrote the package in {}", out.display());
            let mut files = vec![
                ("report.md", built.report.clone()),
                ("preview.svg", built.preview.clone()),
            ];
            if !keep {
                files.push((
                    SITES,
                    sites::to_toml(&sites_header(name), &built.terrain.sites),
                ));
            }
            for (file, text) in files {
                let file = out.join(file);
                std::fs::write(&file, text)
                    .map_err(|e| format!("could not write {}: {e}", file.display()))?;
                println!("wrote {}", file.display());
            }
            Ok(())
        }
        other => Err(usage(&format!("unknown command \"{other}\""))),
    }
}

/// How the fetch names itself to the servers. The Overpass API refuses
/// curl's own name, and its rules ask every script for a name of its own.
const USER_AGENT: &str = concat!("olive-drab-mapgen/", env!("CARGO_PKG_VERSION"));

fn make_dir(dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("could not make {}: {e}", dir.display()))
}

/// True when a file is there and not empty.
fn have(path: &Path) -> bool {
    std::fs::metadata(path).is_ok_and(|m| m.len() > 0)
}

/// Runs curl, which comes with Windows 10 and later, macOS and most Linux
/// systems, and saves the answer to `out` only when it succeeds.
fn curl(args: &[&str], url: &str, out: &Path) -> Result<(), String> {
    let mut part = out.as_os_str().to_owned();
    part.push(".part");
    let part = PathBuf::from(part);
    let status = Command::new("curl")
        .args(["--fail", "--silent", "--show-error", "--location"])
        .args(["--user-agent", USER_AGENT])
        .args(args)
        .arg("--output")
        .arg(&part)
        .arg(url)
        .status()
        .map_err(|e| format!("could not run curl: {e}"))?;
    if !status.success() {
        let _ = std::fs::remove_file(&part);
        return Err(format!("curl failed ({status}) fetching {url}"));
    }
    std::fs::rename(&part, out).map_err(|e| format!("could not write {}: {e}", out.display()))
}

/// OpenStreetMap, from the Overpass API. When the server is busy it
/// answers 429, 502, 503 or 504; curl then waits a second and tries
/// again, doubling the wait each time, as the server asks.
fn fetch_osm(settings: &Settings, cache: &Path) -> Result<(), String> {
    let out = cache.join(OSM_FILE);
    if have(&out) {
        println!("have {}", out.display());
        return Ok(());
    }
    make_dir(cache)?;
    let query = cache.join("osm.overpassql");
    std::fs::write(&query, overpass_query(settings))
        .map_err(|e| format!("could not write {}: {e}", query.display()))?;
    println!(
        "asking {} for OpenStreetMap data",
        settings.osm.overpass_url
    );
    curl(
        &[
            "--max-time",
            "600",
            "--retry",
            "8",
            "--data-urlencode",
            &format!("data@{}", query.display()),
        ],
        &settings.osm.overpass_url,
        &out,
    )?;
    println!("saved {}", out.display());
    Ok(())
}

/// The county's BDOT10k package, unpacked with unzip or, where there is
/// none, with tar, which reads zip files on Windows and macOS.
fn fetch_topo(settings: &Settings, cache: &Path) -> Result<(), String> {
    let dir = cache.join(TOPO_DIR);
    let shapes = cache.join(TOPO_SHAPES_DIR);
    let zip = dir.join("package.zip");
    make_dir(&dir)?;
    if have(&zip) {
        println!("have {}", zip.display());
    } else {
        println!("downloading {}", settings.topo.url);
        curl(
            &["--max-time", "1800", "--retry", "5"],
            &settings.topo.url,
            &zip,
        )?;
        // A new package replaces the old one's shapefiles.
        let _ = std::fs::remove_dir_all(&shapes);
    }
    let unpacked = std::fs::read_dir(&shapes).is_ok_and(|mut d| d.next().is_some());
    if unpacked {
        return Ok(());
    }
    make_dir(&shapes)?;
    println!("unpacking into {}", shapes.display());
    let unzip = Command::new("unzip")
        .args(["-o", "-q"])
        .arg(&zip)
        .arg("-d")
        .arg(&shapes)
        .status();
    let done = match unzip {
        Ok(status) => status.success(),
        Err(_) => Command::new("tar")
            .arg("-xf")
            .arg(&zip)
            .arg("-C")
            .arg(&shapes)
            .status()
            .is_ok_and(|s| s.success()),
    };
    if !done {
        let _ = std::fs::remove_dir_all(&shapes);
        return Err(format!(
            "could not unpack {}: unpack it into {} by hand",
            zip.display(),
            shapes.display()
        ));
    }
    Ok(())
}

/// The terrain and surface models, tile by tile. The service is slow and
/// sometimes answers with an error page instead of the tile, so each tile
/// is checked and tried up to six times, with a longer pause each time.
fn fetch_elevation(settings: &Settings, cache: &Path) -> Result<(), String> {
    let dir = cache.join(ELEVATION_DIR);
    make_dir(&dir)?;
    let e = &settings.elevation;
    let corners = elevation::tile_corners(e);
    for model in [Model::Terrain, Model::Surface] {
        for (i, (west, south)) in corners.iter().enumerate() {
            let out = dir.join(elevation::tile_name(model, *west, *south));
            if is_tile(&out) {
                continue;
            }
            println!("{} tile {} of {}", model.short(), i + 1, corners.len());
            let url = elevation::tile_url(e, model, *west, *south);
            let mut tries = 0;
            loop {
                tries += 1;
                match curl(&["--max-time", "900"], &url, &out) {
                    Ok(()) if is_tile(&out) => break,
                    Ok(()) => eprintln!("  the answer was not a tile"),
                    Err(err) => eprintln!("  {err}"),
                }
                let _ = std::fs::remove_file(&out);
                if tries == 6 {
                    return Err(format!(
                        "could not fetch {} after 6 tries; run fetch again later",
                        out.display()
                    ));
                }
                std::thread::sleep(Duration::from_secs(15 * tries));
            }
            std::thread::sleep(Duration::from_secs(2));
        }
    }
    Ok(())
}

/// True when a file holds a tile: an ASCII grid, which starts with its
/// number of columns.
fn is_tile(path: &Path) -> bool {
    std::fs::read(path).is_ok_and(|bytes| {
        let head = &bytes[..bytes.len().min(4096)];
        head.windows(5).any(|w| w == b"ncols")
    })
}
