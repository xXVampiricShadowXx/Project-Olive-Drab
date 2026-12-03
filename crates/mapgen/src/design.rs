// SPDX-License-Identifier: AGPL-3.0-or-later
//! Formulas M4 to M6: sector names, approaches, and the control pairs and
//! objectives. These are game design, so every result is a placeholder
//! until the rule owner sets it under `[choices]` in the settings file.
//!
//! - **PLACEHOLDER formula M4, names.** A sector takes the name of the
//!   first kind of named feature found in it: a square; a neighbourhood,
//!   suburb, village or other named place; a lake, hill, wood or park; or
//!   else the street that runs longest through it. A sector with none is
//!   named by its terrain, such as `Fields H8`. Names are OpenStreetMap's
//!   `name` tags, in the local language. Places of worship, memorials,
//!   cemeteries, schools and hospitals are never used.
//! - **PLACEHOLDER formula M5, approaches.** Each map edge is one approach.
//!   Its entry sectors are the edge sectors a main road leaves the map
//!   through, and it is named after the most important of those roads. An
//!   edge no main road crosses is entered anywhere along it.
//! - **PLACEHOLDER formula M6, control pairs.** The town centre pair is the
//!   sector holding the town's OpenStreetMap place point and its most
//!   built-up neighbor on the same bank. The town hall pair is the sector
//!   holding the town hall and its most built-up neighbor on the same bank
//!   outside the first pair; if the town hall is inside the first pair, it
//!   is the most built-up same-bank pair next to it. Both pairs are also
//!   the objectives, as `central control` and `civic control`.

use std::collections::{BTreeMap, BTreeSet};

use olive_drab_sim::map::{Approach, ControlPair, Objective, Terrain};

use crate::cover::{SectorCover, clipped_length};
use crate::osm::{Extract, Pt, Tags, has};
use crate::settings::Settings;

/// A proposed name and where it came from.
#[derive(Clone, Debug, PartialEq)]
pub struct Name {
    pub name: String,
    pub source: String,
}

/// The sector index holding a point, if the point is on the grid.
pub fn sector_at(settings: &Settings, p: Pt) -> Option<usize> {
    let g = &settings.grid;
    let (col, row) = ((p.x / g.sector_m).floor(), (p.y / g.sector_m).floor());
    (col >= 0.0 && row >= 0.0 && (col as usize) < g.columns && (row as usize) < g.rows)
        .then(|| row as usize * g.columns + col as usize)
}

/// Every named point of interest: tagged nodes, and areas by their centre.
fn named_points(extract: &Extract) -> Vec<(&Tags, Pt, String)> {
    let nodes = extract
        .nodes
        .iter()
        .map(|n| (&n.tags, n.at, format!("node {}", n.id)));
    let areas = extract
        .areas
        .iter()
        .map(|a| (&a.tags, a.center(), a.source.clone()));
    nodes
        .chain(areas)
        .filter(|(tags, _, _)| tags.contains_key("name"))
        .collect()
}

/// Features never used for names or objectives.
fn sensitive(tags: &Tags) -> bool {
    [
        "amenity=place_of_worship",
        "amenity=grave_yard",
        "amenity=school",
        "amenity=kindergarten",
        "amenity=hospital",
        "amenity=clinic",
        "landuse=cemetery",
        "landuse=religious",
        "historic=memorial",
        "historic=monument",
        "building=church",
        "building=chapel",
        "building=synagogue",
        "building=mosque",
        "building=cathedral",
        "building=monastery",
    ]
    .iter()
    .any(|p| has(tags, p))
}

/// The kinds of feature M4 names a sector after, best first.
const NAME_TIERS: [(&str, &[&str]); 3] = [
    ("square", &["place=square", "highway=pedestrian"]),
    (
        "place",
        &[
            "place=quarter",
            "place=neighbourhood",
            "place=suburb",
            "place=village",
            "place=hamlet",
            "place=isolated_dwelling",
            "place=locality",
            "place=farm",
        ],
    ),
    (
        "landmark",
        &[
            "natural=water",
            "natural=peak",
            "natural=hill",
            "natural=wood",
            "landuse=forest",
            "leisure=park",
        ],
    ),
];

