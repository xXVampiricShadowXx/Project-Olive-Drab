// SPDX-License-Identifier: AGPL-3.0-or-later
//! Runs a scenario on a terrain map, and answers `route`: the way a type
//! of unit would take from one point to another, and how long it takes.

use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;

use olive_drab_sim::clock;
use olive_drab_sim::field::control::HOLDS_AT_START;
use olive_drab_sim::field::costmap::CostMap;
use olive_drab_sim::field::route::{Going, Mover, Stretch, distance, duration};
use olive_drab_sim::field::scenario::short_ref;
use olive_drab_sim::field::stats::{Stats, Weather};
use olive_drab_sim::field::{Scenario, World};
use olive_drab_sim::rules::ConditionKind;
use olive_drab_terrain::Terrain;

use crate::{Failure, RunArgs, replay};

fn other(e: impl std::fmt::Display) -> Failure {
    Failure::Other(e.to_string())
}

/// Runs a scenario on a terrain map and prints its log and where each
/// unit ended up.
pub fn run(args: &RunArgs, out: &mut impl Write) -> Result<(), Failure> {
    let mut scenario = Scenario::load(&args.scenario).map_err(other)?;
    if let Some(seed) = args.seed {
        scenario.seed = seed;
    }
    let mut world = World::from_scenario(scenario);
    world.run();
    report(&world, args, out)
}

/// Lists the objectives that changed hands during the run, or are
/// contested at its end, with who holds each and since when. Control
/// changes are public, so every view gets the list.
fn objectives(world: &World, out: &mut impl Write) -> Result<(), Failure> {
    if !world.objectives_in_play() {
        return Ok(());
    }
    let control = world.control();
    writeln!(out)?;
    let moved: Vec<usize> = (0..control.objectives.len())
        .filter(|&i| {
            control.holds[i].contested
                || control
                    .changes
                    .iter()
                    .any(|c| c.objective == i && c.hold.holder != HOLDS_AT_START)
        })
        .collect();
    if moved.is_empty() {
        writeln!(
            out,
            "No objective changed hands, and none is contested at {}.",
            clock::format(world.now())
        )?;
        return Ok(());
    }
    writeln!(
        out,
        "Objectives that changed hands or are contested, at {}:",
        clock::format(world.now())
    )?;
    let names: Vec<String> = moved
        .iter()
        .map(|&i| control.objectives[i].name.clone())
        .collect();
    let width = names
        .iter()
        .map(|n| n.chars().count())
        .max()
        .unwrap_or(9)
        .max(9);
    writeln!(
        out,
        "  Tier       {:<width$}  At            Held by",
        "Objective"
    )?;
    for (&i, name) in moved.iter().zip(&names) {
        let o = &control.objectives[i];
        let hold = control.holds[i];
        // When the side holding it now took it, and how often it changed
        // hands.
        let mut holder = HOLDS_AT_START;
        let mut since = None;
        let mut taken = 0;
        for c in control.changes.iter().filter(|c| c.objective == i) {
            if c.hold.holder != holder {
                holder = c.hold.holder;
                since = Some(c.at);
                taken += 1;
            }
        }
        let mut held = hold.holder.to_string();
        if let Some(at) = since {
            held.push_str(&format!(" since {}", clock::format(at)));
        }
        if taken > 1 && hold.holder == HOLDS_AT_START {
            held.push_str(", retaken");
        } else if taken > 2 {
            held.push_str(&format!(", after changing hands {taken} times"));
        }
        if hold.contested {
            held.push_str(", contested");
        }
        writeln!(
            out,
            "  {:<9}  {name:<width$}  {:<12}  {held}",
            o.tier.label(),
            world.grid(o.at)
        )?;
    }
    Ok(())
}

