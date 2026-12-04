// SPDX-License-Identifier: AGPL-3.0-or-later
//! Heights: GUGiK's terrain model (NMT, the bare ground) and surface model
//! (NMPT, the tops of trees and roofs), downloaded as tiles of cell
//! averages on the national grid, put together, and sampled at the middle
//! of each map cell.

use std::path::Path;

use olive_drab_terrain::Frame;
use olive_drab_terrain::geo::TransverseMercator;

use crate::asc;
use crate::geom::Cells;
use crate::settings::ElevationSettings;
use crate::{Error, Result};

/// Which model a tile holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    /// NMT: the bare ground.
    Terrain,
    /// NMPT: the ground with everything standing on it.
    Surface,
}

impl Model {
    pub fn short(self) -> &'static str {
        match self {
            Model::Terrain => "dtm",
            Model::Surface => "dsm",
        }
    }
}

/// The file name of one tile in the download folder.
pub fn tile_name(model: Model, west: i32, south: i32) -> String {
    format!("{}_{west}_{south}.asc", model.short())
}

/// The south-west corners of every tile, on PUWG 1992.
pub fn tile_corners(s: &ElevationSettings) -> Vec<(i32, i32)> {
    let tile = s.tile_m as i32;
    (0..s.tiles as i32)
        .flat_map(|j| (0..s.tiles as i32).map(move |i| (s.west_m + i * tile, s.south_m + j * tile)))
        .collect()
}

/// The request for one tile: a Web Coverage Service GetCoverage that asks
/// for the tile's square averaged into cells of `cell_m`.
pub fn tile_url(s: &ElevationSettings, model: Model, west: i32, south: i32) -> String {
    let (base, coverage) = match model {
        Model::Terrain => (&s.terrain_url, &s.terrain_coverage),
        Model::Surface => (&s.surface_url, &s.surface_coverage),
    };
    let (east, north) = (west + s.tile_m as i32, south + s.tile_m as i32);
    let cells = s.tile_m / s.cell_m;
    format!(
        "{base}?SERVICE=WCS&VERSION=2.0.1&REQUEST=GetCoverage&COVERAGEID={coverage}\
         &FORMAT=image/x-aaigrid&SUBSET=x({west},{east})&SUBSET=y({south},{north})\
         &SCALESIZE=x({cells}),y({cells})&INTERPOLATION=AVERAGE"
    )
}

/// All the tiles of one model, as one grid on PUWG 1992.
pub struct Mosaic {
    west: f64,
    south: f64,
    cell: f64,
    side: usize,
    /// Metres above sea level, row by row from the north-west corner. NaN
    /// where a tile has no value.
    values: Vec<f32>,
}

impl Mosaic {
    /// Reads every tile of a model from the download folder.
    pub fn load(dir: &Path, model: Model, s: &ElevationSettings) -> Result<Mosaic> {
        let per = (s.tile_m / s.cell_m) as usize;
        let side = per * s.tiles as usize;
        let mut values = vec![f32::NAN; side * side];
        let cell = f64::from(s.cell_m);
        for (west, south) in tile_corners(s) {
            let path = dir.join(tile_name(model, west, south));
            let text = std::fs::read_to_string(&path).map_err(|e| {
                Error::new(format!(
                    "could not read {}: {e}. Run the fetch command first",
                    path.display()
                ))
            })?;
            let g =
                asc::parse(&text).map_err(|e| Error::new(format!("{}: {e}", path.display())))?;
            let fits = g.columns == per
                && g.rows == per
                && (g.cell - cell).abs() < 1e-6
                && (g.west - f64::from(west)).abs() < 1e-3
                && (g.south - f64::from(south)).abs() < 1e-3;
            if !fits {
                return Err(Error::new(format!(
                    "{} is {} by {} cells of {} m from {}, {}; expected {per} by {per} of {cell} m from {west}, {south}",
                    path.display(),
                    g.columns,
                    g.rows,
                    g.cell,
                    g.west,
                    g.south
                )));
            }
            let i = ((west - s.west_m) / s.tile_m as i32) as usize;
            let j = ((south - s.south_m) / s.tile_m as i32) as usize;
            let top = side - (j + 1) * per;
            for r in 0..per {
                for c in 0..per {
                    values[(top + r) * side + i * per + c] =
                        g.values[r * per + c].unwrap_or(f32::NAN);
                }
            }
        }
        Ok(Mosaic {
            west: f64::from(s.west_m),
            south: f64::from(s.south_m),
            cell,
            side,
            values,
        })
    }

    /// The height at a point on PUWG 1992, between the middles of the four
    /// nearest cells. `None` off the tiles or where a cell has no value.
    pub fn sample(&self, easting: f64, northing: f64) -> Option<f32> {
        let north = self.south + self.side as f64 * self.cell;
        let fx = (easting - self.west) / self.cell - 0.5;
        let fy = (north - northing) / self.cell - 0.5;
        let last = (self.side - 1) as f64;
        if !(0.0..=last).contains(&fx) || !(0.0..=last).contains(&fy) {
            return None;
        }
        let c = (fx.floor() as usize).min(self.side - 2);
        let r = (fy.floor() as usize).min(self.side - 2);
        let (tx, ty) = ((fx - c as f64) as f32, (fy - r as f64) as f32);
        let at = |c: usize, r: usize| self.values[r * self.side + c];
        let (a, b, d, e) = (at(c, r), at(c + 1, r), at(c, r + 1), at(c + 1, r + 1));
        let v = (a * (1.0 - tx) + b * tx) * (1.0 - ty) + (d * (1.0 - tx) + e * tx) * ty;
        (!v.is_nan()).then_some(v)
    }
}

