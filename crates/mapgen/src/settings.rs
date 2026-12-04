// SPDX-License-Identifier: AGPL-3.0-or-later
//! The settings file: where the map lies, and where each source of data
//! is downloaded from. `data/map/sejny/settings.toml` is the commented
//! example.

use std::path::Path;

use olive_drab_terrain::Frame;
use olive_drab_terrain::geo::TransverseMercator;
use serde::Deserialize;

use crate::{Error, Result};

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    pub map: MapSettings,
    pub osm: OsmSettings,
    pub topo: TopoSettings,
    pub elevation: ElevationSettings,
}

/// The map's square on the UTM grid.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MapSettings {
    /// The map's name, such as the town's.
    pub name: String,
    pub utm_zone: u8,
    /// UTM easting of the west edge and northing of the south edge, in
    /// metres.
    pub west_m: i32,
    pub south_m: i32,
    /// The side of the square, in metres.
    pub size_m: u32,
    /// The side of one raster cell, in metres.
    pub cell_m: u32,
}

/// OpenStreetMap, for objectives, protected sites, footbridges and fords.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OsmSettings {
    /// The Overpass API address to fetch from.
    pub overpass_url: String,
    /// The moment the data is taken from, such as `2026-12-01T00:00:00Z`,
    /// so every rebuild gets the same data.
    pub date: String,
}

/// BDOT10k, the 1:10,000 topographic database, for land cover, buildings,
/// roads, water and the rest.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TopoSettings {
    /// The county's package of shapefiles. The packages are listed at
    /// <https://opendata.geoportal.gov.pl/bdot10k/schemat2021/SHP/>, one
    /// folder per province, one file per county.
    pub url: String,
}

/// GUGiK's terrain and surface models, fetched in square tiles on the
/// national grid, PUWG 1992.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ElevationSettings {
    /// The Web Coverage Service of the terrain model (NMT) and the name of
    /// its coverage.
    pub terrain_url: String,
    pub terrain_coverage: String,
    /// The same for the surface model (NMPT).
    pub surface_url: String,
    pub surface_coverage: String,
    /// The south-west corner of the tiled square, as PUWG 1992 easting and
    /// northing in metres.
    pub west_m: i32,
    pub south_m: i32,
    /// The side of one tile, in metres, and the number of tiles along each
    /// side of the square.
    pub tile_m: u32,
    pub tiles: u32,
    /// The side of one cell of a tile, in metres. The service averages the
    /// models' 1 m and 0.5 m cells into cells this size.
    pub cell_m: u32,
}