/// Prints a finished run's log and where each unit ended up, and writes
/// the JSON log and the replay if they were asked for.
fn report(world: &World, args: &RunArgs, out: &mut impl Write) -> Result<(), Failure> {
    let view = world.view(args.side);

    let whose = match args.side {
        Some(side) => format!("what the {side} commander sees"),
        None => "the master record".to_string(),
    };
    if world.has_contact() {
        writeln!(out, "{}: {whose}, seed {}", world.name(), world.seed())?;
    } else {
        writeln!(out, "{}: {whose}", world.name())?;
        if args.seed.is_some() {
            writeln!(
                out,
                "Units do not see or fight each other in this scenario, so --seed changes nothing."
            )?;
        }
    }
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
    writeln!(out, "Units at {}:", clock::format(world.now()))?;
    let stats = &world.scenario().stats;
    let kinds: Vec<String> = world
        .units()
        .map(|u| {
            stats
                .unit_type(&u.kind)
                .map_or(u.kind.clone(), |k| k.name.clone())
        })
        .collect();
    let width = kinds
        .iter()
        .map(|k| k.chars().count())
        .max()
        .unwrap_or(4)
        .max(4);
    // Where units see and fight, the table adds each unit's state.
    let fights = world.has_contact();
    let head = format!("  Unit  Side    {:<width$}  Position      Moved", "Type");
    if fights {
        writeln!(out, "{head}     State")?;
    } else {
        writeln!(out, "{head}")?;
    }
    for (unit, kind) in world.units().zip(&kinds) {
        if args.side.is_some_and(|s| unit.side != s) {
            continue;
        }
        // A unit that left the map, or has yet to come onto it, has no
        // place on it.
        let (position, off_map) = match (&unit.left, unit.arrives) {
            (Some(left), _) => (
                "off the map".to_string(),
                Some(format!(
                    "left the map by {} at {}",
                    left.way,
                    clock::format(left.at)
                )),
            ),
            (None, Some(t)) => (
                "off the map".to_string(),
                Some(format!("was to come onto the map at {}", clock::format(t))),
            ),
            (None, None) => (world.grid(unit.at), None),
        };
        let line = format!(
            "  {:<5} {:<7} {kind:<width$}  {position:<13} {}",
            unit.id,
            unit.side.label(),
            distance(unit.moved_m(world.now()))
        );
        if fights {
            let mut state = format!(
                "{}, {}, {}, {}",
                unit.strength.label(),
                unit.readiness.label(),
                unit.preparation.label(),
                unit.posture.label()
            );
            if let Some(contact) = unit.contact {
                state.push_str(&format!(", in contact {contact}"));
            }
            if let Some(note) = &off_map {
                state.push_str(&format!(", {note}"));
            }
            writeln!(out, "{line:<w$}  {state}", w = head.len() + 3)?;
        } else if let Some(note) = &off_map {
            writeln!(out, "{line:<w$}  {note}", w = head.len())?;
        } else {
            writeln!(out, "{line}")?;
        }
    }
    objectives(world, out)?;

    if let Some(path) = &args.json {
        let file = File::create(path)
            .map_err(|e| Failure::Other(format!("could not create {}: {e}", path.display())))?;
        let mut file = BufWriter::new(file);
        for entry in &view {
            let line = serde_json::to_string(entry).map_err(other)?;
            writeln!(file, "{line}")?;
        }
        file.flush()?;
    }
    if let Some(path) = &args.replay {
        replay::write(world, args.side, path)?;
        writeln!(out)?;
        writeln!(
            out,
            "Replay written to {}. Open it in a web browser.",
            path.display()
        )?;
    }
    Ok(())
}

/// What `route` asks for.
#[derive(Debug, PartialEq)]
pub struct RouteArgs {
    pub map: std::path::PathBuf,
    pub stats: std::path::PathBuf,
    pub from: String,
    pub via: Vec<String>,
    pub to: String,
    /// A unit type in the stats, such as `truck`.
    pub kind: String,
    pub weather: Option<ConditionKind>,
}

