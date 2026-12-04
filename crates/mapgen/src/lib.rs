// SPDX-License-Identifier: AGPL-3.0-or-later
//! # Olive Drab map builder
//!
//! Builds a terrain package (see `olive-drab-terrain`) for a real place
//! from open data:
//!
//! - **BDOT10k**, Poland's 1:10,000 topographic database, for the land
//!   cover, buildings, roads and paths, water, bridges, barriers, power
//!   lines, landmarks and places ([`topo`]).
//! - **NMT and NMPT**, Poland's terrain and surface models from airborne
//!   laser scanning, for the height of the ground and of whatever stands
//!   on it ([`elevation`]).
//! - **OpenStreetMap**, for objectives and protected sites, and footbridges
//!   and fords BDOT10k leaves out ([`sites`]).
//!
//! 1. A settings file (`data/map/sejny/settings.toml`) says where the map
//!    lies and where each source is downloaded from.
//! 2. `olive-drab-mapgen fetch` downloads the sources into a folder.
//! 3. [`build`] turns them into the package, a report and a preview.
//!
//! A few results are **placeholders** for the rule owner, each labelled:
//!
//! | Label | Decides | Where |
//! |---|---|---|
//! | T1 | A building's height where the surface model does not show it | [`building_heights`] |
//! | T2 | The tier of each kind of site | [`sites::classify`], [`sites::bridge`] |
//! | T3 | Which hills are high ground | [`sites::hills`] |
//! | T4 | Which road junctions are objectives | [`sites::junctions`] |

pub mod asc;
pub mod elevation;
pub mod geom;
pub mod osm;
pub mod preview;
pub mod report;
pub mod settings;
pub mod shp;
pub mod sites;
pub mod topo;

use std::path::Path;
use std::time::SystemTime;

use olive_drab_terrain::{
    Crossing, CrossingKind, FORMAT, Features, Grid, HeightFrom, Manifest, Site, Source, Terrain,
};
pub use olive_drab_terrain::{Error, Result};

use crate::elevation::{Heights, Model, Mosaic, SURFACE_FLOOR_M};
use crate::geom::{Pt, Rect};
use crate::osm::Extract;
use crate::settings::Settings;
use crate::sites::Found;

/// Where `fetch` keeps each source inside the download folder.
pub const OSM_FILE: &str = "osm.json";
pub const TOPO_DIR: &str = "topo";
pub const TOPO_SHAPES_DIR: &str = "topo/shp";
pub const ELEVATION_DIR: &str = "elevation";

/// The program and version, for the package's manifest.
pub const BUILT_BY: &str = concat!("olive-drab-mapgen ", env!("CARGO_PKG_VERSION"));

/// The credit GUGiK's data carries.
pub const GUGIK_TERMS: &str = "Główny Urząd Geodezji i Kartografii (GUGiK), \
     www.geoportal.gov.pl: free of charge and free to use for any purpose";

/// The credit OpenStreetMap's licence asks for.
pub const OSM_TERMS: &str = "© OpenStreetMap contributors, \
     Open Database License 1.0: https://www.openstreetmap.org/copyright";

/// The Overpass query for the sites: the map's square with a small
/// margin, as OpenStreetMap stood at the settings' date.
pub fn overpass_query(settings: &Settings) -> String {
    let [s, w, n, e] = settings.latlon_bbox(0.002);
    format!(
        "[out:json][timeout:300][date:\"{date}\"][bbox:{s:.3},{w:.3},{n:.3},{e:.3}];\n\
(\n\
  nwr[\"amenity\"~\"^(police|townhall|fire_station|hospital|clinic|school|kindergarten|college|university|place_of_worship|monastery|fuel|post_office|courthouse|prison|grave_yard|bts)$\"];\n\
  nwr[\"office\"~\"^(government|administrative)$\"];\n\
  nwr[\"military\"];\n\
  nwr[\"landuse\"~\"^(military|cemetery)$\"];\n\
  nwr[\"power\"=\"substation\"];\n\
  nwr[\"man_made\"~\"^(mast|tower|communications_tower|water_tower|water_works|wastewater_plant)$\"];\n\
  nwr[\"communication:mobile_phone\"=\"yes\"];\n\
  nwr[\"historic\"];\n\
  nwr[\"tourism\"=\"museum\"];\n\
  nwr[\"building\"~\"^(synagogue|monastery)$\"];\n\
  nwr[\"ford\"];\n\
  way[\"highway\"][\"bridge\"];\n\
);\n\
out geom;\n",
        date = settings.osm.date
    )
}