/// Streets M4 may name a sector after.
const STREETS: [&str; 10] = [
    "trunk",
    "primary",
    "secondary",
    "tertiary",
    "unclassified",
    "residential",
    "living_street",
    "pedestrian",
    "primary_link",
    "secondary_link",
];

/// Formula M4: a proposed name for every sector.
pub fn names(settings: &Settings, extract: &Extract, terrain: &[Terrain]) -> Vec<Name> {
    let g = &settings.grid;
    let count = g.columns * g.rows;
    let mut best: Vec<Option<(usize, f64, Name)>> = vec![None; count];
    let centre = |i: usize| Pt {
        x: ((i % g.columns) as f64 + 0.5) * g.sector_m,
        y: ((i / g.columns) as f64 + 0.5) * g.sector_m,
    };
    for (tags, at, source) in named_points(extract) {
        if sensitive(tags) {
            continue;
        }
        let Some(tier) = NAME_TIERS
            .iter()
            .position(|(_, patterns)| patterns.iter().any(|p| has(tags, p)))
        else {
            continue;
        };
        let Some(i) = sector_at(settings, at) else {
            continue;
        };
        let dist = at.dist(centre(i));
        let better = match &best[i] {
            None => true,
            Some((t, d, _)) => tier < *t || (tier == *t && dist < *d),
        };
        if better {
            best[i] = Some((
                tier,
                dist,
                Name {
                    name: tags["name"].clone(),
                    source: format!("{} ({source})", NAME_TIERS[tier].0),
                },
            ));
        }
    }

    // Otherwise the street that runs longest through the sector.
    let mut streets: Vec<BTreeMap<String, (f64, i64)>> = vec![BTreeMap::new(); count];
    for way in extract.ways.values() {
        let (Some(kind), Some(name)) = (way.tags.get("highway"), way.tags.get("name")) else {
            continue;
        };
        if !STREETS.contains(&kind.as_str()) {
            continue;
        }
        for seg in way.parts.iter().flat_map(|p| p.windows(2)) {
            for (i, street) in streets.iter_mut().enumerate() {
                let c = centre(i);
                let h = g.sector_m / 2.0;
                let len = clipped_length(seg[0], seg[1], (c.x - h, c.y - h, c.x + h, c.y + h));
                if len > 0.0 {
                    let entry = street.entry(name.clone()).or_insert((0.0, way.id));
                    entry.0 += len;
                }
            }
        }
    }

    (0..count)
        .map(|i| {
            if let Some((_, _, name)) = &best[i] {
                return name.clone();
            }
            let longest = streets[i]
                .iter()
                .max_by(|a, b| a.1.0.total_cmp(&b.1.0).then(b.0.cmp(a.0)));
            if let Some((name, (len, id))) = longest {
                return Name {
                    name: name.clone(),
                    source: format!("longest street, {len:.0} m (way {id})"),
                };
            }
            let word = match terrain[i] {
                Terrain::Open => "Fields",
                Terrain::Road => "Road",
                Terrain::Broken => "Rough ground",
                Terrain::Woods => "Woods",
                Terrain::Built => "Houses",
            };
            Name {
                name: format!(
                    "{word} {}",
                    settings.sector_id(i % g.columns, i / g.columns)
                ),
                source: "no named feature: terrain".to_string(),
            }
        })
        .collect()
}

/// A road in words for an approach name, such as `Road 653`.
fn road_label(tags: &Tags) -> String {
    match (tags.get("ref"), tags.get("name")) {
        (Some(r), _) => format!("Road {r}"),
        (None, Some(n)) => n.clone(),
        (None, None) => {
            let kind = tags.get("highway").map(String::as_str).unwrap_or("main");
            format!("{} road", capitalize(kind))
        }
    }
}

fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|f| f.to_uppercase().chain(c).collect())
        .unwrap_or_default()
}

/// Formula M5: one approach per map edge, north, east, south, west.
pub fn approaches(settings: &Settings, extract: &Extract) -> Vec<Approach> {
    let g = &settings.grid;
    let (w, h) = settings.size_m();
    let rank = |kind: &str| settings.approaches.highways.iter().position(|k| k == kind);
    // Per edge: (road rank, road label, edge sector index).
    let mut found: [Vec<(usize, String, usize)>; 4] = Default::default();
    for way in extract.ways.values() {
        let Some(r) = way.tags.get("highway").and_then(|k| rank(k)) else {
            continue;
        };
        let label = road_label(&way.tags);
        for seg in way.parts.iter().flat_map(|p| p.windows(2)) {
            let (p, q) = (seg[0], seg[1]);
            // Where the segment crosses each edge line, if it does.
            let across = |a: f64, b: f64, line: f64| (a < line) != (b < line);
            let at_y = |line: f64| p.x + (line - p.y) * (q.x - p.x) / (q.y - p.y);
            let at_x = |line: f64| p.y + (line - p.x) * (q.y - p.y) / (q.x - p.x);
            let checks = [
                (0, across(p.y, q.y, 0.0), at_y(0.0), true, 0),
                (1, across(p.x, q.x, w), at_x(w), false, g.columns - 1),
                (2, across(p.y, q.y, h), at_y(h), true, g.rows - 1),
                (3, across(p.x, q.x, 0.0), at_x(0.0), false, 0),
            ];
            for (edge, crosses, along, horizontal, fixed) in checks {
                let limit = if horizontal { w } else { h };
                if !crosses || !(0.0..limit).contains(&along) {
                    continue;
                }
                let k = (along / g.sector_m).floor() as usize;
                let index = if horizontal {
                    fixed * g.columns + k
                } else {
                    k * g.columns + fixed
                };
                found[edge].push((r, label.clone(), index));
            }
        }
    }

    let edges = [
        ("North", "N", (0..g.columns).collect::<Vec<_>>()),
        (
            "East",
            "E",
            (0..g.rows).map(|r| r * g.columns + g.columns - 1).collect(),
        ),
        (
            "South",
            "S",
            (0..g.columns)
                .map(|c| (g.rows - 1) * g.columns + c)
                .collect(),
        ),
        ("West", "W", (0..g.rows).map(|r| r * g.columns).collect()),
    ];
    edges
        .into_iter()
        .zip(found)
        .map(|((word, letter, whole_edge), roads)| {
            let id = |i: usize| settings.sector_id(i % g.columns, i / g.columns);
            match roads
                .iter()
                .min_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)))
            {
                Some((_, label, _)) => {
                    let sectors: BTreeSet<usize> = roads.iter().map(|r| r.2).collect();
                    Approach {
                        name: format!("{label} ({letter})"),
                        edge: word.to_lowercase(),
                        sectors: sectors.into_iter().map(id).collect(),
                    }
                }
                None => Approach {
                    name: format!("{word} edge ({letter})"),
                    edge: word.to_lowercase(),
                    sectors: whole_edge.into_iter().map(id).collect(),
                },
            }
        })
        .collect()
}