/// Prints the way a type of unit would take from one point to another.
pub fn route(args: &RouteArgs, out: &mut impl Write) -> Result<(), Failure> {
    let terrain = Terrain::load(&args.map).map_err(other)?;
    let stats = Stats::load(&args.stats).map_err(other)?;
    let unit = stats.unit_type(&args.kind).ok_or_else(|| {
        Failure::Other(format!(
            "\"{}\" is not a unit type in {}; it has {}",
            args.kind,
            args.stats.display(),
            stats.types.keys().cloned().collect::<Vec<_>>().join(", ")
        ))
    })?;
    let frame = *terrain.frame();
    let point = |reference: &str| {
        let p = frame.point_of(reference).map_err(other)?;
        if frame.contains(p) {
            Ok(p)
        } else {
            Err(Failure::Other(format!(
                "{reference} is off the {} map",
                terrain.manifest.name
            )))
        }
    };
    let (from, to) = (point(&args.from)?, point(&args.to)?);
    let via = args
        .via
        .iter()
        .map(|v| point(v))
        .collect::<Result<Vec<_>, _>>()?;
    let weather = args
        .weather
        .map_or(Weather::CLEAR, |w| stats.weather_of([w]));
    let map = CostMap::new(&terrain, &stats);
    let mover = Mover::new(&map, &stats, unit, weather);
    let route = mover.route(from, &via, to).map_err(other)?;
    let description = mover.describe(&route, &terrain);
    let grid = |p| short_ref(&terrain, p);

    let conditions = match args.weather {
        Some(w) => w.label().to_string(),
        None => "clear weather".to_string(),
    };
    let mut asked = format!("from {}", grid(from));
    for v in &via {
        asked += &format!(" by way of {}", grid(*v));
    }
    let article = match unit.name.chars().next() {
        Some('a' | 'e' | 'i' | 'o' | 'u' | 'A' | 'E' | 'I' | 'O' | 'U') => "An",
        _ => "A",
    };
    writeln!(
        out,
        "{article} {} ({}) {asked} to {}, in {conditions}, on the {} map:",
        unit.name,
        args.kind,
        grid(to),
        terrain.manifest.name
    )?;
    if route.points.len() < 2 || route.seconds() <= 0.0 {
        writeln!(out, "It is already there.")?;
        return Ok(());
    }
    writeln!(
        out,
        "{} in {}, {:.0} km/h on average.",
        distance(route.length_m()),
        duration(route.seconds()),
        route.length_m() / route.seconds() * 3.6
    )?;
    if !route.reached {
        let end = route.end();
        // The last point asked for is the destination.
        let short = route
            .asked
            .last()
            .map_or(0.0, |a| olive_drab_terrain::query::distance_m(end, *a));
        writeln!(
            out,
            "It can get no nearer than {} to {}, so it stops at {}.",
            distance(short),
            grid(to),
            grid(end)
        )?;
    }

    if !description.crossings.is_empty() {
        writeln!(out)?;
        writeln!(out, "Crossings:")?;
        for c in &description.crossings {
            writeln!(
                out,
                "  after {:<11} at {}: {}",
                duration(c.at_s),
                grid(c.point),
                c.done()
            )?;
        }
    }

    writeln!(out)?;
    writeln!(out, "The way, stretch by stretch:")?;
    let stretches = smoothed(&description.stretches);
    let labels: Vec<String> = stretches
        .iter()
        .map(|s| format!("{} {}", s.going.preposition(), s.going.label()))
        .collect();
    let width = labels
        .iter()
        .map(|l| l.chars().count())
        .max()
        .unwrap_or(5)
        .max(5);
    writeln!(
        out,
        "  After        From          {:<width$}  Distance  Takes",
        "Going"
    )?;
    for (s, label) in stretches.iter().zip(&labels) {
        writeln!(
            out,
            "  {:<12} {:<13} {label:<width$}  {:<9} {}",
            duration(s.at_s),
            grid(s.from),
            distance(s.length_m),
            duration(s.seconds)
        )?;
    }
    Ok(())
}

/// The stretches of a route for reading: a stretch of road or ground
/// shorter than 15 m, such as a yard between two fields, joins the one
/// before it. Bridges, fords and water always show.
fn smoothed(stretches: &[Stretch]) -> Vec<Stretch> {
    let land = |s: &Stretch| matches!(s.going, Going::Road(_) | Going::Ground { .. });
    let mut out: Vec<Stretch> = Vec::new();
    for s in stretches {
        match out.last_mut() {
            Some(last) if last.going == s.going || (s.length_m < 15.0 && land(s) && land(last)) => {
                last.length_m += s.length_m;
                last.seconds += s.seconds;
            }
            _ => out.push(s.clone()),
        }
    }
    out
}

