// SPDX-License-Identifier: AGPL-3.0-or-later
//! The ground questions: `at` (what is at a point) and `between` (what
//! lies between two points, and whether one can see the other).

use std::collections::BTreeMap;
use std::io::Write;
use std::path::Path;

use olive_drab_terrain::query::{self, Near, Obstacle, Thing};
use olive_drab_terrain::{Cover, Frame, Point, Terrain};

use crate::Failure;

/// At most this many lines in each list of `between`.
const MAX_STRETCHES: usize = 30;
const MAX_CROSSED: usize = 40;
const MAX_BLOCKED: usize = 12;

/// `between` lists stretches of cover at least this long, in metres.
const SHORTEST_STRETCH_M: f64 = 20.0;

/// Prints what is at a point.
pub fn at(map: &Path, reference: &str, out: &mut impl Write) -> Result<(), Failure> {
    let terrain = load(map)?;
    let f = terrain.frame();
    let (p, note) = locate(&terrain, reference)?;
    let here = terrain.here(p).expect("the point is on the map");
    let (lat, lon) = {
        let (e, n) = f.to_utm(p);
        f.utm().inverse(e, n)
    };
    writeln!(out, "{}{note}", f.grid_ref(p, 5))?;
    writeln!(
        out,
        "on the {} map, at {lat:.5}° N, {lon:.5}° E",
        terrain.manifest.name
    )?;
    writeln!(out)?;

    let slope = match here.downhill_deg {
        Some(bearing) => format!(
            ", sloping {} down to the {}",
            percent(here.slope_pct),
            query::compass(bearing)
        ),
        None => ", flat".into(),
    };
    row(
        out,
        "Ground",
        &format!("{:.1} m above sea level{slope}", here.ground_m),
    )?;
    row(out, "Cover", &cover_text(here.cover, here.wet))?;
    if here.surface_m > 0.0 {
        row(
            out,
            "Standing",
            &format!(
                "{:.1} m high: {}",
                here.surface_m,
                Obstacle::of(here.cover).label()
            ),
        )?;
    }
    if let Some(b) = here.building {
        row(out, "Building", &Thing::Building(b).describe())?;
    }
    if let Some(w) = here.water {
        row(out, "Water", &Thing::Water(w).describe())?;
    }
    if here.near.is_empty() {
        row(
            out,
            "Nearby",
            &format!("nothing drawn within {:.0} m", query::NEAR_M),
        )?;
    }
    // A street drawn in pieces shows once, at its nearest.
    let mut shown: Vec<String> = Vec::new();
    for n in &here.near {
        let what = n.thing.describe();
        if !shown.contains(&what) {
            let label = if shown.is_empty() { "Nearby" } else { "" };
            row(out, label, &near_text(n))?;
            shown.push(what);
        }
    }
    for (i, n) in here.sites.iter().enumerate() {
        row(out, if i == 0 { "Sites" } else { "" }, &near_text(n))?;
    }
    if let Some(place) = &here.place {
        row(out, "Place", &near_text(place))?;
    }
    Ok(())
}