impl Settings {
    /// Reads and checks a settings file.
    pub fn load(path: &Path) -> Result<Settings> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| Error::new(format!("could not read {}: {e}", path.display())))?;
        Settings::parse(&text).map_err(|e| Error::new(format!("{}: {e}", path.display())))
    }

    pub fn parse(text: &str) -> Result<Settings> {
        let settings: Settings = toml::from_str(text).map_err(|e| Error::new(e.to_string()))?;
        settings.check()?;
        Ok(settings)
    }

    /// The map's frame.
    pub fn frame(&self) -> Frame {
        let m = &self.map;
        Frame {
            utm_zone: m.utm_zone,
            west_m: m.west_m,
            south_m: m.south_m,
            width_m: m.size_m,
            height_m: m.size_m,
            cell_m: m.cell_m,
        }
    }

    /// The map's bounding box on PUWG 1992: west, south, east, north.
    pub fn national_bbox(&self) -> [f64; 4] {
        let frame = self.frame();
        let utm = frame.utm();
        let pl = TransverseMercator::PUWG_1992;
        let mut b = [
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        ];
        let size = f64::from(self.map.size_m);
        for i in 0..=10 {
            for j in 0..=10 {
                if i % 10 != 0 && j % 10 != 0 {
                    continue;
                }
                let e = f64::from(frame.west_m) + size * f64::from(i) / 10.0;
                let n = f64::from(frame.south_m) + size * f64::from(j) / 10.0;
                let (lat, lon) = utm.inverse(e, n);
                let (x, y) = pl.forward(lat, lon);
                b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
            }
        }
        b
    }

    /// The map's bounding box in latitude and longitude, widened by
    /// `margin` degrees: south, west, north, east, as Overpass wants it.
    pub fn latlon_bbox(&self, margin: f64) -> [f64; 4] {
        let frame = self.frame();
        let utm = frame.utm();
        let size = f64::from(self.map.size_m);
        let mut b = [
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        ];
        for (i, j) in [
            (0.0, 0.0),
            (1.0, 0.0),
            (0.0, 1.0),
            (1.0, 1.0),
            (0.5, 0.0),
            (0.5, 1.0),
        ] {
            let (lat, lon) = utm.inverse(
                f64::from(frame.west_m) + size * i,
                f64::from(frame.south_m) + size * j,
            );
            b = [b[0].min(lat), b[1].min(lon), b[2].max(lat), b[3].max(lon)];
        }
        let round = |v: f64, up: bool| {
            let k = 1000.0;
            if up {
                (v * k).ceil() / k
            } else {
                (v * k).floor() / k
            }
        };
        [
            round(b[0] - margin, false),
            round(b[1] - margin, false),
            round(b[2] + margin, true),
            round(b[3] + margin, true),
        ]
    }

    fn check(&self) -> Result<()> {
        let m = &self.map;
        if m.cell_m == 0 || !m.size_m.is_multiple_of(m.cell_m) {
            return Err(Error::new(format!(
                "[map] size_m, {}, is not a whole number of {} m cells",
                m.size_m, m.cell_m
            )));
        }
        let e = &self.elevation;
        if e.cell_m == 0 || !e.tile_m.is_multiple_of(e.cell_m) || e.tiles == 0 {
            return Err(Error::new(format!(
                "[elevation] tile_m, {}, is not a whole number of {} m cells",
                e.tile_m, e.cell_m
            )));
        }
        // The tiles must cover the map with a cell to spare on every side,
        // so every map cell can be sampled between four tile cells.
        let b = self.national_bbox();
        let spare = f64::from(e.cell_m);
        let (west, south) = (f64::from(e.west_m), f64::from(e.south_m));
        let side = f64::from(e.tile_m) * f64::from(e.tiles);
        if west > b[0] - spare
            || south > b[1] - spare
            || west + side < b[2] + spare
            || south + side < b[3] + spare
        {
            return Err(Error::new(format!(
                "[elevation] tiles from {west:.0}, {south:.0} over {side:.0} m do not cover the map, \
                 which runs from {:.0}, {:.0} to {:.0}, {:.0} on PUWG 1992",
                b[0], b[1], b[2], b[3]
            )));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sejny() -> Settings {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/map/sejny/settings.toml");
        Settings::load(&path).expect("data/map/sejny/settings.toml loads")
    }

    #[test]
    fn the_sejny_square_lies_on_both_grids() {
        let s = sejny();
        let b = s.national_bbox();
        // The square's corners, from PROJ: the grids are turned about 1.6
        // degrees against each other here.
        assert!((b[0] - 778_463.0).abs() < 2.0, "{b:?}");
        assert!((b[1] - 697_236.0).abs() < 2.0, "{b:?}");
        assert!((b[2] - 788_746.0).abs() < 2.0, "{b:?}");
        assert!((b[3] - 707_520.0).abs() < 2.0, "{b:?}");
        // Rounded outwards to 0.001 degrees, the box holds every corner.
        let ll = s.latlon_bbox(0.0);
        assert_eq!(ll, [54.06, 23.261, 54.154, 23.42]);
        let utm = s.frame().utm();
        for e in [648_000.0, 658_000.0] {
            for n in [5_993_000.0, 6_003_000.0] {
                let (lat, lon) = utm.inverse(e, n);
                assert!(ll[0] <= lat && lat <= ll[2], "{lat}");
                assert!(ll[1] <= lon && lon <= ll[3], "{lon}");
            }
        }
    }

    #[test]
    fn tiles_must_cover_the_map() {
        let mut text = std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/map/sejny/settings.toml"),
        )
        .expect("reads");
        text = text.replace("tiles = 8", "tiles = 7");
        assert!(
            Settings::parse(&text)
                .unwrap_err()
                .0
                .contains("do not cover the map")
        );
    }
}
