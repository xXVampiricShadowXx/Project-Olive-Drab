// SPDX-License-Identifier: AGPL-3.0-or-later
//! # Olive Drab map builder
//!
//! Builds a sector map for the rules engine from OpenStreetMap data, in the
//! same format as `data/map/base.toml`.
//!
//! 1. A settings file (`data/map/sejny/settings.toml`) says where the grid
//!    lies, which OpenStreetMap snapshot to use, and the numbers of the
//!    placeholder formulas.
//! 2. [`overpass_query`] writes the query that fetches that snapshot from
//!    the Overpass API. The `olive-drab-mapgen fetch` command sends it.
//! 3. [`build`] reads the answer and works out each sector's terrain, the
//!    river edges and crossings, names, approaches and control pairs. It
//!    writes the map, a report on how each result was reached, and an SVG
//!    preview.
//!
//! Every result is a **placeholder** from formulas M1 to M6 until the rule
//! owner sets it under `[choices]` in the settings file:
//!
//! | Formula | Decides | Module |
//! |---|---|---|
//! | M1 | Each sector's terrain | [`cover`] |
//! | M2 | Where the river runs between sectors | [`river`] |
//! | M3 | Where the river can be crossed | [`river`] |
//! | M4 | Sector names | [`design`] |
//! | M5 | Approaches | [`design`] |
//! | M6 | Control pairs and objectives | [`design`] |

pub mod cover;
pub mod design;
pub mod geo;
pub mod osm;
pub mod river;
pub mod settings;
pub mod write;

use std::collections::BTreeSet;

use olive_drab_sim::map::{Approach, ControlPair, Map, Objective, Terrain};
pub use olive_drab_sim::{Error, Result};

use crate::cover::SectorCover;
use crate::osm::{Extract, Pt};
use crate::river::CrossingPoint;
use crate::settings::Settings;

/// One sector's results.
#[derive(Clone, Debug)]
pub struct SectorPlan {
    pub id: String,
    pub name: String,
    /// Where the name came from, or that the rule owner chose it.
    pub name_source: String,
    pub terrain: Terrain,
    /// Every terrain label M1 found, most restrictive first.
    pub labels: Vec<Terrain>,
    /// True when the rule owner chose the terrain.
    pub terrain_chosen: bool,
    pub cover: SectorCover,
    /// The MGRS reference of the sector's south-west corner.
    pub grid_ref: String,
}

/// Everything the builder worked out.
#[derive(Clone, Debug)]
pub struct Plan {
    pub settings: Settings,
    pub sectors: Vec<SectorPlan>,
    pub river_lines: Vec<Vec<Pt>>,
    pub river_edges: Vec<String>,
    pub river_edges_chosen: bool,
    pub crossing_points: Vec<CrossingPoint>,
    pub crossings: Vec<String>,
    pub crossings_chosen: bool,
    pub approaches: Vec<Approach>,
    pub approaches_chosen: bool,
    pub objectives: Vec<Objective>,
    pub control_pairs: Vec<ControlPair>,
    pub pairs_chosen: bool,
    /// Main roads, for the preview.
    pub roads: Vec<Vec<Pt>>,
    /// Water areas, for the preview.
    pub water: Vec<Vec<Pt>>,
    /// When the Overpass database was last updated, as it reports.
    pub timestamp: Option<String>,
    /// Things the rule owner should look at.
    pub notes: Vec<String>,
}

/// The finished files.
#[derive(Clone, Debug)]
pub struct Built {
    pub plan: Plan,
    /// The map, in the engine's format.
    pub map: String,
    /// How each result was reached, in Markdown.
    pub report: String,
    /// A picture of the map.
    pub svg: String,
}

/// The Overpass QL query that fetches everything the builder reads.
pub fn overpass_query(settings: &Settings) -> String {
    let [s, w, n, e] = settings.bbox();
    format!(
        "[out:json][timeout:300][date:\"{date}\"][bbox:{s:.6},{w:.6},{n:.6},{e:.6}];\n\
         (\n\
         \x20 way[building]; relation[building];\n\
         \x20 way[landuse]; relation[landuse];\n\
         \x20 way[natural]; relation[natural];\n\
         \x20 way[leisure]; relation[leisure];\n\
         \x20 way[water]; relation[water];\n\
         \x20 way[waterway]; relation[waterway];\n\
         \x20 way[highway];\n\
         \x20 node[place]; way[place]; relation[place];\n\
         \x20 nwr[amenity=townhall];\n\
         \x20 node[natural~\"^(peak|hill)$\"];\n\
         );\n\
         out geom;\n",
        date = settings.osm.snapshot,
    )
}

/// Builds the map from an Overpass answer.
pub fn build(settings: &Settings, json: &str) -> Result<Built> {
    let extract = Extract::parse(json, settings)?;
    let plan = plan(settings, &extract)?;
    let map = write::map_toml(&plan);
    Map::from_toml(&map).map_err(|e| {
        Error::new(format!(
            "the built map does not load in the engine: {e}. If [choices] sets \
             river edges or crossings, check them. If not, this is a bug in the builder."
        ))
    })?;
    Ok(Built {
        report: write::report(&plan),
        svg: write::svg(&plan),
        map,
        plan,
    })
}

