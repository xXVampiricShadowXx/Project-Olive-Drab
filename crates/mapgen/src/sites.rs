// SPDX-License-Identifier: AGPL-3.0-or-later
//! The first list of objectives and protected sites.
//!
//! The tiers come from placeholder rules, for the rule owner to change in
//! `sites.toml`:
//!
//! - **T2**, the tier of each kind of site found in OpenStreetMap, in
//!   [`classify`] and [`bridge`].
//! - **T3**, high ground: the hills that stand out most above the land
//!   around them, in [`hills`].
//! - **T4**, road junctions: where numbered roads meet, in [`junctions`].

use std::collections::{BTreeMap, BTreeSet};

use olive_drab_terrain::{Cover, Frame, Grid, Point, Road, Site, Tier, WatercourseKind};

use crate::elevation::Heights;
use crate::geom::{self, Pt, Rect};
use crate::osm::{Extract, Tags};

/// A site with its point in map metres, before it gets a grid reference.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub name: String,
    pub kind: String,
    pub tier: Tier,
    pub at: Pt,
    pub sources: Vec<String>,
}

impl Found {
    pub fn site(&self, frame: &Frame) -> Site {
        Site {
            name: self.name.clone(),
            kind: self.kind.clone(),
            tier: self.tier,
            grid_ref: frame.grid_ref(self.at.dm(), 4),
            sources: self.sources.clone(),
        }
    }
}

/// Placeholder T2: the kind and tier of a site from its OpenStreetMap
/// tags, or `None` for anything that is neither an objective nor
/// protected. Bridges and fords are handled apart, by [`bridge`].
pub fn classify(t: &Tags) -> Option<(&'static str, Tier)> {
    let is = |k: &str, v: &str| t.get(k).is_some_and(|x| x == v);
    let name = t.get("name").map(String::as_str).unwrap_or("");
    use Tier::*;
    // Police, fire service and government.
    if name.contains("Państwowej Straży Pożarnej") {
        return Some(("fire service headquarters", Primary));
    }
    if is("amenity", "fire_station") {
        return Some(if name.contains("Ochotnicza") || name.starts_with("OSP") {
            ("volunteer fire station", Tertiary)
        } else {
            ("fire station", Secondary)
        });
    }
    if is("amenity", "police") {
        let kind = if name.contains("Komenda Powiatowa") {
            "county police headquarters"
        } else {
            "police station"
        };
        return Some((kind, Primary));
    }
    if is("amenity", "townhall") || is("office", "government") || is("office", "administrative") {
        return if name.contains("Starostwo") {
            Some(("county office", Primary))
        } else if name.contains("Urząd Miasta") || name.contains("Urząd Miejski") {
            Some(("town hall", Primary))
        } else if name.contains("Urząd Gminy") {
            Some(("rural commune office", Primary))
        } else if name.contains("Zarząd Dróg") {
            Some(("roads authority", Secondary))
        } else if is("amenity", "townhall") {
            Some(("local government office", Primary))
        } else {
            // Inspectorates, the forestry office and the like.
            None
        };
    }
    if t.contains_key("military") || is("landuse", "military") {
        return Some(("military site", Primary));
    }
    // Power, communications, water and fuel.
    if is("power", "substation") {
        let volts = t
            .get("voltage")
            .map(|v| {
                v.split(';')
                    .filter_map(|x| x.trim().parse::<u32>().ok())
                    .max()
                    .unwrap_or(0)
            })
            .unwrap_or(0);
        // Small 20 kV transformer stations feed a street or two.
        return (volts >= 110_000).then_some(("substation", Primary));
    }
    if is("amenity", "courthouse") {
        return Some(("court", Secondary));
    }
    if is("amenity", "prison") {
        return Some(("prison", Secondary));
    }
    if is("amenity", "bts") || is("communication:mobile_phone", "yes") {
        return Some(("mobile phone mast", Secondary));
    }
    if is("man_made", "mast")
        || is("man_made", "communications_tower")
        || (is("man_made", "tower") && is("tower:type", "communication"))
    {
        return Some(("telecom mast", Secondary));
    }
    if is("man_made", "water_tower") {
        return Some(("water tower", Secondary));
    }
    if is("man_made", "water_works") {
        return Some(("water works", Secondary));
    }
    if is("man_made", "wastewater_plant") {
        return Some(("sewage works", Tertiary));
    }
    if is("amenity", "fuel") {
        return Some(("fuel station", Secondary));
    }
    if is("amenity", "post_office") {
        return Some(("post office", Secondary));
    }
    // Protected: marked on every map, never objectives.
    if is("amenity", "hospital") {
        return Some(("hospital", Protected));
    }
    if is("amenity", "clinic") {
        return Some(("clinic", Protected));
    }
    if is("historic", "monastery") || is("amenity", "monastery") || is("building", "monastery") {
        return Some(("monastery", Protected));
    }
    if is("amenity", "place_of_worship") || is("building", "synagogue") {
        let kind = if is("building", "chapel") {
            "chapel"
        } else if is("building", "synagogue") || is("religion", "jewish") {
            "synagogue"
        } else if is("religion", "christian") {
            "church"
        } else {
            "place of worship"
        };
        return Some((kind, Protected));
    }
    if is("amenity", "school") {
        return Some(("school", Protected));
    }
    if is("amenity", "kindergarten") {
        return Some(("kindergarten", Protected));
    }
    if is("amenity", "college") || is("amenity", "university") {
        return Some(("college", Protected));
    }
    if is("tourism", "museum") {
        return Some(("museum", Protected));
    }
    if is("landuse", "cemetery") || is("amenity", "grave_yard") || is("historic", "cemetery") {
        return Some(("cemetery", Protected));
    }
    if is("historic", "memorial") {
        return Some(("memorial", Protected));
    }
    if is("historic", "monument") {
        return Some(("monument", Protected));
    }
    if ["building", "church", "manor", "castle"]
        .iter()
        .any(|v| is("historic", v))
    {
        return Some(("historic building", Protected));
    }
    None
}