/// Prints what lies between two points, and whether the first can see
/// the second.
pub fn between(
    map: &Path,
    from: &str,
    to: &str,
    eye_m: f64,
    target_m: f64,
    out: &mut impl Write,
) -> Result<(), Failure> {
    let terrain = load(map)?;
    let f = terrain.frame();
    let (a, note_a) = locate(&terrain, from)?;
    let (b, note_b) = locate(&terrain, to)?;
    if a == b {
        return Err(Failure::Other(
            "the two grid references name the same point".into(),
        ));
    }
    let line = terrain.between(a, b).expect("both points are on the map");
    let profile = &line.profile;

    row(
        out,
        "From",
        &format!(
            "{}{note_a}, ground {:.1} m above sea level",
            f.grid_ref(a, 5),
            profile.from_ground_m
        ),
    )?;
    row(
        out,
        "To",
        &format!(
            "{}{note_b}, ground {:.1} m",
            f.grid_ref(b, 5),
            profile.to_ground_m
        ),
    )?;
    row(
        out,
        "Line",
        &format!(
            "{} on a grid bearing of {:.0}° ({:04} mils), toward the {}",
            metres(profile.length_m),
            line.bearing_deg,
            query::mils(line.bearing_deg),
            query::compass(line.bearing_deg)
        ),
    )?;
    let (climb, descent) = profile.climb_and_descent_m();
    row(
        out,
        "Ground",
        &format!("climbs {climb:.0} m and falls {descent:.0} m on the way"),
    )?;
    if let Some((high, low)) = profile.highest_and_lowest() {
        for (word, s) in [("highest", high), ("lowest", low)] {
            row(
                out,
                "",
                &format!(
                    "{word} {:.1} m at {}, {} along",
                    s.ground_m,
                    short_ref(f, s.point),
                    metres(s.along_m)
                ),
            )?;
        }
    }

    writeln!(out)?;
    writeln!(out, "Cover along the line")?;
    let mut totals: BTreeMap<&str, f64> = BTreeMap::new();
    let mut wet = 0.0;
    for s in &line.stretches {
        *totals.entry(s.cover.label()).or_default() += s.to_m - s.from_m;
        if s.wet {
            wet += s.to_m - s.from_m;
        }
    }
    let mut totals: Vec<(&str, f64)> = totals.into_iter().collect();
    totals.sort_by(|x, y| y.1.total_cmp(&x.1));
    for (label, length) in totals {
        writeln!(
            out,
            "  {label:<10} {:>9}  {:>3.0}%",
            metres(length),
            length / profile.length_m * 100.0
        )?;
    }
    if wet > 0.0 {
        writeln!(out, "  of it wet ground: {}", metres(wet))?;
    }

    writeln!(out)?;
    writeln!(
        out,
        "Along the line, in stretches of {SHORTEST_STRETCH_M:.0} m or more"
    )?;
    let long: Vec<_> = line
        .stretches
        .iter()
        .filter(|s| s.to_m - s.from_m >= SHORTEST_STRETCH_M)
        .collect();
    for s in long.iter().take(MAX_STRETCHES) {
        writeln!(
            out,
            "  {:>9} to {:>9}  {}",
            metres(s.from_m),
            metres(s.to_m),
            cover_text(s.cover, s.wet)
        )?;
    }
    more(out, long.len(), MAX_STRETCHES)?;

    writeln!(out)?;
    if line.crossed.is_empty() {
        writeln!(
            out,
            "On the way: no roads, water, barriers, power lines or buildings"
        )?;
    } else {
        writeln!(out, "On the way")?;
    }
    for c in line.crossed.iter().take(MAX_CROSSED) {
        writeln!(
            out,
            "  {:>9}  {}, at {}",
            metres(c.along_m),
            c.thing.describe(),
            short_ref(f, c.point)
        )?;
    }
    more(out, line.crossed.len(), MAX_CROSSED)?;

    writeln!(out)?;
    let sight = profile.sight(eye_m, target_m);
    let verdict = if sight.is_clear() { "clear" } else { "blocked" };
    writeln!(
        out,
        "Line of sight, from {eye_m:.1} m above the ground here to {target_m:.1} m above the \
         ground there: {verdict}"
    )?;
    match (sight.lowest_seen_m, sight.mask) {
        (Some(low), _) if low <= 0.0 => writeln!(out, "  It sees the ground itself there.")?,
        (Some(low), Some(mask)) => writeln!(
            out,
            "  The lowest it sees there is {low:.1} m above the ground, over {} at {}, {} along.",
            mask.what.label(),
            short_ref(f, mask.point),
            metres(mask.along_m)
        )?,
        _ => writeln!(out, "  The two points are next to each other.")?,
    }
    for o in sight.blocked.iter().take(MAX_BLOCKED) {
        writeln!(
            out,
            "  {:>9} to {:>9}  {}, up to {:.1} m above the line, at {}",
            metres(o.from_m),
            metres(o.to_m),
            o.what.label(),
            o.above_m,
            short_ref(f, o.top)
        )?;
    }
    more(out, sight.blocked.len(), MAX_BLOCKED)?;
    Ok(())
}

fn load(map: &Path) -> Result<Terrain, Failure> {
    if !map.is_dir() {
        return Err(Failure::Other(format!(
            "there is no map at {}: run from the repository's top folder, or name the map's \
             folder with --map",
            map.display()
        )));
    }
    Terrain::load(map).map_err(|e| Failure::Other(e.to_string()))
}

/// The point a grid reference names, and a note on its precision when it
/// names a square larger than a metre.
fn locate(terrain: &Terrain, reference: &str) -> Result<(Point, String), Failure> {
    let f = terrain.frame();
    let square = f
        .grid_square(reference)
        .map_err(|e| Failure::Other(e.to_string()))?;
    let (e, n) = square.center();
    let p = f.from_utm(e, n);
    if !f.contains(p) {
        let (w, h) = f.size_dm();
        return Err(Failure::Other(format!(
            "{reference} is off the {} map, which runs from {} in the south-west to {} in the \
             north-east",
            terrain.manifest.name,
            f.grid_ref([0, 0], 5),
            f.grid_ref([w, h], 5)
        )));
    }
    let note = if square.digits() < 5 {
        let side = if square.side >= 1_000.0 {
            format!("{:.0} km", square.side / 1_000.0)
        } else {
            format!("{:.0} m", square.side)
        };
        format!(
            ", the middle of the {side} square {}",
            f.grid_ref(p, square.digits())
        )
    } else {
        String::new()
    };
    Ok((p, note))
}

