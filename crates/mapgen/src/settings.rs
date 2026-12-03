// SPDX-License-Identifier: AGPL-3.0-or-later
//! The settings file: where the grid lies, which OpenStreetMap snapshot to
//! use, the numbers of the placeholder formulas, and the rule owner's own
//! choices, which replace the formulas wherever they are given.
//!
//! `data/map/sejny/settings.toml` is the commented example.

use std::collections::BTreeMap;
use std::path::Path;

use olive_drab_sim::map::{Approach, ControlPair, Objective, Terrain};
use serde::Deserialize;

use crate::geo::Utm;
use crate::{Error, Result};

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    /// The map's name, such as the town's.
    pub name: String,
    pub grid: Grid,
    pub osm: OsmSettings,
    pub terrain: TerrainRule,
    pub river: RiverRule,
    pub approaches: ApproachRule,
    /// The rule owner's decisions. Each one replaces a formula's result.
    #[serde(default)]
    pub choices: Choices,
}

/// The sector grid, laid on the UTM grid.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Grid {
    pub utm_zone: u8,
    /// UTM easting of the grid's west edge, in metres.
    pub west: f64,
    /// UTM northing of the grid's north edge, in metres.
    pub north: f64,
    /// The side of one square sector, in metres.
    pub sector_m: f64,
    pub columns: usize,
    pub rows: usize,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OsmSettings {
    /// The moment the map data is taken from, such as
    /// `2026-12-01T00:00:00Z`, so every rebuild gets the same data.
    pub snapshot: String,
    /// Extra metres fetched around the grid, so roads and rivers that
    /// leave the grid are seen leaving it.
    pub margin_m: f64,
    /// The Overpass API address to fetch from.
    pub overpass_url: String,
}

/// Formula M1: each sector's terrain.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TerrainRule {
    /// The spacing of the sample points that measure ground cover.
    pub sample_m: f64,
    /// Share of the land in built-up use that makes a sector built.
    pub built_area: f64,
    /// Share of the land under buildings that makes a sector built.
    pub building_cover: f64,
    /// Share of the land under trees that makes a sector woods.
    pub woods: f64,
    /// Share of the land under trees and broken ground together that makes
    /// a sector broken.
    pub broken: f64,
    /// Metres of main road that make an otherwise open sector a road.
    pub road_m: f64,
    /// Which highways count as main roads.
    pub road_highways: Vec<String>,
    /// Share of a sector under water that gets it flagged as mostly water.
    pub water_flag: f64,
    /// Which tags put ground in each cover class. A tag is `key=value`, or
    /// `key=*` for any value but `no`. Buildings are `building=*`.
    pub classes: CoverClasses,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CoverClasses {
    pub water: Vec<String>,
    pub building: Vec<String>,
    pub built: Vec<String>,
    pub woods: Vec<String>,
    pub broken: Vec<String>,
}

/// Formulas M2 and M3: the river and its crossings.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RiverRule {
    /// The river's name in OpenStreetMap.
    pub name: String,
    /// Which `waterway` values count as the river's line.
    pub waterways: Vec<String>,
    /// Which highways crossing the river count as crossings.
    pub crossing_highways: Vec<String>,
}

/// Formula M5: the approaches.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ApproachRule {
    /// Which highways leaving the grid make an approach.
    pub highways: Vec<String>,
}

/// Decisions that replace a formula's result.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Choices {
    /// Per sector, a name or terrain, such as `C3 = { name = "Market" }`.
    #[serde(default)]
    pub sectors: BTreeMap<String, SectorChoice>,
    pub river_edges: Option<Vec<String>>,
    pub crossings: Option<Vec<String>>,
    pub approaches: Option<Vec<Approach>>,
    pub objectives: Option<Vec<Objective>>,
    pub control_pairs: Option<Vec<ControlPair>>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SectorChoice {
    pub name: Option<String>,
    pub terrain: Option<Terrain>,
}

