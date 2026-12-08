// SPDX-License-Identifier: AGPL-3.0-or-later
//! # Olive Drab terrain
//!
//! A terrain package is one folder that holds a real place as the game
//! plays on it: the height of the ground, what covers it, and every
//! building, road, river and site. The map builder (`olive-drab-mapgen`)
//! writes it from open data, and the engine reads it. Both use the types
//! in this crate, so they always agree on the format.
//!
//! The folder holds six files. The map builder writes the first five; the
//! sixth, the list of objectives and protected sites, it writes only once,
//! and after that it is the rule owner's to edit.
//!
//! | File | Holds |
//! |---|---|
//! | `terrain.toml` | The [`Manifest`]: where the map lies and where its data came from |
//! | `ground.png` | The ground's height above sea level, in decimetres, as 16-bit grey |
//! | `surface.png` | The height of whatever stands on the ground (trees, buildings) above it, in decimetres, as 16-bit grey |
//! | `cover.png` | What covers the ground, one [`Cover`] code per cell, as 8-bit grey |
//! | `features.json` | Buildings, roads, water, crossings, barriers and places: see [`Features`] |
//! | `sites.toml` | Objectives and protected sites, each at a grid reference: see [`Site`] |
//!
//! The map is a square on the UTM grid, so every position has a real MGRS
//! reference. Positions are whole decimetres east and north of the map's
//! south-west corner ([`Point`]). The three rasters share one grid of
//! square cells: row 0 is the north edge, column 0 the west edge, and
//! each cell's value is the average over the cell.
//!
//! [`query`] answers questions about the ground: what is at a point, what
//! lies between two points, and whether one can see the other.

pub mod cover;
pub mod features;
pub mod geo;
pub mod query;
pub mod raster;
pub mod sites;

use std::path::Path;

use serde::{Deserialize, Serialize};

pub use crate::cover::{Cover, WET, WET_TINT, colour_of};
pub use crate::features::*;
pub use crate::geo::GridSquare;
use crate::geo::Utm;
pub use crate::raster::Grid;
pub use crate::sites::{Site, Tier};

/// The format version this crate reads and writes.
pub const FORMAT: u32 = 1;

/// Decimetres in a metre: the unit of every [`Point`].
pub const DM_PER_M: i32 = 10;

/// An error, in words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error(pub String);

impl Error {
    pub fn new(message: impl Into<String>) -> Error {
        Error(message.into())
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

pub type Result<T> = std::result::Result<T, Error>;

/// `terrain.toml`: where the map lies and where its data came from.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    /// The format version, [`FORMAT`].
    pub format: u32,
    /// The map's name, such as the town's.
    pub name: String,
    /// The program and version that built it.
    pub built_by: String,
    pub frame: Frame,
    /// The data the map was built from.
    pub sources: Vec<Source>,
}

/// The map's square on the UTM grid.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Frame {
    /// The UTM zone, north of the equator.
    pub utm_zone: u8,
    /// UTM easting of the west edge, in metres.
    pub west_m: i32,
    /// UTM northing of the south edge, in metres.
    pub south_m: i32,
    /// Width and height, in metres.
    pub width_m: u32,
    pub height_m: u32,
    /// The side of one raster cell, in metres.
    pub cell_m: u32,
}

impl Frame {
    pub fn columns(&self) -> usize {
        (self.width_m / self.cell_m) as usize
    }

    pub fn rows(&self) -> usize {
        (self.height_m / self.cell_m) as usize
    }

    pub fn utm(&self) -> Utm {
        Utm {
            zone: self.utm_zone,
        }
    }

    /// A point's UTM easting and northing, in metres.
    pub fn to_utm(&self, p: Point) -> (f64, f64) {
        (
            f64::from(self.west_m) + f64::from(p[0]) / f64::from(DM_PER_M),
            f64::from(self.south_m) + f64::from(p[1]) / f64::from(DM_PER_M),
        )
    }

    /// The point nearest a UTM easting and northing.
    pub fn from_utm(&self, easting: f64, northing: f64) -> Point {
        [
            ((easting - f64::from(self.west_m)) * f64::from(DM_PER_M)).round() as i32,
            ((northing - f64::from(self.south_m)) * f64::from(DM_PER_M)).round() as i32,
        ]
    }

    /// A point's MGRS reference, to `digits` digits per axis: 5 gives the
    /// 1 m square the point lies in, 4 the 10 m square, 3 the 100 m one.
    pub fn grid_ref(&self, p: Point, digits: u32) -> String {
        let (e, n) = self.to_utm(p);
        self.utm().mgrs(e, n, digits)
    }