/// A road's number as people say it: national roads (one or two digits)
/// are `DK16`, the rest `road 653`. Where roads share a stretch, their
/// numbers come separated by `;`, and each is said in turn.
pub fn road_label(number: &str) -> String {
    let labels: Vec<String> = number
        .split(';')
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .map(|n| {
            if n.len() <= 2 && n.bytes().all(|b| b.is_ascii_digit()) {
                format!("DK{n}")
            } else {
                format!("road {n}")
            }
        })
        .collect();
    join(&labels)
}

/// What the builder knows about the water around a bridge.
pub struct Water<'a> {
    pub cover: &'a Grid<u8>,
    pub frame: &'a Frame,
    pub lines: &'a [(WatercourseKind, Option<String>, Vec<Pt>)],
}

impl Water<'_> {
    /// True when the line passes over a river: a river cell of the cover
    /// raster, which holds rivers drawn as areas and as lines.
    pub fn crosses_river(&self, line: &[Pt]) -> bool {
        let cell = f64::from(self.frame.cell_m);
        line.windows(2).any(|w| {
            let steps = (w[0].dist(w[1]) / (cell / 5.0)).ceil().max(1.0) as usize;
            (0..=steps).any(|k| {
                let t = k as f64 / steps as f64;
                let p = Pt::new(
                    w[0].x + t * (w[1].x - w[0].x),
                    w[0].y + t * (w[1].y - w[0].y),
                );
                self.frame
                    .cell(p.dm())
                    .and_then(|(c, r)| Cover::from_code(self.cover.get(c, r)))
                    == Some(Cover::River)
            })
        })
    }

    /// The name of the nearest named river or stream within `within`
    /// metres.
    pub fn name_near(&self, p: Pt, within: f64) -> Option<&str> {
        self.lines
            .iter()
            .filter_map(|(_, name, line)| Some((name.as_deref()?, geom::line_dist(p, line))))
            .filter(|(_, d)| *d <= within)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(name, _)| name)
    }

    /// The distance from `p` to the nearest watercourse of any kind.
    pub fn dist(&self, p: Pt) -> f64 {
        self.lines
            .iter()
            .map(|(_, _, line)| geom::line_dist(p, line))
            .fold(f64::INFINITY, f64::min)
    }
}