/// Runs formulas M1 to M6 and applies the rule owner's choices.
pub fn plan(settings: &Settings, extract: &Extract) -> Result<Plan> {
    let g = &settings.grid;
    let choices = &settings.choices;
    let mut notes = extract.warnings.clone();
    let id = |i: usize| settings.sector_id(i % g.columns, i / g.columns);
    let utm = settings.utm();

    // M1: terrain.
    let (covers, _raster) = cover::measure(settings, extract);
    let mut terrain = Vec::new();
    let mut labels = Vec::new();
    for c in &covers {
        let (t, l) = cover::terrain(c, &settings.terrain);
        terrain.push(t);
        labels.push(l);
    }
    let mut terrain_chosen = vec![false; covers.len()];
    for (sector, choice) in &choices.sectors {
        if let (Some(t), Some((col, row))) = (choice.terrain, settings.position(sector)) {
            terrain[row * g.columns + col] = t;
            terrain_chosen[row * g.columns + col] = true;
        }
    }

    // M2 and M3: the river.
    let river_lines = river::river_lines(settings, extract);
    if river_lines.is_empty() {
        notes.push(format!(
            "No river named {} was found, so the map has no river.",
            settings.river.name
        ));
    }
    let pair = |(a, b): (usize, usize)| format!("{}-{}", id(a), id(b));
    let river_edges = choices.river_edges.clone().unwrap_or_else(|| {
        river::river_edges(settings, &river_lines)
            .into_iter()
            .map(pair)
            .collect()
    });
    // The river edges in force, chosen or not, as sector index pairs. M3
    // and M6 work from these, so they follow the rule owner's river.
    let index = |s: &str| settings.position(s).map(|(c, r)| r * g.columns + c);
    let edge_set: BTreeSet<(usize, usize)> = river_edges
        .iter()
        .filter_map(|e| {
            let (a, b) = e.split_once('-')?;
            let (a, b) = (index(a)?, index(b)?);
            Some((a.min(b), a.max(b)))
        })
        .collect();
    let edges: Vec<(usize, usize)> = edge_set.iter().copied().collect();
    let crossing_points = river::crossing_points(settings, extract, &river_lines, &edges);
    let found_crossings: Vec<String> = crossing_points
        .iter()
        .map(|p| pair(p.edge))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let crossings = choices.crossings.clone().unwrap_or(found_crossings);

    // M4: names.
    let names = design::names(settings, extract, &terrain);

    // M5 and M6.
    let approaches = choices
        .approaches
        .clone()
        .unwrap_or_else(|| design::approaches(settings, extract));
    let (pairs, objectives, pair_notes) =
        design::control_pairs(settings, extract, &covers, &edge_set);
    let pairs_chosen = choices.control_pairs.is_some() || choices.objectives.is_some();
    let control_pairs = choices.control_pairs.clone().unwrap_or(pairs);
    let objectives = choices.objectives.clone().unwrap_or(objectives);
    if choices.control_pairs.is_none() {
        notes.extend(pair_notes);
    }

    let mut sectors = Vec::new();
    for (i, cover) in covers.iter().enumerate() {
        let sid = id(i);
        let chosen_name = choices.sectors.get(&sid).and_then(|c| c.name.clone());
        let (name, name_source) = match chosen_name {
            Some(n) => (n, "chosen by the rule owner".to_string()),
            None => (names[i].name.clone(), names[i].source.clone()),
        };
        if cover.water >= settings.terrain.water_flag {
            notes.push(format!(
                "{sid} is {:.0}% water. The rules have no water terrain, so it is {} from its land; units can walk into it.",
                cover.water * 100.0,
                terrain[i].label()
            ));
        }
        let (col, row) = (i % g.columns, i / g.columns);
        let sw = (
            g.west + col as f64 * g.sector_m,
            g.north - (row + 1) as f64 * g.sector_m,
        );
        sectors.push(SectorPlan {
            id: sid,
            name,
            name_source,
            terrain: terrain[i],
            labels: labels[i].clone(),
            terrain_chosen: terrain_chosen[i],
            cover: *cover,
            grid_ref: utm.mgrs(sw.0 + 0.5, sw.1 + 0.5, 3),
        });
    }

    let roads = extract
        .ways
        .values()
        .filter(|w| {
            w.tags
                .get("highway")
                .is_some_and(|h| settings.approaches.highways.contains(h))
        })
        .flat_map(|w| w.parts.clone())
        .collect();
    let water = extract
        .areas
        .iter()
        .filter(|a| osm::has_any(&a.tags, &settings.terrain.classes.water))
        .flat_map(|a| a.rings.clone())
        .collect();

    Ok(Plan {
        settings: settings.clone(),
        sectors,
        river_lines,
        river_edges,
        river_edges_chosen: choices.river_edges.is_some(),
        crossing_points,
        crossings,
        crossings_chosen: choices.crossings.is_some(),
        approaches,
        approaches_chosen: choices.approaches.is_some(),
        objectives,
        control_pairs,
        pairs_chosen,
        roads,
        water,
        timestamp: extract.timestamp.clone(),
        notes,
    })
}
