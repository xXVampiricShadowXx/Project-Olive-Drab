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

/// Prints a run's log and where each unit is, at its end or, for a world
/// still running, now; and writes the JSON log and the replay if they
/// were asked for.
pub fn report(world: &World, args: &RunArgs, out: &mut impl Write) -> Result<(), Failure> {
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
                Some(format!(
                    "{} onto the map at {}",
                    if world.has_ended() {
                        "was to come"
                    } else {
                        "comes"
                    },
                    clock::format(t)
                )),
            ),
            (None, None) => (world.grid(unit.position(world.now())), None),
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
    use std::collections::HashMap;
    use std::path::PathBuf;
    use std::sync::OnceLock;

    use olive_drab_sim::clock::Time;
    use olive_drab_sim::units::Side;
    use olive_drab_viewer as viewer;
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
            n1.ends_with("fresh, steady, unprepared, holding"),
            "{table}"
        );
        // Part way through, a unit in a contact says which.
        let path = repo("data/scenarios/sejny-contact.toml");
        let mut world = World::from_scenario(Scenario::load(&path).expect("it loads"));
        world.advance_to(clock::parse("D1 08:20").expect("a time"));
        let out = text(|out| report(&world, &args, out));
        let table = &out[out.find("Units at D1 08:20:").expect("the table")..];
        let n3 = table
            .lines()
            .find(|l| l.starts_with("  N3 "))
            .expect("N3's line");
        assert!(n3.ends_with(", in contact 2"), "{table}");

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

    #[test]
    fn a_world_still_running_reports_and_replays_up_to_its_clock() {
        let path = repo("data/scenarios/sejny-day.toml");
        let mut world = World::from_scenario(Scenario::load(&path).expect("the Sejny day loads"));
        let nine = clock::parse("09:00").expect("a time");
        world.advance_to(nine);
        let args = RunArgs {
            scenario: path,
            seed: None,
            side: Some(Side::Nato),
            json: None,
            replay: None,
        };
        let out = text(|out| report(&world, &args, out));
        assert!(out.contains("\nUnits at D1 09:00:\n"), "{out}");
        let n7 = out
            .lines()
            .find(|l| l.starts_with("  N7 "))
            .expect("N7's line");
        assert!(
            n7.ends_with(", comes onto the map at D1 09:30"),
            "a unit yet to come: {n7}"
        );

        let page = replay::page(&world, Some(Side::Nato)).unwrap_or_else(|e| panic!("{e}"));
        let data = replay_data(&page);
        assert_eq!(data["end"], nine.seconds());
        let (mut app, mut shown) = play(&page);
        app.scrub(f64::from(nine.seconds()));
        shown.apply(&app.take_ops());
        assert_eq!(shown.get("clock"), "D1 09:00");
    }

    /// The JSON text inside a replay page, as the page hands it to the
    /// viewer.
    fn data_text(page: &str) -> &str {
        let start = page
            .find(r#"<script id="data" type="application/json">"#)
            .expect("data");
        let data = &page[start..];
        &data[data.find('>').expect("a tag") + 1..data.find("</script>").expect("an end")]
    }

    /// The JSON data inside a replay page.
    fn replay_data(page: &str) -> Value {
        serde_json::from_str(data_text(page)).expect("the data is JSON")
    }

    /// Whether the viewer read a JSON value as serde_json does.
    fn same(mine: &viewer::json::Value, theirs: &Value) -> bool {
        use viewer::json::Value as V;
        match (mine, theirs) {
            (V::Null, Value::Null) => true,
            (V::Bool(a), Value::Bool(b)) => a == b,
            (V::Num(_), Value::Number(n)) => mine.num() == n.as_f64(),
            (V::Str(a), Value::String(b)) => a == b,
            (V::Arr(a), Value::Array(b)) => {
                a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same(a, b))
            }
            (V::Obj(a), Value::Object(b)) => {
                a.len() == b.len() && a.iter().all(|(k, v)| b.get(k).is_some_and(|w| same(v, w)))
            }
            _ => false,
        }
    }

    /// The page as the viewer leaves it: each element's HTML or text by
    /// its id, and its attributes, classes, style and value by its id and
    /// their name.
    #[derive(Default)]
    struct Shown(HashMap<String, String>);

    impl Shown {
        /// Applies a batch of the viewer's changes, as the page's loader
        /// does.
        fn apply(&mut self, batch: &str) {
            for change in viewer::ops::split(batch) {
                let (key, value) = match change.as_slice() {
                    ["h" | "t", id, content] => (id.to_string(), *content),
                    ["a", id, name, value] => (format!("{id} {name}"), *value),
                    ["r", id, name] => {
                        self.0.remove(&format!("{id} {name}"));
                        continue;
                    }
                    ["c", id, class, on] => (format!("{id} .{class}"), *on),
                    ["v", id, value] => (format!("{id} value"), *value),
                    ["s", id, property, value] => (format!("{id} style {property}"), *value),
                    ["k", _] => continue,
                    _ => panic!("the page can't apply {change:?}"),
                };
                self.0.insert(key, value.to_string());
            }
        }

        fn get(&self, key: &str) -> &str {
            self.0.get(key).map_or("", String::as_str)
        }
    }

    /// Starts a replay page's viewer as the page does, on a map box 960
    /// by 640 pixels, and shows its first changes.
    fn play(page: &str) -> (viewer::App, Shown) {
        let mut app =
            viewer::App::new(data_text(page), 960.0, 640.0).unwrap_or_else(|e| panic!("{e}"));
        let mut shown = Shown::default();
        shown.apply(&app.take_ops());
        (app, shown)
    }

    /// Each group of the picture's overlay, as its opacity and its title.
    fn reports(shown: &Shown) -> Vec<(&str, &str)> {
        shown
            .get("reports")
            .split(r#"<g opacity=""#)
            .skip(1)
            .filter_map(|g| {
                let (opacity, rest) = g.split_once('"')?;
                let title = rest.split_once("<title>")?.1.split_once("</title>")?.0;
                Some((opacity, title))
            })
            .collect()
    }

    #[test]
    fn the_replay_darkens_the_land_at_night() {
        // The movement test, three hours earlier on a December morning.
        let path = repo("data/scenarios/sejny-movement.toml");
        let text = std::fs::read_to_string(&path)
            .expect("the movement test")
            .replace(
                "start = \"08:00\"",
                "start = \"05:00\"\ndate = \"2026-12-01\"\nutc_offset = \"+01:00\"",
            );
        let scenario =
            Scenario::parse(&text, &repo("data/scenarios")).unwrap_or_else(|e| panic!("{e}"));
        let mut world = World::from_scenario(scenario);
        world.run();
        let page = replay::page(&world, None).unwrap_or_else(|e| panic!("{e}"));
        let data = replay_data(&page);
        // Night until first light at 06:41, then twilight until sunrise
        // at 07:23.
        assert_eq!(
            data["light"].to_string(),
            r#"[{"from":18000,"kind":"night","until":24060},{"from":24060,"kind":"twilight","until":26580}]"#
        );
        let (mut app, mut shown) = play(&page);
        assert!(
            shown.get("lane").starts_with(r#"<div class="dark night" "#),
            "{}",
            shown.get("lane")
        );
        assert!(!shown.0.contains_key("key-light hidden"), "the key says so");
        assert_eq!(shown.get("dark width"), "2000");
        for (at, opacity) in [("05:30", "0.4"), ("07:00", "0.2"), ("09:00", "0")] {
            app.scrub(f64::from(clock::parse(at).expect("a time").seconds()));
            shown.apply(&app.take_ops());
            assert_eq!(shown.get("dark opacity"), opacity, "at {at}");
        }

        // A run without a date never darkens.
        let page = replay::page(sejny_run(), None).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(replay_data(&page)["light"].to_string(), "[]");
        let (_, shown) = play(&page);
        assert!(shown.0.contains_key("key-light hidden"));
        assert_eq!(shown.get("dark opacity"), "0");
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
        // A report loses a step of confidence for every 30 minutes since
        // it was made (J2). The replay holds the moments it does, until
        // the next report of the same enemy.
        assert!(data.get("stale_s").is_none());
        let russia = data["pictures"]["russia"].as_array().expect("a picture");
        let late = russia
            .iter()
            .find(|r| r["t"] != r["reported"] && r["aged"].as_array().is_some_and(|a| a.len() == 4))
            .expect("a report that reached the picture after it was made, and aged out");
        let made = late["reported"].as_u64().expect("a time");
        assert_eq!(
            late["aged"],
            json!([
                [late["t"], "confirmed"],
                [made + 1800, "reported"],
                [made + 3600, "suspected"],
                [made + 5400, "none"]
            ])
        );
        for (i, r) in russia.iter().enumerate() {
            let aged = r["aged"].as_array().expect("steps");
            assert_eq!(aged[0][0], r["t"]);
            if let Some(next) = russia[i + 1..].iter().find(|n| n["label"] == r["label"]) {
                let next = next["t"].as_u64().expect("a time");
                assert!(
                    aged[1..]
                        .iter()
                        .all(|a| a[0].as_u64().is_some_and(|t| t < next))
                );
            }
        }
        let sight = data["sight"].as_array().expect("sight");
        assert!(
            sight
                .iter()
                .any(|s| s["w"] == "N3" && s["u"] == "R1" && s["sight"] == "reported"),
            "{sight:?}"
        );
        let contacts = data["contacts"].as_array().expect("contacts");
        assert_eq!(contacts.len(), 5);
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

    #[test]
    fn every_replay_page_carries_the_viewer_and_data_it_reads() {
        for page in [
            replay::page(sejny_run(), None),
            replay::page(contact_run(), Some(Side::Nato)),
            replay::page(day_run(), Some(Side::Russia)),
        ] {
            let page = page.unwrap_or_else(|e| panic!("{e}"));
            for placeholder in ["{{TITLE}}", "{{LAND}}", "{{DATA}}", "{{VIEWER}}"] {
                assert!(!page.contains(placeholder), "{placeholder} is left");
            }
            // The viewer is WebAssembly: "\0asm" first, in base64.
            assert!(page.contains(r#"<script id="viewer" type="application/wasm">AGFzbQ"#));
            let mine = viewer::json::parse(data_text(&page)).unwrap_or_else(|e| panic!("{e}"));
            assert!(same(&mine, &replay_data(&page)));
        }
    }

    #[test]
    fn the_viewer_opens_at_the_first_contact_and_its_clock_reads_as_the_engines() {
        let page = replay::page(contact_run(), None).unwrap_or_else(|e| panic!("{e}"));
        let data = replay_data(&page);
        let (mut app, mut shown) = play(&page);
        let first = data["states"]
            .as_array()
            .expect("states")
            .iter()
            .filter(|s| !s["contact"].is_null())
            .filter_map(|s| s["t"].as_u64())
            .min()
            .expect("a contact");
        assert_eq!(app.time(), first as f64);
        assert_eq!(
            shown.get("clock"),
            Time::from_seconds(first as u32).to_string()
        );
        let contacts = shown.get("contacts");
        assert!(contacts.contains(">Contact 1</text>"), "{contacts}");
        let n3 = data["units"]
            .as_array()
            .expect("units")
            .iter()
            .position(|u| u["id"] == "N3")
            .expect("N3");
        let status = shown.get(&format!("u{n3}-st"));
        assert!(status.ends_with("; in contact 1"), "{status}");

        // The time bar moves to whole seconds, and the clock shows them.
        for (t, s) in [
            (28_800.0, 28_800),
            (29_460.4, 29_460),
            (30_000.5, 30_001),
            (37_800.0, 37_800),
        ] {
            app.scrub(t);
            shown.apply(&app.take_ops());
            assert_eq!(shown.get("clock"), Time::from_seconds(s).to_string());
            assert_eq!(shown.get("time value"), s.to_string());
        }
    }

    #[test]
    fn the_viewer_fades_a_sides_reports_as_they_age() {
        let page = replay::page(contact_run(), Some(Side::Nato)).unwrap_or_else(|e| panic!("{e}"));
        let (mut app, mut shown) = play(&page);
        app.scrub(replay_data(&page)["end"].as_f64().expect("an end"));
        shown.apply(&app.take_ops());
        // By the end, NATO's last report of enemy 1 is more than 90
        // minutes old, and its report of enemy 3 is new.
        let reports = reports(&shown);
        assert!(
            reports.iter().any(|(opacity, title)| *opacity == "0.35"
                && title.starts_with("enemy 1: ")
                && title.contains("; now too old to trust")),
            "{reports:?}"
        );
        assert!(
            reports.iter().any(|(opacity, title)| *opacity == "1"
                && title.starts_with("enemy 3: ")
                && title.contains("; now confirmed")),
            "{reports:?}"
        );
        // A side's replay shows no contacts.
        assert_eq!(shown.get("contacts"), "");
    }

    #[test]
    fn the_viewer_shows_the_days_result_and_one_sides_view() {
        let page = replay::page(day_run(), None).unwrap_or_else(|e| panic!("{e}"));
        let data = replay_data(&page);
        let (mut app, mut shown) = play(&page);
        assert_eq!(shown.get("result .final"), "0");
        assert_eq!(shown.get("reports"), "");
        app.scrub(data["end"].as_f64().expect("an end"));
        shown.apply(&app.take_ops());
        assert_eq!(shown.get("result .final"), "1");
        let result = shown.get("result");
        assert!(result.starts_with("Result: "), "{result}");

        // Russia's view lists Russia's units only, keeps Russia's and the
        // public log lines, and shows Russia's picture of the enemy.
        app.act("side:russia", 0.0);
        shown.apply(&app.take_ops());
        assert_eq!(shown.get("view-russia aria-pressed"), "true");
        assert_eq!(shown.get("view-all aria-pressed"), "false");
        let listed: Vec<&str> = shown
            .get("unitlist")
            .split(r#" data-unit=""#)
            .skip(1)
            .filter_map(|b| b.split('"').next())
            .collect();
        let russian: Vec<String> = data["units"]
            .as_array()
            .expect("units")
            .iter()
            .enumerate()
            .filter(|(_, u)| u["side"] == "russia")
            .map(|(i, _)| i.to_string())
            .collect();
        assert!(!russian.is_empty());
        assert_eq!(listed, russian);
        let log = shown.get("log");
        assert!(
            log.split(r#"<button type="button" class=""#)
                .skip(1)
                .all(|b| b.starts_with(r#"russia""#) || b.starts_with(r#"public""#)),
            "{log}"
        );
        assert!(!reports(&shown).is_empty());
    }
}