/// Placeholder T2 for bridges: bridges on main roads, and road bridges
/// over a river, are objectives; footbridges over a river are tertiary.
/// Bridges over ditches and streams on lesser roads are left out.
pub fn bridge(t: &Tags, line: &[Pt], water: &Water) -> Option<(String, String, Tier)> {
    let highway = t.get("highway")?.as_str();
    let over_river = water.crosses_river(line);
    let mid = geom::midpoint(line);
    let river = water
        .name_near(mid, 40.0)
        .unwrap_or("the river")
        .to_string();
    let over = |what: &str| {
        if river == "the river" {
            format!("{what} over the river")
        } else {
            format!("{what} over the {river}")
        }
    };
    let road = match (t.get("name"), t.get("ref")) {
        (Some(n), Some(r)) => format!("{n} ({})", road_label(r)),
        (Some(n), None) => n.clone(),
        (None, Some(r)) => road_label(r),
        (None, None) => match highway {
            "residential" | "living_street" => "a residential street".into(),
            "unclassified" => "a minor road".into(),
            "track" => "a farm track".into(),
            "service" => "a service road".into(),
            "road" => "a road".into(),
            other => {
                let words = other.replace('_', " ");
                let article = if words.starts_with(['a', 'e', 'i', 'o', 'u']) {
                    "an"
                } else {
                    "a"
                };
                format!("{article} {words} road")
            }
        },
    };
    let main = matches!(
        highway,
        "motorway" | "trunk" | "primary" | "motorway_link" | "trunk_link" | "primary_link"
    );
    let lesser = matches!(
        highway,
        "secondary" | "tertiary" | "secondary_link" | "tertiary_link"
    );
    let minor = matches!(
        highway,
        "unclassified" | "residential" | "service" | "track" | "living_street" | "road"
    );
    let foot = matches!(
        highway,
        "footway" | "path" | "cycleway" | "pedestrian" | "steps" | "bridleway"
    );
    let name = format!("Bridge on {road}");
    if main {
        let kind = if over_river {
            over("main road bridge")
        } else {
            "main road bridge".into()
        };
        Some((name, kind, Tier::Primary))
    } else if over_river && lesser {
        Some((name, over("road bridge"), Tier::Primary))
    } else if over_river && minor {
        Some((name, over("road bridge"), Tier::Secondary))
    } else if over_river && foot {
        let name = t
            .get("name")
            .map_or("Footbridge".to_string(), |n| format!("Footbridge, {n}"));
        Some((name, over("footbridge"), Tier::Tertiary))
    } else {
        None
    }
}

fn source(kind: &str, id: i64) -> String {
    format!("OpenStreetMap {kind} {id}")
}