/// A grid reference to 10 m without the zone and band, as people give
/// them inside one map: `FE 5361 9783`.
fn short_ref(f: &Frame, p: Point) -> String {
    let full = f.grid_ref(p, 4);
    match full.split_once(' ') {
        Some((_, rest)) => rest.to_string(),
        None => full,
    }
}

fn near_text(n: &Near<'_>) -> String {
    let way = if n.distance_m < 1.0 {
        "here".to_string()
    } else {
        format!(
            "{} {}",
            distance(n.distance_m),
            query::compass(n.bearing_deg)
        )
    };
    format!("{way:<11} {}", n.thing.describe())
}

fn cover_text(cover: Cover, wet: bool) -> String {
    if wet {
        format!("{}, wet", cover.label())
    } else {
        cover.label().to_string()
    }
}

fn percent(pct: f64) -> String {
    if pct < 10.0 {
        format!("{pct:.1}%")
    } else {
        format!("{pct:.0}%")
    }
}

/// A distance for a list: `35 m` or `1.2 km`.
fn distance(m: f64) -> String {
    if m < 1_000.0 {
        format!("{m:.0} m")
    } else {
        format!("{:.1} km", m / 1_000.0)
    }
}

/// Whole metres with a comma between thousands: `1,432 m`.
fn metres(m: f64) -> String {
    let digits = (m.round() as i64).unsigned_abs().to_string();
    let mut text = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            text.push(',');
        }
        text.push(c);
    }
    let sign = if m.round() < 0.0 { "-" } else { "" };
    format!("{sign}{text} m")
}

fn row(out: &mut impl Write, label: &str, value: &str) -> std::io::Result<()> {
    writeln!(out, "{label:<9} {value}")
}

fn more(out: &mut impl Write, total: usize, shown: usize) -> std::io::Result<()> {
    if total > shown {
        writeln!(out, "  and {} more", total - shown)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sejny() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/map/sejny")
    }

    fn text(f: impl FnOnce(&mut Vec<u8>) -> Result<(), Failure>) -> String {
        let mut out = Vec::new();
        if let Err(e) = f(&mut out) {
            panic!("{e}");
        }
        String::from_utf8(out).expect("text")
    }

    #[test]
    fn numbers_read_easily() {
        assert_eq!(metres(1_432.4), "1,432 m");
        assert_eq!(metres(999.6), "1,000 m");
        assert_eq!(metres(12.0), "12 m");
        assert_eq!(metres(1_234_567.0), "1,234,567 m");
        assert_eq!(distance(35.2), "35 m");
        assert_eq!(distance(1_250.0), "1.2 km");
        assert_eq!(percent(2.44), "2.4%");
        assert_eq!(percent(12.6), "13%");
    }

    #[test]
    fn at_answers_for_a_point_in_town() {
        let out = text(|out| at(&sejny(), "FE 53 98", out));
        assert!(
            out.starts_with("34U FE 53500 98500, the middle of the 1 km square 34U FE 53 98\n"),
            "{out}"
        );
        assert!(out.contains("on the Sejny map, at 54."), "{out}");
        assert!(out.contains("\nGround    1"), "{out}");
        assert!(out.contains("\nPlace     "), "{out}");
    }

    #[test]
    fn between_answers_and_judges_sight() {
        let out = text(|out| between(&sejny(), "FE 520 975", "FE 540 985", 1.7, 1.7, out));
        assert!(
            out.contains("\nLine      2,236 m on a grid bearing of 63°"),
            "{out}"
        );
        assert!(out.contains("\nCover along the line\n"), "{out}");
        assert!(out.contains("\nLine of sight, from 1.7 m above"), "{out}");
    }

    #[test]
    fn off_the_map_says_where_the_map_is() {
        let mut out = Vec::new();
        let Err(e) = at(&sejny(), "FE 40 90", &mut out) else {
            panic!("FE 40 90 is off the map");
        };
        assert!(
            e.to_string().contains(
                "off the Sejny map, which runs from 34U FE 48000 93000 in the south-west to 34U \
                 FF 58000 03000 in the north-east"
            ),
            "{e}"
        );
    }
}