/// The heights of every map cell, in metres.
pub struct Heights {
    pub cells: Cells,
    /// The ground above sea level, row by row from the north-west corner.
    pub ground: Vec<f32>,
    /// The tops of trees, roofs and the like above the ground; zero where
    /// nothing stands.
    pub surface: Vec<f32>,
}

impl Heights {
    /// Samples both models at the middle of every map cell.
    pub fn sample(frame: &Frame, terrain: &Mosaic, surface: &Mosaic) -> Result<Heights> {
        let cells = Cells {
            columns: frame.columns(),
            rows: frame.rows(),
            cell: f64::from(frame.cell_m),
        };
        let utm = frame.utm();
        let pl = TransverseMercator::PUWG_1992;
        let n = cells.columns * cells.rows;
        let (mut ground, mut top) = (Vec::with_capacity(n), Vec::with_capacity(n));
        for row in 0..cells.rows {
            for column in 0..cells.columns {
                let p = cells.center(column, row);
                let (lat, lon) = utm.inverse(
                    f64::from(frame.west_m) + p.x,
                    f64::from(frame.south_m) + p.y,
                );
                let (e, n) = pl.forward(lat, lon);
                let missing = |what: &str| {
                    Error::new(format!(
                        "the {what} model has no value at {} (PUWG 1992 {e:.0}, {n:.0})",
                        frame.grid_ref(p.dm(), 4)
                    ))
                };
                let g = terrain.sample(e, n).ok_or_else(|| missing("terrain"))?;
                let s = surface.sample(e, n).ok_or_else(|| missing("surface"))?;
                ground.push(g);
                top.push((s - g).max(0.0));
            }
        }
        Ok(Heights {
            cells,
            ground,
            surface: top,
        })
    }

    pub fn ground_at(&self, column: usize, row: usize) -> f32 {
        self.ground[row * self.cells.columns + column]
    }

    pub fn surface_at(&self, column: usize, row: usize) -> f32 {
        self.surface[row * self.cells.columns + column]
    }
}

/// Anything standing lower than this over the ground is taken for the
/// ground itself: grass, crops, and the models' noise.
pub const SURFACE_FLOOR_M: f32 = 0.5;

/// Metres to the terrain package's whole decimetres.
pub fn to_dm(m: f32) -> u16 {
    (m * 10.0).round().clamp(0.0, f32::from(u16::MAX)) as u16
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings() -> ElevationSettings {
        ElevationSettings {
            terrain_url: "https://example.org/nmt".into(),
            terrain_coverage: "DTM".into(),
            surface_url: "https://example.org/nmpt".into(),
            surface_coverage: "DSM".into(),
            west_m: 1000,
            south_m: 2000,
            tile_m: 10,
            tiles: 2,
            cell_m: 5,
        }
    }

    fn tile(west: i32, south: i32, values: [f32; 4]) -> String {
        format!(
            "ncols 2\nnrows 2\nxllcorner {west}\nyllcorner {south}\ncellsize 5\n{} {}\n{} {}\n",
            values[0], values[1], values[2], values[3]
        )
    }

    #[test]
    fn tiles_join_into_one_grid() {
        let s = settings();
        assert_eq!(
            tile_corners(&s),
            vec![(1000, 2000), (1010, 2000), (1000, 2010), (1010, 2010)]
        );
        let url = tile_url(&s, Model::Surface, 1010, 2000);
        assert!(url.starts_with(
            "https://example.org/nmpt?SERVICE=WCS&VERSION=2.0.1&REQUEST=GetCoverage&COVERAGEID=DSM&"
        ));
        assert!(url.ends_with(
            "SUBSET=x(1010,1020)&SUBSET=y(2000,2010)&SCALESIZE=x(2),y(2)&INTERPOLATION=AVERAGE"
        ));
        let dir = std::env::temp_dir().join(format!("olive-drab-mosaic-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        // Heights rise 1 m per cell eastward and 10 m per cell northward.
        for (w, so) in tile_corners(&s) {
            let base = (w - 1000) as f32 / 5.0 + (so - 2000) as f32 / 5.0 * 10.0;
            let text = tile(w, so, [base + 10.0, base + 11.0, base, base + 1.0]);
            std::fs::write(dir.join(tile_name(Model::Terrain, w, so)), text).expect("writes");
        }
        let m = Mosaic::load(&dir, Model::Terrain, &s).expect("loads");
        assert_eq!(
            m.sample(1002.5, 2002.5),
            Some(0.0),
            "the south-west cell's middle"
        );
        assert_eq!(
            m.sample(1017.5, 2017.5),
            Some(33.0),
            "the north-east cell's middle"
        );
        assert_eq!(m.sample(1005.0, 2010.0), Some(15.5), "between four middles");
        assert_eq!(
            m.sample(1001.0, 2010.0),
            None,
            "less than half a cell from the edge"
        );
        assert!(
            Mosaic::load(&dir, Model::Surface, &s).is_err(),
            "no surface tiles"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn decimetres_round_and_stay_in_range() {
        assert_eq!(to_dm(163.24), 1632);
        assert_eq!(to_dm(-3.0), 0);
        assert_eq!(to_dm(1e6), u16::MAX);
    }
}