    /// The letter of the latitude band the map's middle lies in.
    pub fn band(&self) -> char {
        let (w, h) = self.size_dm();
        let (e, n) = self.to_utm([w / 2, h / 2]);
        self.utm().band(e, n)
    }

    /// Reads a grid reference on this map's grid, such as
    /// `34U FE 5361 9783` or `34UFE53619783`, or, leaving out the zone and
    /// band as people do inside one map, `FE 5361 9783`. It may have 0 to
    /// 5 digits each way, and gives the square it names.
    pub fn grid_square(&self, reference: &str) -> Result<GridSquare> {
        self.utm().parse_mgrs_in_band(reference, self.band())
    }

    /// True when the point lies on the map.
    pub fn contains(&self, p: Point) -> bool {
        let (w, h) = self.size_dm();
        (0..w).contains(&p[0]) && (0..h).contains(&p[1])
    }

    /// Width and height in decimetres.
    pub fn size_dm(&self) -> (i32, i32) {
        (
            self.width_m as i32 * DM_PER_M,
            self.height_m as i32 * DM_PER_M,
        )
    }

    /// The raster cell a point lies in, as (column, row).
    pub fn cell(&self, p: Point) -> Option<(usize, usize)> {
        if !self.contains(p) {
            return None;
        }
        let side = self.cell_m as i32 * DM_PER_M;
        let column = (p[0] / side) as usize;
        let row = self.rows() - 1 - (p[1] / side) as usize;
        Some((column, row))
    }

    /// The raster cells a straight line passes through, in order, as
    /// (column, row) with the fractions of the way along the line where it
    /// enters and leaves each. A line that runs exactly through a corner
    /// passes from one cell to the diagonal one.
    pub fn cells_along(&self, a: Point, b: Point) -> Vec<(usize, usize, f64, f64)> {
        let side = self.cell_m as i32 * DM_PER_M;
        let (columns, rows) = (self.columns() as i32, self.rows() as i32);
        let cell_of = |p: Point| (p[0].div_euclid(side), p[1].div_euclid(side));
        let (mut cx, mut cy) = cell_of(a);
        let end = cell_of(b);
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let (sx, sy) = (dx.signum(), dy.signum());
        // How far along the line it meets the cell's next edge across one
        // axis, worked out afresh from whole decimetres each time, so that a
        // line through a corner meets both edges at exactly the same place.
        let next_edge = |cell: i32, step: i32, from: i32, delta: i32| {
            if step == 0 {
                f64::INFINITY
            } else {
                let edge = if step > 0 {
                    (cell + 1) * side
                } else {
                    cell * side
                };
                f64::from(edge - from) / f64::from(delta)
            }
        };
        let mut out = Vec::new();
        let mut enter = 0.0;
        for _ in 0..(columns + rows) * 2 + 4 {
            let tx = next_edge(cx, sx, a[0], dx);
            let ty = next_edge(cy, sy, a[1], dy);
            let done = (cx, cy) == end || tx.min(ty) >= 1.0;
            let leave = if done { 1.0 } else { tx.min(ty) };
            if leave - enter > 1e-9 && (0..columns).contains(&cx) && (0..rows).contains(&cy) {
                out.push((cx as usize, (rows - 1 - cy) as usize, enter, leave));
            }
            if done {
                break;
            }
            if tx <= ty {
                cx += sx;
            }
            if ty <= tx {
                cy += sy;
            }
            enter = leave;
        }
        out
    }

    /// The centre of a raster cell.
    pub fn cell_center(&self, column: usize, row: usize) -> Point {
        let side = self.cell_m as i32 * DM_PER_M;
        [
            column as i32 * side + side / 2,
            (self.rows() - 1 - row) as i32 * side + side / 2,
        ]
    }
}

/// One of the data sets a map was built from.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Source {
    /// A short name, such as `OpenStreetMap`.
    pub name: String,
    /// What the map takes from it.
    pub used_for: String,
    /// The date of the data.
    pub date: String,
    /// Where it can be downloaded.
    pub url: String,
    /// Its terms of use, and the credit it asks for.
    pub licence: String,
}

/// A whole terrain package.
#[derive(Clone, Debug, PartialEq)]
pub struct Terrain {
    pub manifest: Manifest,
    /// The ground's height above sea level, in decimetres.
    pub ground: Grid<u16>,
    /// The height of trees, buildings and anything else on the ground,
    /// above the ground, in decimetres.
    pub surface: Grid<u16>,
    /// [`Cover`] codes, with [`WET`] set on wet ground.
    pub cover: Grid<u8>,
    pub features: Features,
    /// Objectives and protected sites.
    pub sites: Vec<Site>,
}