/// Formula M6: the town centre and town hall control pairs, and notes on
/// anything the formula had to fall back on.
pub fn control_pairs(
    settings: &Settings,
    extract: &Extract,
    covers: &[SectorCover],
    river_edges: &BTreeSet<(usize, usize)>,
) -> (Vec<ControlPair>, Vec<Objective>, Vec<String>) {
    let g = &settings.grid;
    let mut notes = Vec::new();
    let id = |i: usize| settings.sector_id(i % g.columns, i / g.columns);
    let built = |i: usize| covers[i].built;
    let same_bank = |a: usize, b: usize| !river_edges.contains(&(a.min(b), a.max(b)));
    let neighbors = |i: usize| {
        let (col, row) = (i % g.columns, i / g.columns);
        let mut n = Vec::new();
        if row > 0 {
            n.push(i - g.columns);
        }
        if col + 1 < g.columns {
            n.push(i + 1);
        }
        if row + 1 < g.rows {
            n.push(i + g.columns);
        }
        if col > 0 {
            n.push(i - 1);
        }
        n
    };
    // The most built-up same-bank neighbor of `i` outside `taken`.
    let partner = |i: usize, taken: &[usize]| {
        neighbors(i)
            .into_iter()
            .filter(|&n| same_bank(i, n) && !taken.contains(&n))
            .max_by(|&a, &b| built(a).total_cmp(&built(b)).then(b.cmp(&a)))
    };
    let most_built = || {
        (0..covers.len())
            .max_by(|&a, &b| built(a).total_cmp(&built(b)).then(b.cmp(&a)))
            .unwrap_or(0)
    };

    let town = extract.nodes.iter().find(|n| {
        ["place=town", "place=city", "place=village"]
            .iter()
            .any(|p| has(&n.tags, p))
            && n.tags.get("name") == Some(&settings.name)
    });
    let centre = match town.and_then(|n| sector_at(settings, n.at)) {
        Some(i) => i,
        None => {
            notes.push(format!(
                "No place point named {} is on the grid, so the town centre pair starts from the most built-up sector.",
                settings.name
            ));
            most_built()
        }
    };
    let mut first = vec![centre];
    first.extend(partner(centre, &first));

    let centre_pt = town.map(|n| n.at);
    let halls: Vec<Pt> = extract
        .nodes
        .iter()
        .filter(|n| has(&n.tags, "amenity=townhall"))
        .map(|n| n.at)
        .chain(
            extract
                .areas
                .iter()
                .filter(|a| has(&a.tags, "amenity=townhall"))
                .map(|a| a.center()),
        )
        .filter(|p| sector_at(settings, *p).is_some())
        .collect();
    let hall = halls.into_iter().min_by(|a, b| {
        let d = |p: &Pt| centre_pt.map_or(0.0, |c| p.dist(c));
        d(a).total_cmp(&d(b))
    });
    let mut second = Vec::new();
    match hall.and_then(|p| sector_at(settings, p)) {
        Some(h) if !first.contains(&h) => {
            second.push(h);
            second.extend(partner(h, &first));
        }
        found => {
            if found.is_none() {
                notes.push("No town hall is on the grid, so the second pair is the most built-up pair next to the town centre.".to_string());
            }
            let next = first
                .iter()
                .flat_map(|&f| neighbors(f).into_iter().filter(move |&n| same_bank(f, n)))
                .filter(|n| !first.contains(n))
                .max_by(|&a, &b| built(a).total_cmp(&built(b)).then(b.cmp(&a)));
            if let Some(n) = next {
                second.push(n);
                second.extend(partner(n, &first));
            }
        }
    }

    let mut pairs = Vec::new();
    let mut objectives = Vec::new();
    for (name, kind, mut cells) in [
        ("Town centre", "central control", first),
        ("Town hall", "civic control", second),
    ] {
        if cells.len() < 2 {
            notes.push(format!(
                "The {name} pair has no second sector on the same bank, so it was left out."
            ));
            continue;
        }
        cells.sort_by_key(|&i| (i % g.columns, i / g.columns));
        let sectors: Vec<String> = cells.into_iter().map(id).collect();
        pairs.push(ControlPair {
            name: name.to_string(),
            sectors: sectors.clone(),
        });
        objectives.push(Objective {
            name: name.to_string(),
            kind: kind.to_string(),
            sectors,
        });
    }
    (pairs, objectives, notes)
}