/// Everything a build makes.
pub struct Built {
    /// The package. Its sites are the ones in the existing `sites.toml`
    /// when there is one, or else the builder's list.
    pub terrain: Terrain,
    /// The builder's list of sites, with their points.
    pub found: Vec<Found>,
    pub report: String,
    pub preview: String,
}

/// A file's modification date, as `YYYY-MM-DD`.
pub fn file_date(path: &Path) -> Option<String> {
    let modified = std::fs::metadata(path).ok()?.modified().ok()?;
    let secs = modified
        .duration_since(SystemTime::UNIX_EPOCH)
        .ok()?
        .as_secs();
    Some(civil_date(secs / 86_400))
}

/// A day counted from 1 January 1970 as `YYYY-MM-DD`, by Howard Hinnant's
/// `civil_from_days`.
pub fn civil_date(days: u64) -> String {
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

/// Placeholder T1: the height of a building with no surface model reading,
/// from its floors.
pub const STOREY_M: f32 = 3.0;
pub const ROOF_M: f32 = 1.5;
/// Placeholder T1: a building reads as standing in the surface model when
/// the surface rises at least this high over its footprint.
pub const MEASURED_FLOOR_M: f32 = 2.5;

/// Placeholder T1: every building's height. Where the middle of at least
/// one cell lies inside the footprint and the surface there rises at least
/// [`MEASURED_FLOOR_M`], the highest such cell gives the height. Otherwise
/// [`STOREY_M`] per floor plus [`ROOF_M`] for the roof does.
pub fn building_heights(features: &mut Features, h: &Heights) {
    for b in &mut features.buildings {
        let rings: Vec<Vec<Pt>> = b
            .rings
            .iter()
            .map(|r| r.iter().map(|p| Pt::from_dm(*p)).collect())
            .collect();
        let mut top: Option<f32> = None;
        h.cells.fill(&rings, |c, r| {
            let s = h.surface_at(c, r);
            top = Some(top.map_or(s, |t| t.max(s)));
        });
        let (height, from) = match top {
            Some(t) if t >= MEASURED_FLOOR_M => (t, HeightFrom::Surface),
            _ => (
                f32::from(b.storeys.unwrap_or(1)) * STOREY_M + ROOF_M,
                HeightFrom::Storeys,
            ),
        };
        b.height_dm = elevation::to_dm(height);
        b.height_from = from;
    }
}

/// Bridges, footbridges and fords from OpenStreetMap that BDOT10k does not
/// have: those more than `apart` metres from all of its crossings.
fn osm_crossings(x: &Extract, features: &Features, rect: Rect, apart: f64) -> Vec<Crossing> {
    let known: Vec<Vec<Pt>> = features
        .crossings
        .iter()
        .map(|c| c.points.iter().map(|p| Pt::from_dm(*p)).collect())
        .collect();
    let mut out = Vec::new();
    for w in x.ways.values().filter(|w| !w.is_closed()) {
        let t = &w.tags;
        let ford = t.get("ford").is_some_and(|v| v != "no");
        let bridge = t.get("bridge").is_some_and(|v| v != "no");
        let Some(highway) = t.get("highway").map(String::as_str) else {
            continue;
        };
        if !ford && !bridge {
            continue;
        }
        let line: Vec<Pt> = w.parts.concat();
        let mid = geom::midpoint(&line);
        if !rect.contains(mid) || known.iter().any(|k| geom::line_dist(mid, k) < apart) {
            continue;
        }
        let kind = if ford {
            CrossingKind::Ford
        } else if matches!(
            highway,
            "footway" | "path" | "cycleway" | "pedestrian" | "steps" | "bridleway"
        ) {
            CrossingKind::Footbridge
        } else {
            CrossingKind::Bridge
        };
        for piece in geom::clip_line(&line, rect) {
            let points = geom::dm_line(&piece);
            if points.len() >= 2 {
                out.push(Crossing {
                    kind,
                    capacity_t: None,
                    width_dm: None,
                    name: t.get("name").cloned(),
                    points,
                    source: format!("OpenStreetMap way {}", w.id),
                });
            }
        }
    }
    for n in &x.nodes {
        if n.tags.get("ford").is_some_and(|v| v != "no") && rect.contains(n.at) {
            out.push(Crossing {
                kind: CrossingKind::Ford,
                capacity_t: None,
                width_dm: None,
                name: n.tags.get("name").cloned(),
                points: vec![n.at.dm()],
                source: format!("OpenStreetMap node {}", n.id),
            });
        }
    }
    out
}

/// Builds the package from the downloads in `cache`. `sites` is the
/// existing `sites.toml`, if there is one: the package keeps it.
pub fn build(settings: &Settings, cache: &Path, sites: Option<Vec<Site>>) -> Result<Built> {
    let frame = settings.frame();
    let rect = Rect {
        x0: 0.0,
        y0: 0.0,
        x1: f64::from(frame.width_m),
        y1: f64::from(frame.height_m),
    };

    let elevation_dir = cache.join(ELEVATION_DIR);
    let terrain_model = Mosaic::load(&elevation_dir, Model::Terrain, &settings.elevation)?;
    let surface_model = Mosaic::load(&elevation_dir, Model::Surface, &settings.elevation)?;
    let heights = Heights::sample(&frame, &terrain_model, &surface_model)?;
    drop((terrain_model, surface_model));

    let shapes = cache.join(TOPO_SHAPES_DIR);
    let mut topo = topo::read(&shapes, &frame, settings.national_bbox())?;

    let osm_path = cache.join(OSM_FILE);
    let json = std::fs::read_to_string(&osm_path).map_err(|e| {
        Error::new(format!(
            "could not read {}: {e}. Run the fetch command first",
            osm_path.display()
        ))
    })?;
    let extract = Extract::parse(&json, &frame)?;

    let extra = osm_crossings(&extract, &topo.features, rect, 20.0);
    topo.features.crossings.extend(extra);
    building_heights(&mut topo.features, &heights);

    let water = sites::Water {
        cover: &topo.cover,
        frame: &frame,
        lines: &topo.watercourse_lines,
    };
    let mut found = sites::merge(sites::from_osm(&extract, &water, rect), 60.0);
    found.extend(sites::hills(&heights));
    found.extend(sites::junctions(&topo.features.roads, 150.0));
    sites::sort(&mut found);

    let cells = heights.cells;
    let ground = Grid {
        columns: cells.columns,
        rows: cells.rows,
        cells: heights
            .ground
            .iter()
            .map(|g| elevation::to_dm(*g))
            .collect(),
    };
    let surface = Grid {
        columns: cells.columns,
        rows: cells.rows,
        cells: heights
            .surface
            .iter()
            .map(|s| {
                if *s < SURFACE_FLOOR_M {
                    0
                } else {
                    elevation::to_dm(*s)
                }
            })
            .collect(),
    };

    let topo_date = std::fs::read_dir(&shapes)
        .ok()
        .and_then(|entries| {
            entries
                .flatten()
                .map(|e| e.path())
                .find(|p| p.to_string_lossy().ends_with("OT_BUBD_A.shp"))
        })
        .and_then(|p| file_date(&p))
        .unwrap_or_else(|| "unknown".into());
    let elevation_date = elevation::tile_corners(&settings.elevation)
        .iter()
        .filter_map(|(w, s)| {
            file_date(&elevation_dir.join(elevation::tile_name(Model::Terrain, *w, *s)))
        })
        .max()
        .map_or("unknown".into(), |d| format!("downloaded {d}"));
    let e = &settings.elevation;
    let manifest = Manifest {
        format: FORMAT,
        name: settings.map.name.clone(),
        built_by: BUILT_BY.into(),
        frame,
        sources: vec![
            Source {
                name: "BDOT10k".into(),
                used_for: "land cover (cover.png), buildings, roads and paths, water, bridges, \
                           barriers, power lines, landmarks and places"
                    .into(),
                date: topo_date,
                url: settings.topo.url.clone(),
                licence: GUGIK_TERMS.into(),
            },
            Source {
                name: "NMT, the terrain model".into(),
                used_for: format!(
                    "the height of the ground (ground.png), from {} m cell averages",
                    e.cell_m
                ),
                date: elevation_date.clone(),
                url: e.terrain_url.clone(),
                licence: GUGIK_TERMS.into(),
            },
            Source {
                name: "NMPT, the surface model".into(),
                used_for: format!(
                    "the height of trees and buildings (surface.png) and buildings' heights, \
                     from {} m cell averages",
                    e.cell_m
                ),
                date: elevation_date,
                url: e.surface_url.clone(),
                licence: GUGIK_TERMS.into(),
            },
            Source {
                name: "OpenStreetMap".into(),
                used_for: "objectives and protected sites, and footbridges and fords BDOT10k \
                           leaves out"
                    .into(),
                date: settings
                    .osm
                    .date
                    .get(..10)
                    .unwrap_or(&settings.osm.date)
                    .into(),
                url: "https://www.openstreetmap.org".into(),
                licence: OSM_TERMS.into(),
            },
        ],
    };
    let kept = sites.is_some();
    let terrain = Terrain {
        manifest,
        ground,
        surface,
        cover: topo.cover,
        features: topo.features,
        sites: sites.unwrap_or_else(|| found.iter().map(|f| f.site(&frame)).collect()),
    };
    terrain.check()?;
    let report = report::write(&terrain, &found, &heights, &topo.notes, kept);
    let preview = preview::svg(&terrain, &heights)?;
    Ok(Built {
        terrain,
        found,
        report,
        preview,
    })
}

/// The comment at the top of `terrain.toml`.
pub fn manifest_header(name: &str) -> String {
    format!(
        "# {name}: a terrain package built by the map builder, olive-drab-mapgen.\n\
         # crates/README.md explains how to build it again. Do not edit it by hand.\n\
         #\n\
         # It holds OpenStreetMap data, so the package is under the Open Database\n\
         # License 1.0 (ODbL), as LICENSING.md explains.\n\
         # {OSM_TERMS}.\n\
         #\n\
         # It also holds BDOT10k, NMT and NMPT data from GUGiK, Poland's mapping\n\
         # agency: {GUGIK_TERMS}.\n\n"
    )
}

/// The comment at the top of `sites.toml`.
pub fn sites_header(name: &str) -> String {
    format!(
        "# Objectives and protected sites on the {name} map.\n\
         #\n\
         # This file is yours to edit: change a tier, remove a site, or add one\n\
         # with its grid reference read off preview.svg. The map builder wrote\n\
         # the first list and never overwrites this file.\n\
         #\n\
         # tier: primary, secondary or tertiary for objectives, which NATO holds\n\
         # at the start; protected for sites that are marked but never\n\
         # objectives.\n\
         # grid_ref: the site's MGRS reference, to 10 m. The site stands in the\n\
         # middle of that 10 m square.\n\
         #\n\
         # EVERY TIER IS A PLACEHOLDER from the builder's rules T2 to T4, which\n\
         # crates/README.md describes, until the rule owner sets it.\n\
         #\n\
         # Most sites come from OpenStreetMap, so this file is under the ODbL,\n\
         # as LICENSING.md explains.\n\
         # {OSM_TERMS}.\n\
         # High ground and road junctions come from GUGiK's NMT and BDOT10k.\n"
    )
}

/// A fresh, empty folder for a test's files, in the workspace's `target`
/// folder. Tests keep out of the system's temporary folder because its
/// place comes from the environment, which code scanning counts as input
/// from whoever runs the program.
#[cfg(test)]
pub(crate) fn scratch_dir(name: &str) -> std::path::PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/test-scratch")
        .join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("makes the test's folder");
    dir
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_become_dates() {
        assert_eq!(civil_date(0), "1970-01-01");
        assert_eq!(civil_date(20_531), "2026-03-19");
        assert_eq!(civil_date(20_791), "2026-12-04");
    }
}