const MANIFEST: &str = "terrain.toml";
const GROUND: &str = "ground.png";
const SURFACE: &str = "surface.png";
const COVER: &str = "cover.png";
const FEATURES: &str = "features.json";
/// The file name of the list of objectives and protected sites.
pub const SITES: &str = "sites.toml";

/// How far outside the frame a feature's points may lie, in decimetres.
/// Lines are cut at the frame's edge, but a building on the edge keeps
/// its whole outline.
pub const EDGE_SLACK_DM: i32 = 1_000;

impl Terrain {
    /// Reads a terrain package from its folder and checks it.
    pub fn load(dir: &Path) -> Result<Terrain> {
        let read = |name: &str| {
            std::fs::read_to_string(dir.join(name)).map_err(|e| {
                Error::new(format!("could not read {}: {e}", dir.join(name).display()))
            })
        };
        let manifest: Manifest = toml::from_str(&read(MANIFEST)?)
            .map_err(|e| Error::new(format!("{}: {e}", dir.join(MANIFEST).display())))?;
        let features: Features = serde_json::from_str(&read(FEATURES)?)
            .map_err(|e| Error::new(format!("{}: {e}", dir.join(FEATURES).display())))?;
        let sites = sites::parse(&read(SITES)?)
            .map_err(|e| Error::new(format!("{}: {e}", dir.join(SITES).display())))?;
        let terrain = Terrain {
            manifest,
            ground: Grid::read_png(&dir.join(GROUND))?,
            surface: Grid::read_png(&dir.join(SURFACE))?,
            cover: Grid::read_png(&dir.join(COVER))?,
            features,
            sites,
        };
        terrain.check()?;
        Ok(terrain)
    }

    /// Checks the package and writes the five files the map builder makes
    /// into a folder. It leaves `sites.toml` alone: write that with
    /// [`sites::to_toml`], and only when there is none yet.
    pub fn write(&self, dir: &Path, manifest_header: &str) -> Result<()> {
        self.check()?;
        std::fs::create_dir_all(dir)
            .map_err(|e| Error::new(format!("could not make {}: {e}", dir.display())))?;
        let write = |name: &str, text: &str| {
            std::fs::write(dir.join(name), text).map_err(|e| {
                Error::new(format!("could not write {}: {e}", dir.join(name).display()))
            })
        };
        let toml = toml::to_string(&self.manifest)
            .map_err(|e| Error::new(format!("could not write the manifest: {e}")))?;
        write(MANIFEST, &format!("{manifest_header}{toml}"))?;
        write(FEATURES, &self.features.to_json())?;
        self.ground.write_png(&dir.join(GROUND))?;
        self.surface.write_png(&dir.join(SURFACE))?;
        self.cover.write_png(&dir.join(COVER))
    }

    /// Checks that the parts fit together: the format, the rasters' sizes,
    /// the cover codes, and that every feature and site lies on the map.
    pub fn check(&self) -> Result<()> {
        let m = &self.manifest;
        if m.format != FORMAT {
            return Err(Error::new(format!(
                "terrain format {} is not the {FORMAT} this program reads",
                m.format
            )));
        }
        let f = &m.frame;
        if f.cell_m == 0
            || !f.width_m.is_multiple_of(f.cell_m)
            || !f.height_m.is_multiple_of(f.cell_m)
        {
            return Err(Error::new(format!(
                "the frame, {} by {} m, is not a whole number of {} m cells",
                f.width_m, f.height_m, f.cell_m
            )));
        }
        let (columns, rows) = (f.columns(), f.rows());
        for (name, c, r) in [
            (GROUND, self.ground.columns, self.ground.rows),
            (SURFACE, self.surface.columns, self.surface.rows),
            (COVER, self.cover.columns, self.cover.rows),
        ] {
            if (c, r) != (columns, rows) {
                return Err(Error::new(format!(
                    "{name} is {c} by {r} cells; the frame needs {columns} by {rows}"
                )));
            }
        }
        if let Some(code) = self
            .cover
            .cells
            .iter()
            .find(|c| Cover::from_code(**c).is_none())
        {
            return Err(Error::new(format!(
                "{COVER} holds {code}, which is no cover"
            )));
        }
        let (w, h) = f.size_dm();
        let s = EDGE_SLACK_DM;
        if let Some(p) = self
            .features
            .all_points()
            .find(|p| p[0] < -s || p[1] < -s || p[0] > w + s || p[1] > h + s)
        {
            return Err(Error::new(format!(
                "a feature has a point at {p:?} dm, off the map"
            )));
        }
        for site in &self.sites {
            let p = f
                .point_of(&site.grid_ref)
                .map_err(|e| Error::new(format!("{SITES}: site \"{}\": {e}", site.name)))?;
            if !f.contains(p) {
                return Err(Error::new(format!(
                    "{SITES}: site \"{}\" at {} is off the map",
                    site.name, site.grid_ref
                )));
            }
        }
        Ok(())
    }