/// Every objective and protected site OpenStreetMap shows on the map.
pub fn from_osm(x: &Extract, water: &Water, rect: Rect) -> Vec<Found> {
    let mut found = Vec::new();
    let mut push = |name: String, kind: String, tier: Tier, at: Pt, src: String| {
        if rect.contains(at) {
            found.push(Found {
                name,
                kind,
                tier,
                at,
                sources: vec![src],
            });
        }
    };
    let title = |t: &Tags, kind: &str| {
        t.get("name").cloned().unwrap_or_else(|| {
            let mut k = kind.to_string();
            k[..1].make_ascii_uppercase();
            k
        })
    };
    for n in &x.nodes {
        if n.tags.get("ford").is_some_and(|v| v != "no") {
            push(
                "Ford".into(),
                "ford".into(),
                Tier::Tertiary,
                n.at,
                source("node", n.id),
            );
        } else if let Some((kind, tier)) = classify(&n.tags) {
            push(
                title(&n.tags, kind),
                kind.into(),
                tier,
                n.at,
                source("node", n.id),
            );
        }
    }
    for a in &x.areas {
        if a.tags.contains_key("highway") {
            continue;
        }
        if let Some((kind, tier)) = classify(&a.tags) {
            push(
                title(&a.tags, kind),
                kind.into(),
                tier,
                a.center(),
                format!("OpenStreetMap {}", a.source),
            );
        }
    }
    // Bridges and fords on open ways. Footways on a road bridge are its
    // pavements, not footbridges of their own.
    let mut road_bridges: Vec<Vec<Pt>> = Vec::new();
    let mut foot_bridges = Vec::new();
    for w in x.ways.values().filter(|w| !w.is_closed()) {
        let line: Vec<Pt> = w.parts.concat();
        if w.tags.get("ford").is_some_and(|v| v != "no") {
            // A ford is where the way meets water.
            let at = line
                .iter()
                .copied()
                .min_by(|a, b| water.dist(*a).total_cmp(&water.dist(*b)))
                .unwrap_or_default();
            push(
                "Ford".into(),
                "ford".into(),
                Tier::Tertiary,
                at,
                source("way", w.id),
            );
            continue;
        }
        if !w.tags.get("bridge").is_some_and(|v| v != "no") {
            continue;
        }
        let Some((name, kind, tier)) = bridge(&w.tags, &line, water) else {
            continue;
        };
        if kind.starts_with("footbridge") {
            foot_bridges.push((name, kind, tier, line, w.id));
        } else {
            road_bridges.push(line.clone());
            push(name, kind, tier, geom::midpoint(&line), source("way", w.id));
        }
    }
    for (name, kind, tier, line, id) in foot_bridges {
        let mid = geom::midpoint(&line);
        if road_bridges.iter().any(|b| geom::line_dist(mid, b) < 30.0) {
            continue;
        }
        push(name, kind, tier, mid, source("way", id));
    }
    found
}

/// Joins sites of one tier that lie within `within` metres of each other,
/// such as a church and the monastery around it.
pub fn merge(found: Vec<Found>, within: f64) -> Vec<Found> {
    let n = found.len();
    let mut group: Vec<usize> = (0..n).collect();
    fn root(group: &mut [usize], mut i: usize) -> usize {
        while group[i] != i {
            group[i] = group[group[i]];
            i = group[i];
        }
        i
    }
    for i in 0..n {
        for j in i + 1..n {
            if found[i].tier == found[j].tier && found[i].at.dist(found[j].at) <= within {
                let (a, b) = (root(&mut group, i), root(&mut group, j));
                group[b] = a;
            }
        }
    }
    let mut groups: BTreeMap<usize, Vec<Found>> = BTreeMap::new();
    for (i, f) in found.into_iter().enumerate() {
        let r = root(&mut group, i);
        groups.entry(r).or_default().push(f);
    }
    groups
        .into_values()
        .map(|members| {
            let n = members.len() as f64;
            let at = members.iter().fold(Pt::default(), |m, f| {
                Pt::new(m.x + f.at.x / n, m.y + f.at.y / n)
            });
            let mut names: Vec<String> = Vec::new();
            let mut kinds: Vec<String> = Vec::new();
            let mut sources = Vec::new();
            for f in &members {
                if !names.contains(&f.name) {
                    names.push(f.name.clone());
                }
                if !kinds.contains(&f.kind) {
                    kinds.push(f.kind.clone());
                }
                sources.extend(f.sources.iter().cloned());
            }
            Found {
                name: join(&names),
                kind: join(&kinds),
                tier: members[0].tier,
                at,
                sources,
            }
        })
        .collect()
}