impl Settings {
    pub fn load(path: &Path) -> Result<Settings> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| Error::new(format!("could not read {}: {e}", path.display())))?;
        Settings::parse(&text).map_err(|e| Error::new(format!("{}: {e}", path.display())))
    }

    pub fn parse(text: &str) -> Result<Settings> {
        let s: Settings = toml::from_str(text).map_err(|e| Error::new(e.to_string()))?;
        s.check()?;
        Ok(s)
    }

    fn check(&self) -> Result<()> {
        let g = &self.grid;
        if !(1..=60).contains(&g.utm_zone) {
            return Err(Error::new("utm_zone must be from 1 to 60"));
        }
        if g.columns == 0 || g.rows == 0 || g.columns > 26 {
            return Err(Error::new(
                "the grid needs 1 to 26 columns and at least 1 row",
            ));
        }
        if g.sector_m <= 0.0 {
            return Err(Error::new("sector_m must be more than 0"));
        }
        let t = &self.terrain;
        let per_side = g.sector_m / t.sample_m;
        if t.sample_m <= 0.0 || (per_side - per_side.round()).abs() > 1e-9 {
            return Err(Error::new("sample_m must divide sector_m exactly"));
        }
        for (what, share) in [
            ("built_area", t.built_area),
            ("building_cover", t.building_cover),
            ("woods", t.woods),
            ("broken", t.broken),
            ("water_flag", t.water_flag),
        ] {
            if !(0.0..=1.0).contains(&share) {
                return Err(Error::new(format!("{what} must be a share from 0 to 1")));
            }
        }
        for id in self.choices.sectors.keys() {
            if self.position(id).is_none() {
                return Err(Error::new(format!(
                    "choices.sectors names {id}, which is not on the grid"
                )));
            }
        }
        Ok(())
    }

    pub fn utm(&self) -> Utm {
        Utm {
            zone: self.grid.utm_zone,
        }
    }

    /// Column labels, west to east: A, B, C...
    pub fn columns(&self) -> Vec<String> {
        (0..self.grid.columns)
            .map(|c| char::from(b'A' + c as u8).to_string())
            .collect()
    }

    /// Row labels, north to south: 1, 2, 3...
    pub fn rows(&self) -> Vec<u32> {
        (1..=self.grid.rows as u32).collect()
    }

    /// The sector label at a column and row position, such as `C4`.
    pub fn sector_id(&self, col: usize, row: usize) -> String {
        format!("{}{}", char::from(b'A' + col as u8), row + 1)
    }

    /// The column and row position of a label such as `C4`.
    pub fn position(&self, id: &str) -> Option<(usize, usize)> {
        let mut chars = id.chars();
        let letter = chars.next()?;
        let col = (letter as usize).checked_sub('A' as usize)?;
        let row: usize = chars.as_str().parse().ok()?;
        (col < self.grid.columns && (1..=self.grid.rows).contains(&row)).then_some((col, row - 1))
    }

    /// Width and height of the grid, in metres.
    pub fn size_m(&self) -> (f64, f64) {
        let g = &self.grid;
        (g.columns as f64 * g.sector_m, g.rows as f64 * g.sector_m)
    }

    /// The south, west, north and east limits, in degrees, of everything to
    /// fetch: the grid plus the margin.
    pub fn bbox(&self) -> [f64; 4] {
        let utm = self.utm();
        let (w, h) = self.size_m();
        let m = self.osm.margin_m;
        let (west, north) = (self.grid.west - m, self.grid.north + m);
        let (east, south) = (self.grid.west + w + m, self.grid.north - h - m);
        let corners = [
            utm.inverse(west, north),
            utm.inverse(east, north),
            utm.inverse(west, south),
            utm.inverse(east, south),
        ];
        let lats = corners.map(|c| c.0);
        let lons = corners.map(|c| c.1);
        let min = |v: [f64; 4]| v.into_iter().fold(f64::INFINITY, f64::min);
        let max = |v: [f64; 4]| v.into_iter().fold(f64::NEG_INFINITY, f64::max);
        [min(lats), min(lons), max(lats), max(lons)]
    }
}