    pub fn frame(&self) -> &Frame {
        &self.manifest.frame
    }

    /// What covers the ground at a point, and whether it is wet.
    pub fn cover_at(&self, p: Point) -> Option<(Cover, bool)> {
        let (c, r) = self.frame().cell(p)?;
        let code = self.cover.get(c, r);
        Cover::from_code(code).map(|cover| (cover, code & WET != 0))
    }

    /// The ground's height above sea level at a point, in metres: its
    /// cell's average.
    pub fn ground_m(&self, p: Point) -> Option<f64> {
        let (c, r) = self.frame().cell(p)?;
        Some(f64::from(self.ground.get(c, r)) / f64::from(DM_PER_M))
    }

    /// The ground's height above sea level at a point, in metres,
    /// interpolated between the middles of the four nearest cells, so that
    /// it changes smoothly across cell edges. A point on a cell's corner,
    /// such as the middle of a 10 m grid square, gets the four cells'
    /// average.
    pub fn interpolated_ground_m(&self, p: Point) -> Option<f64> {
        let f = self.frame();
        if !f.contains(p) {
            return None;
        }
        let side = f64::from(f.cell_m as i32 * DM_PER_M);
        let (columns, rows) = (f.columns(), f.rows());
        // Cells from the middle of the south-west cell, and the two cells
        // either side along one axis, with the weight of the second.
        let axis = |dm: i32, cells: usize| {
            let g = f64::from(dm) / side - 0.5;
            let low = g.floor().clamp(0.0, (cells - 1) as f64);
            let weight = (g - low).clamp(0.0, 1.0);
            let low = low as usize;
            (low, (low + 1).min(cells - 1), weight)
        };
        let (west, east, tx) = axis(p[0], columns);
        let (south, north, ty) = axis(p[1], rows);
        let h =
            |c: usize, s: usize| f64::from(self.ground.get(c, rows - 1 - s)) / f64::from(DM_PER_M);
        let low = h(west, south) * (1.0 - tx) + h(east, south) * tx;
        let high = h(west, north) * (1.0 - tx) + h(east, north) * tx;
        Some(low * (1.0 - ty) + high * ty)
    }

    /// The height of trees, buildings and the like above the ground at a
    /// point, in metres: its cell's average.
    pub fn surface_m(&self, p: Point) -> Option<f64> {
        let (c, r) = self.frame().cell(p)?;
        Some(f64::from(self.surface.get(c, r)) / f64::from(DM_PER_M))
    }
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

    fn frame() -> Frame {
        Frame {
            utm_zone: 34,
            west_m: 648_000,
            south_m: 5_993_000,
            width_m: 100,
            height_m: 50,
            cell_m: 5,
        }
    }

    fn terrain() -> Terrain {
        let f = frame();
        Terrain {
            manifest: Manifest {
                format: FORMAT,
                name: "Test".into(),
                built_by: "a test".into(),
                frame: f,
                sources: vec![],
            },
            ground: Grid::filled(f.columns(), f.rows(), 1_500),
            surface: Grid::filled(f.columns(), f.rows(), 0),
            cover: Grid::filled(f.columns(), f.rows(), Cover::Open.code()),
            features: Features::default(),
            sites: vec![Site {
                name: "Corner".into(),
                kind: "test".into(),
                tier: Tier::Tertiary,
                grid_ref: "34U FE 4800 9300".into(),
                sources: vec![],
            }],
        }
    }

    #[test]
    fn cells_count_rows_from_the_north() {
        let f = frame();
        assert_eq!((f.columns(), f.rows()), (20, 10));
        assert_eq!(f.cell([0, 0]), Some((0, 9)), "south-west corner");
        assert_eq!(f.cell([999, 499]), Some((19, 0)), "north-east corner");
        assert_eq!(f.cell([1_000, 0]), None);
        assert_eq!(f.cell_center(0, 9), [25, 25]);
        assert_eq!(f.cell(f.cell_center(7, 3)), Some((7, 3)));
    }