/// `a`, `a and b`, `a, b and c`.
pub fn join(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// Placeholder T3: the least height a hill must rise above the lowest
/// ground that joins it to a higher hill (its prominence) to be high
/// ground, and how many hills to take at most.
pub const HILL_PROMINENCE_M: f32 = 15.0;
pub const HILL_COUNT: usize = 8;

/// Placeholder T3: high ground. Every hill's prominence is measured on the
/// terrain model; the most prominent become tertiary objectives.
pub fn hills(h: &Heights) -> Vec<Found> {
    let cells = h.cells;
    let (columns, rows) = (cells.columns, cells.rows);
    let n = columns * rows;
    let mut order: Vec<u32> = (0..n as u32).collect();
    order.sort_by(|a, b| h.ground[*b as usize].total_cmp(&h.ground[*a as usize]));
    const NONE: u32 = u32::MAX;
    let mut parent = vec![NONE; n];
    let mut peak = vec![0u32; n];
    fn root(parent: &mut [u32], mut i: u32) -> u32 {
        while parent[i as usize] != i {
            let up = parent[parent[i as usize] as usize];
            parent[i as usize] = up;
            i = up;
        }
        i
    }
    // Each peak's prominence, found when its hill meets a higher one.
    let mut prominence: Vec<(u32, f32)> = Vec::new();
    for &i in &order {
        parent[i as usize] = i;
        peak[i as usize] = i;
        let (c, r) = (i as usize % columns, i as usize / columns);
        for dr in -1i64..=1 {
            for dc in -1i64..=1 {
                let (nc, nr) = (c as i64 + dc, r as i64 + dr);
                if (dc, dr) == (0, 0)
                    || nc < 0
                    || nr < 0
                    || nc >= columns as i64
                    || nr >= rows as i64
                {
                    continue;
                }
                let j = (nr as usize * columns + nc as usize) as u32;
                if parent[j as usize] == NONE {
                    continue;
                }
                let (a, b) = (root(&mut parent, i), root(&mut parent, j));
                if a == b {
                    continue;
                }
                let (pa, pb) = (peak[a as usize], peak[b as usize]);
                // On a tie the older hill keeps its peak.
                let (high, low) = if h.ground[pa as usize] > h.ground[pb as usize] {
                    (a, b)
                } else {
                    (b, a)
                };
                let low_peak = peak[low as usize];
                if low_peak != i {
                    prominence.push((low_peak, h.ground[low_peak as usize] - h.ground[i as usize]));
                }
                parent[low as usize] = high;
            }
        }
    }
    // The highest point's hill never meets a higher one.
    if let Some(&top) = order.first() {
        let lowest = order.last().map_or(0.0, |l| h.ground[*l as usize]);
        prominence.push((top, h.ground[top as usize] - lowest));
    }
    prominence.retain(|(_, p)| *p >= HILL_PROMINENCE_M);
    prominence.sort_by(|a, b| b.1.total_cmp(&a.1));
    prominence
        .into_iter()
        .take(HILL_COUNT)
        .map(|(i, p)| {
            let (c, r) = (i as usize % columns, i as usize / columns);
            let height = h.ground[i as usize];
            Found {
                name: format!("Hill {height:.0}"),
                kind: "high ground".into(),
                tier: Tier::Tertiary,
                at: cells.center(c, r),
                sources: vec![format!(
                    "GUGiK NMT: {height:.1} m above sea level, {p:.0} m above the saddle to higher ground"
                )],
            }
        })
        .collect()
}

/// How a Polish road number ranks: national (1 or 2 digits), voivodeship
/// (3 digits), county (4 digits and a letter) or commune (6 digits and a
/// letter).
pub fn road_rank(number: &str) -> u8 {
    let digits = number.bytes().take_while(u8::is_ascii_digit).count();
    match (digits, number.len() - digits) {
        (1..=2, 0) => 0,
        (3, 0) => 1,
        (4, _) => 2,
        _ => 3,
    }
}

/// Placeholder T4: road junctions where a national or voivodeship road
/// meets another numbered road. Junctions of two national or voivodeship
/// roads are secondary objectives, the rest tertiary. Points within
/// `within` metres, such as the arms of a roundabout, make one junction.
///
/// Two roads meet where they part: at a point where one stretch carries
/// one of them and not the other. Where roads share a stretch, such as
/// DK16 and road 653 east of Sejny, they do not meet along it, only at
/// its ends.
pub fn junctions(roads: &[Road], within: f64) -> Vec<Found> {
    // At each point, the numbers each stretch touching it carries.
    let mut at: BTreeMap<Point, Vec<BTreeSet<String>>> = BTreeMap::new();
    for road in roads {
        let Some(number) = road.number.as_ref() else {
            continue;
        };
        let numbers: BTreeSet<String> = number
            .split(';')
            .map(str::trim)
            .filter(|n| !n.is_empty() && road_rank(n) <= 2)
            .map(String::from)
            .collect();
        if numbers.is_empty() {
            continue;
        }
        let mut seen = BTreeSet::new();
        for p in &road.points {
            if seen.insert(*p) {
                at.entry(*p).or_default().push(numbers.clone());
            }
        }
    }
    let major = |n: &str| road_rank(n) <= 1;
    // Each meeting point: its numbers, and whether two national or
    // voivodeship roads part there.
    let mut meeting: Vec<(Pt, BTreeSet<String>, bool)> = Vec::new();
    for (p, sets) in at {
        let all: Vec<&String> = sets
            .iter()
            .flatten()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        let part = |x: &str, y: &str| sets.iter().any(|s| s.contains(x) != s.contains(y));
        let (mut meet, mut majors_meet) = (false, false);
        for (i, x) in all.iter().enumerate() {
            for y in &all[i + 1..] {
                if (major(x) || major(y)) && part(x, y) {
                    meet = true;
                    majors_meet |= major(x) && major(y);
                }
            }
        }
        if meet {
            let numbers = all.into_iter().cloned().collect();
            meeting.push((Pt::from_dm(p), numbers, majors_meet));
        }
    }
    // Join points close together.
    let mut joined: Vec<(Vec<Pt>, BTreeSet<String>, bool)> = Vec::new();
    for (p, numbers, majors_meet) in meeting {
        match joined
            .iter_mut()
            .find(|(points, _, _)| points.iter().any(|q| q.dist(p) <= within))
        {
            Some((points, all, both)) => {
                points.push(p);
                all.extend(numbers);
                *both |= majors_meet;
            }
            None => joined.push((vec![p], numbers, majors_meet)),
        }
    }
    joined
        .into_iter()
        .map(|(points, numbers, majors_meet)| {
            let n = points.len() as f64;
            let at = points
                .iter()
                .fold(Pt::default(), |m, p| Pt::new(m.x + p.x / n, m.y + p.y / n));
            let mut numbers: Vec<&String> = numbers.iter().collect();
            numbers.sort_by_key(|n| (road_rank(n), n.len(), (*n).clone()));
            let (majors, minors): (Vec<&String>, Vec<&String>) =
                numbers.into_iter().partition(|n| major(n));
            let mut labels: Vec<String> = majors.iter().map(|n| road_label(n)).collect();
            if minors.len() <= 2 {
                labels.extend(minors.iter().map(|n| road_label(n)));
            } else {
                labels.push(format!("{} county roads", minors.len()));
            }
            Found {
                name: format!("Junction of {}", join(&labels)),
                kind: "road junction".into(),
                tier: if majors_meet {
                    Tier::Secondary
                } else {
                    Tier::Tertiary
                },
                at,
                sources: vec!["BDOT10k roads".into()],
            }
        })
        .collect()
}

/// Puts sites in the order of the list: by tier, then kind, then name.
pub fn sort(found: &mut [Found]) {
    found.sort_by(|a, b| {
        (a.tier, &a.kind, &a.name)
            .cmp(&(b.tier, &b.kind, &b.name))
            .then(a.at.x.total_cmp(&b.at.x))
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::Cells;
    use olive_drab_terrain::{RoadKind, Surface};

    fn tags(pairs: &[(&str, &str)]) -> Tags {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn kinds_of_site_get_their_tiers() {
        let c = |p: &[(&str, &str)]| classify(&tags(p));
        assert_eq!(
            c(&[
                ("amenity", "townhall"),
                ("name", "Starostwo Powiatowe w Sejnach")
            ]),
            Some(("county office", Tier::Primary))
        );
        assert_eq!(
            c(&[
                ("amenity", "police"),
                ("name", "Komenda Powiatowa Policji w Sejnach")
            ]),
            Some(("county police headquarters", Tier::Primary))
        );
        assert_eq!(
            c(&[
                ("amenity", "fire_station"),
                ("name", "Ochotnicza Straż Pożarna w Żegarach")
            ]),
            Some(("volunteer fire station", Tier::Tertiary))
        );
        assert_eq!(
            c(&[
                ("office", "government"),
                ("name", "Komenda Powiatowa Państwowej Straży Pożarnej")
            ]),
            Some(("fire service headquarters", Tier::Primary))
        );
        assert_eq!(
            c(&[
                ("office", "government"),
                ("name", "Powiatowy Inspektorat Weterynarii")
            ]),
            None
        );
        assert_eq!(
            c(&[("power", "substation"), ("voltage", "110000;20000")]),
            Some(("substation", Tier::Primary))
        );
        assert_eq!(
            c(&[("power", "substation"), ("voltage", "20000;400")]),
            None
        );
        assert_eq!(
            c(&[("man_made", "mast"), ("communication:mobile_phone", "yes")]),
            Some(("mobile phone mast", Tier::Secondary))
        );
        assert_eq!(
            c(&[
                ("amenity", "community_centre"),
                ("building", "synagogue"),
                ("religion", "jewish")
            ]),
            Some(("synagogue", Tier::Protected))
        );
        assert_eq!(
            c(&[("historic", "monastery"), ("tourism", "museum")]),
            Some(("monastery", Tier::Protected))
        );
        assert_eq!(c(&[("historic", "wayside_cross")]), None);
        assert_eq!(c(&[("amenity", "pharmacy")]), None);
    }

    #[test]
    fn bridges_over_the_river_are_objectives() {
        let frame = Frame {
            utm_zone: 34,
            west_m: 648_000,
            south_m: 5_993_000,
            width_m: 100,
            height_m: 100,
            cell_m: 5,
        };
        // A river running north through the middle of the map.
        let mut cover = Grid::filled(20, 20, Cover::Open.code());
        for r in 0..20 {
            cover.set(10, r, Cover::River.code());
        }
        let lines = vec![(
            WatercourseKind::River,
            Some("Marycha".to_string()),
            vec![Pt::new(52.5, 0.0), Pt::new(52.5, 100.0)],
        )];
        let water = Water {
            cover: &cover,
            frame: &frame,
            lines: &lines,
        };
        let across = [Pt::new(45.0, 50.0), Pt::new(60.0, 50.0)];
        let beside = [Pt::new(10.0, 50.0), Pt::new(20.0, 50.0)];
        let b = |p: &[(&str, &str)], line: &[Pt]| bridge(&tags(p), line, &water);
        assert_eq!(
            b(
                &[
                    ("highway", "secondary"),
                    ("name", "Powstańców Sejneńskich"),
                    ("ref", "653")
                ],
                &across
            ),
            Some((
                "Bridge on Powstańców Sejneńskich (road 653)".into(),
                "road bridge over the Marycha".into(),
                Tier::Primary
            ))
        );
        assert_eq!(
            b(&[("highway", "track")], &across).map(|x| x.2),
            Some(Tier::Secondary)
        );
        assert_eq!(
            b(&[("highway", "footway")], &across).map(|x| x.2),
            Some(Tier::Tertiary)
        );
        assert_eq!(
            b(&[("highway", "primary"), ("ref", "16")], &beside),
            Some((
                "Bridge on DK16".into(),
                "main road bridge".into(),
                Tier::Primary
            ))
        );
        assert_eq!(
            b(&[("highway", "residential")], &beside),
            None,
            "over a ditch"
        );
    }

    #[test]
    fn neighbours_of_a_tier_merge() {
        let f = |name: &str, tier: Tier, x: f64| Found {
            name: name.into(),
            kind: "k".into(),
            tier,
            at: Pt::new(x, 0.0),
            sources: vec![name.into()],
        };
        let merged = merge(
            vec![
                f("Church", Tier::Protected, 0.0),
                f("Monastery", Tier::Protected, 50.0),
                f("Bridge", Tier::Primary, 20.0),
                f("School", Tier::Protected, 500.0),
            ],
            60.0,
        );
        assert_eq!(merged.len(), 3);
        let both = merged
            .iter()
            .find(|m| m.name == "Church and Monastery")
            .expect("merged");
        assert_eq!(both.at, Pt::new(25.0, 0.0));
        assert_eq!(both.kind, "k");
        assert_eq!(join(&["a".into(), "b".into(), "c".into()]), "a, b and c");
    }

    #[test]
    fn hills_are_found_by_prominence() {
        // Two hills on a 100 m slab: 140 m with a saddle at 110 m, and
        // 120 m joined to it at 110 m.
        let cells = Cells {
            columns: 40,
            rows: 3,
            cell: 5.0,
        };
        let mut ground = vec![100.0f32; 120];
        for r in 0..3 {
            for c in 0..40 {
                let x = c as f32;
                let v = if c < 20 {
                    140.0 - (x - 10.0).abs() * 3.0
                } else {
                    120.0 - (x - 30.0).abs() * 1.0
                };
                ground[r * 40 + c] = v.max(110.0);
            }
        }
        let h = Heights {
            cells,
            ground,
            surface: vec![0.0; 120],
        };
        let found = hills(&h);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].name, "Hill 140");
        assert_eq!(found[0].at.x, 52.5);
    }

    #[test]
    fn numbered_roads_meet_at_junctions() {
        let road = |number: &str, points: Vec<Point>| Road {
            kind: RoadKind::Main,
            surface: Surface::Paved,
            width_dm: None,
            bridge: false,
            name: None,
            number: Some(number.into()),
            points,
        };
        let roads = vec![
            road("16", vec![[0, 0], [1_000, 0]]),
            road("653", vec![[1_000, 0], [1_000, 1_000]]),
            road("653", vec![[1_000, 1_000], [2_000, 1_000]]),
            road("1170B", vec![[2_000, 1_000], [2_000, 2_000]]),
            road("101210B", vec![[0, 0], [0, 500]]),
        ];
        let found = junctions(&roads, 100.0);
        assert_eq!(found.len(), 2, "{found:?}");
        assert_eq!(found[0].name, "Junction of DK16 and road 653");
        assert_eq!(found[0].tier, Tier::Secondary);
        assert_eq!(found[1].name, "Junction of road 653 and road 1170B");
        assert_eq!(found[1].tier, Tier::Tertiary);

        // DK16 and road 653 share a stretch, which a county road joins
        // halfway: they meet only where they part, at its west end.
        let roads = vec![
            road("16", vec![[0, 0], [1_000, 0]]),
            road("653", vec![[0, 1_000], [1_000, 0]]),
            road("16;653", vec![[1_000, 0], [3_000, 0], [5_000, 0]]),
            road("16;653", vec![[5_000, 0], [9_000, 0]]),
            road("1176B", vec![[5_000, 0], [5_000, 3_000]]),
            road("2575B", vec![[30_000, 0], [31_000, 0]]),
            road("2576B", vec![[31_000, 0], [31_000, 1_000]]),
        ];
        let found = junctions(&roads, 100.0);
        assert_eq!(found.len(), 2, "{found:?}");
        assert_eq!(found[0].name, "Junction of DK16 and road 653");
        assert_eq!(found[0].tier, Tier::Secondary);
        assert_eq!((found[0].at.x, found[0].at.y), (100.0, 0.0));
        assert_eq!(found[1].name, "Junction of DK16, road 653 and road 1176B");
        assert_eq!(found[1].tier, Tier::Tertiary);
        assert_eq!(road_label("16;653"), "DK16 and road 653");
    }
}