/// True when a scenario file is on a terrain map.
pub fn is_terrain_scenario(path: &Path) -> Result<bool, Failure> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| Failure::Other(format!("could not read {}: {e}", path.display())))?;
    Ok(olive_drab_sim::field::scenario::is_terrain_scenario(&text))
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::OnceLock;

    use olive_drab_sim::units::Side;
    use serde_json::{Value, json};

    use super::*;

    /// A path from the repository's top folder.
    fn repo(path: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(path)
    }

    fn text(f: impl FnOnce(&mut Vec<u8>) -> Result<(), Failure>) -> String {
        let mut out = Vec::new();
        if let Err(e) = f(&mut out) {
            panic!("{e}");
        }
        String::from_utf8(out).expect("text")
    }

    /// The Sejny movement test script, run once for all the tests: it
    /// takes a few seconds.
    fn sejny_run() -> &'static World {
        static WORLD: OnceLock<World> = OnceLock::new();
        WORLD.get_or_init(|| {
            let path = repo("data/scenarios/sejny-movement.toml");
            let scenario = Scenario::load(&path).expect("the Sejny movement script loads");
            let mut world = World::from_scenario(scenario);
            world.run();
            world
        })
    }

    /// The Sejny contact test script, run once for all the tests.
    fn contact_run() -> &'static World {
        static WORLD: OnceLock<World> = OnceLock::new();
        WORLD.get_or_init(|| {
            let path = repo("data/scenarios/sejny-contact.toml");
            let scenario = Scenario::load(&path).expect("the Sejny contact script loads");
            let mut world = World::from_scenario(scenario);
            world.run();
            world
        })
    }

    /// The Sejny day, run once for all the tests.
    fn day_run() -> &'static World {
        static WORLD: OnceLock<World> = OnceLock::new();
        WORLD.get_or_init(|| {
            let path = repo("data/scenarios/sejny-day.toml");
            let scenario = Scenario::load(&path).expect("the Sejny day loads");
            let mut world = World::from_scenario(scenario);
            world.run();
            world
        })
    }

    #[test]
    fn route_tells_the_way_and_where_it_crosses_water() {
        let args = RouteArgs {
            map: repo("data/map/sejny"),
            stats: repo("data/rules/stats.toml"),
            from: "FE 5370 9770".into(),
            via: vec![],
            to: "FE 5359 9834".into(),
            kind: "infantry".into(),
            weather: None,
        };
        let out = text(|out| route(&args, out));
        assert!(
            out.starts_with(
                "An infantry platoon on foot (infantry) from FE 5370 9770 to FE 5359 9834, in \
                 clear weather, on the Sejny map:\n"
            ),
            "{out}"
        );
        assert!(
            out.contains(": crossed the Marycha by the bridge on Wileńska\n"),
            "{out}"
        );
        assert!(out.contains(" over a bridge "), "{out}");

        let truck = RouteArgs {
            kind: "lorry".into(),
            ..args
        };
        let mut out = Vec::new();
        let Err(e) = route(&truck, &mut out) else {
            panic!("there is no lorry type");
        };
        assert!(
            e.to_string().contains("\"lorry\" is not a unit type"),
            "{e}"
        );
    }

    #[test]
    fn a_run_prints_what_one_side_sees() {
        let args = RunArgs {
            scenario: repo("data/scenarios/sejny-movement.toml"),
            seed: None,
            side: Some(Side::Nato),
            json: None,
            replay: None,
        };
        let out = text(|out| report(sejny_run(), &args, out));
        assert!(
            out.starts_with("Sejny, movement test: what the NATO commander sees\n"),
            "{out}"
        );
        assert!(
            out.contains("  nato    N3 crossed the Marycha in its boats"),
            "{out}"
        );
        assert!(out.contains("\n  N4    NATO    patrol boat"), "{out}");
        assert!(!out.contains("Russia"), "NATO sees no Russian unit: {out}");

        // Units pass each other unseen here, so a seed changes nothing.
        let args = RunArgs {
            seed: Some(3),
            ..args
        };
        let out = text(|out| report(sejny_run(), &args, out));
        assert!(
            out.starts_with(
                "Sejny, movement test: what the NATO commander sees\n\
                 Units do not see or fight each other in this scenario, so --seed changes nothing.\n"
            ),
            "{out}"
        );
    }

    #[test]
    fn a_contact_run_prints_its_seed_and_each_units_state() {
        let args = RunArgs {
            scenario: repo("data/scenarios/sejny-contact.toml"),
            seed: None,
            side: None,
            json: None,
            replay: None,
        };
        let out = text(|out| report(contact_run(), &args, out));
        assert!(
            out.starts_with("Sejny, contact test: the master record, seed 7\n"),
            "{out}"
        );
        let table = &out[out.find("Units at D1 10:30:").expect("the table")..];
        let head = table.lines().nth(1).expect("a heading");
        assert!(head.ends_with("Moved     State"), "{table}");
        let n1 = table
            .lines()
            .find(|l| l.starts_with("  N1 "))
            .expect("N1's line");
        assert!(
            n1.ends_with("fresh, steady, unprepared, holding, in contact 4"),
            "{table}"
        );

        // --seed rolls other dice.
        let args = RunArgs {
            seed: Some(8),
            ..args
        };
        let out = text(|out| run(&args, out));
        assert!(
            out.starts_with("Sejny, contact test: the master record, seed 8\n"),
            "{out}"
        );
    }

    #[test]
    fn a_day_run_shows_units_off_the_map_and_the_objectives_that_changed_hands() {
        let args = RunArgs {
            scenario: repo("data/scenarios/sejny-day.toml"),
            seed: None,
            side: None,
            json: None,
            replay: None,
        };
        let out = text(|out| report(day_run(), &args, out));
        let n6 = out
            .lines()
            .find(|l| l.starts_with("  N6 "))
            .expect("N6's line");
        assert!(n6.contains(" off the map "), "{n6}");
        assert!(
            n6.contains(", left the map by road 653 west, toward Suwałki at D1 "),
            "{n6}"
        );
        let table = &out[out
            .find("Objectives that changed hands or are contested, at D1 22:00:\n")
            .expect("the objectives")..];
        let bridge = table
            .lines()
            .find(|l| l.starts_with("  primary    Bridge on DK16 "))
            .expect("the bridge on national road 16");
        assert!(bridge.contains(" FE 5460 9367 "), "{table}");
        assert!(bridge.contains(" Russia since D1 "), "{table}");
        assert!(
            table.lines().any(|l| l.ends_with(", retaken")),
            "NATO retakes the roads authority: {table}"
        );
    }

    /// The JSON data inside a replay page.
    fn replay_data(page: &str) -> Value {
        let start = page
            .find(r#"<script id="data" type="application/json">"#)
            .expect("data");
        let data = &page[start..];
        let data =
            &data[data.find('>').expect("a tag") + 1..data.find("</script>").expect("an end")];
        serde_json::from_str(data).expect("the data is JSON")
    }

    #[test]
    fn the_replay_holds_the_map_the_units_and_the_credits() {
        let world = sejny_run();
        let page = replay::page(world, None).unwrap_or_else(|e| panic!("{e}"));
        assert!(page.contains("<title>Sejny, movement test replay</title>"));
        assert!(page.contains(r#"<g id="land">"#), "the map is missing");
        let data = replay_data(&page);
        assert_eq!(data["view"], "master");
        assert_eq!(data["units"].as_array().expect("units").len(), 8);
        assert_eq!(data["frame"]["m_per_px"], 5.0);
        let credits = data["credits"].to_string();
        assert!(credits.contains("GUGiK"), "{credits}");
        assert!(
            credits.contains("© OpenStreetMap contributors"),
            "{credits}"
        );

        // Russia's replay holds only Russia's units and what its
        // commander sees.
        let data =
            replay_data(&replay::page(world, Some(Side::Russia)).unwrap_or_else(|e| panic!("{e}")));
        assert_eq!(data["view"], "russia");
        let units = data["units"].as_array().expect("units");
        assert_eq!(units.len(), 4);
        assert!(units.iter().all(|u| u["side"] == "russia"));
        assert!(!data["events"].to_string().contains("N3"));
        assert_eq!(data["contact"], false);
        // Units do not fight here, so nobody holds or takes objectives.
        assert!(data["control"].is_null());
    }

    #[test]
    fn the_replay_shows_who_saw_whom_and_each_sides_picture() {
        let world = contact_run();
        let data = replay_data(&replay::page(world, None).unwrap_or_else(|e| panic!("{e}")));
        assert_eq!(data["contact"], true);
        assert_eq!(data["seed"], 7);
        assert_eq!(data["stale_s"], 1800);
        let sight = data["sight"].as_array().expect("sight");
        assert!(
            sight
                .iter()
                .any(|s| s["w"] == "N3" && s["u"] == "R1" && s["sight"] == "reported"),
            "{sight:?}"
        );
        let contacts = data["contacts"].as_array().expect("contacts");
        assert_eq!(contacts.len(), 4);
        assert_eq!(contacts[0]["units"], json!(["N3", "R1"]));
        assert!(
            data["pictures"]["nato"]
                .as_array()
                .is_some_and(|p| !p.is_empty())
        );
        assert!(
            data["pictures"]["russia"]
                .as_array()
                .is_some_and(|p| !p.is_empty())
        );
        assert!(
            data["states"]
                .as_array()
                .expect("states")
                .iter()
                .any(|s| s["unit"] == "N3" && s["strength"] == "pressured")
        );

        // NATO's replay holds NATO's picture only, and no record of who
        // saw whom.
        let data =
            replay_data(&replay::page(world, Some(Side::Nato)).unwrap_or_else(|e| panic!("{e}")));
        assert!(data["sight"].as_array().is_some_and(Vec::is_empty));
        assert!(data["contacts"].as_array().is_some_and(Vec::is_empty));
        let pictures = data["pictures"].as_object().expect("pictures");
        assert_eq!(pictures.keys().collect::<Vec<_>>(), ["nato"]);
        let picture = pictures["nato"].to_string();
        for id in ["R1", "R2", "R3", "R4"] {
            assert!(!picture.contains(&format!("\"{id}\"")), "{picture}");
        }
        assert!(
            data["states"]
                .as_array()
                .expect("states")
                .iter()
                .all(|s| s["unit"].as_str().is_some_and(|u| u.starts_with('N')))
        );
    }

    #[test]
    fn the_day_replay_shows_who_holds_what_and_the_ways_on_and_off_the_map() {
        let world = day_run();
        let data = replay_data(&replay::page(world, None).unwrap_or_else(|e| panic!("{e}")));
        assert_eq!(data["end"], 22 * 3600);
        let control = &data["control"];
        assert_eq!(control["start"], "nato");
        let changes = control["changes"].as_array().expect("changes");
        assert!(!changes.is_empty());
        assert!(
            changes.iter().any(|c| c["holder"] == "russia"),
            "{changes:?}"
        );
        assert!(
            control["result"]
                .as_str()
                .is_some_and(|r| r.starts_with("Result: ")),
            "{control}"
        );
        assert!(
            control["secondary"]
                .as_str()
                .is_some_and(|r| r.starts_with("Secondary conditions. ")),
            "{control}"
        );
        // Each change names an objective, and objectives come before the
        // protected sites.
        let sites = data["sites"].as_array().expect("sites");
        let objectives = sites.iter().filter(|s| s["obj"].is_number()).count();
        assert!(
            changes
                .iter()
                .all(|c| c["i"].as_u64().is_some_and(|i| (i as usize) < objectives))
        );
        assert!(sites[objectives..].iter().all(|s| s["tier"] == "protected"));
        assert!(sites[..objectives].iter().all(|s| s["tier"] != "protected"));

        let ways = data["ways"].as_array().expect("ways");
        assert_eq!(ways.len(), 4);
        assert!(ways.iter().any(|w| w["side"] == "russia"
            && w["name"] == "the south edge, from national road 16 to the south-east corner"
            && w["from"] != w["to"]));
        let unit = |id: &str| {
            data["units"]
                .as_array()
                .expect("units")
                .iter()
                .find(|u| u["id"] == id)
                .cloned()
                .expect("the unit")
        };
        assert_eq!(
            unit("N7")["arrives"],
            json!({ "t": 9 * 3600 + 1800, "way": "national road 16 east, toward Lithuania" })
        );
        assert_eq!(unit("N6")["left"]["way"], "road 653 west, toward Suwałki");
        assert!(unit("N1")["arrives"].is_null() && unit("N1")["left"].is_null());

        // NATO's replay shows NATO's ways only, but the objectives' story
        // is public.
        let data =
            replay_data(&replay::page(world, Some(Side::Nato)).unwrap_or_else(|e| panic!("{e}")));
        let ways = data["ways"].as_array().expect("ways");
        assert_eq!(ways.len(), 3);
        assert!(ways.iter().all(|w| w["side"] == "nato"));
        assert_eq!(
            data["control"]["changes"].as_array().map(Vec::len),
            Some(changes.len())
        );
    }
}