    #[test]
    fn points_have_grid_references() {
        let f = frame();
        assert_eq!(f.grid_ref([0, 0], 4), "34U FE 4800 9300");
        assert_eq!(f.to_utm([15, 25]), (648_001.5, 5_993_002.5));
        assert_eq!(f.from_utm(648_001.54, 5_993_002.46), [15, 25]);
    }

    #[test]
    fn short_references_read_in_the_map_zone_and_band() {
        let f = frame();
        assert_eq!(f.band(), 'U');
        let full = f.grid_square("34U FE 4800 9300").expect("reads");
        assert_eq!(f.grid_square("FE 4800 9300").expect("reads"), full);
        assert_eq!(f.grid_square(" fe48009300 ").expect("reads"), full);
        assert_eq!(full.digits(), 4);
        assert_eq!(f.point_of("FE 48000 93000").expect("reads"), [5, 5]);
        assert_eq!(f.grid_square("FE 48 93").expect("reads").side, 1_000.0);
        let e = f.grid_square("FE 480 9300").unwrap_err();
        assert!(
            e.0.starts_with("\"FE 480 9300\" is not a grid reference"),
            "{e}"
        );
        assert!(f.grid_square("35U FE 4800 9300").is_err(), "another zone");
    }

    #[test]
    fn ground_between_cells_changes_smoothly() {
        let mut t = terrain();
        // The south-west cell is 2 m higher than its neighbours.
        t.ground.set(0, 9, 1_520);
        assert_eq!(t.interpolated_ground_m([25, 25]), Some(152.0), "its middle");
        assert_eq!(
            t.interpolated_ground_m([10, 10]),
            Some(152.0),
            "its outer corner"
        );
        assert_eq!(
            t.interpolated_ground_m([50, 50]),
            Some(150.5),
            "four cells' corner"
        );
        assert_eq!(
            t.interpolated_ground_m([50, 25]),
            Some(151.0),
            "two cells' edge"
        );
        assert_eq!(t.interpolated_ground_m([75, 75]), Some(150.0));
        assert_eq!(t.interpolated_ground_m([1_000, 0]), None, "off the map");
    }

    #[test]
    fn queries_read_the_rasters() {
        let mut t = terrain();
        t.cover.set(0, 9, Cover::Woods.code() | WET);
        t.surface.set(0, 9, 184);
        assert_eq!(t.cover_at([10, 10]), Some((Cover::Woods, true)));
        assert_eq!(t.cover_at([60, 10]), Some((Cover::Open, false)));
        assert_eq!(t.ground_m([10, 10]), Some(150.0));
        assert_eq!(t.surface_m([10, 10]), Some(18.4));
        assert_eq!(t.cover_at([-1, 10]), None);
    }

    #[test]
    fn checks_catch_mismatches() {
        assert!(terrain().check().is_ok());
        let mut t = terrain();
        t.ground = Grid::filled(3, 3, 0);
        assert!(t.check().unwrap_err().0.contains("ground.png"));
        let mut t = terrain();
        t.cover.set(1, 1, 42);
        assert!(t.check().unwrap_err().0.contains("no cover"));
        let mut t = terrain();
        t.features.landmarks.push(Landmark {
            kind: LandmarkKind::Mast,
            height_dm: None,
            name: None,
            at: [5_000, 5_000],
        });
        assert!(t.check().unwrap_err().0.contains("off the map"));
        let mut t = terrain();
        t.sites[0].grid_ref = "34U FE 4999 9999".into();
        assert!(t.check().unwrap_err().0.contains("off the map"));
        t.sites[0].grid_ref = "34U FE 495".into();
        assert!(t.check().unwrap_err().0.contains("not a grid reference"));
    }

    #[test]
    fn packages_round_trip_through_files() {
        let dir = scratch_dir("terrain-package");
        let mut t = terrain();
        t.ground.set(3, 4, 1_623);
        t.features.places.push(Place {
            name: "Sejny".into(),
            kind: PlaceKind::Town,
            population: Some(5_000),
            at: [500, 250],
        });
        t.write(&dir, "# A test map.\n").expect("writes");
        assert!(
            Terrain::load(&dir).unwrap_err().0.contains(SITES),
            "no sites yet"
        );
        std::fs::write(dir.join(SITES), sites::to_toml("", &t.sites)).expect("writes");
        let back = Terrain::load(&dir).expect("loads");
        assert_eq!(back, t);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
