// SPDX-License-Identifier: AGPL-3.0-or-later
//! `client-map`: a terrain map as the desktop client draws it.
//!
//! The Godot client in `client/` draws the map from three files this
//! writes, and needs no game logic of its own to do it: every place in
//! them is already in metres east and north of the map's south-west
//! corner, every grid line and label is worked out, and every building is
//! already cut into triangles.
//!
//! | File | Holds |
//! |---|---|
//! | `cover.png` | What covers the ground, one pixel to each cell, in the colours of [`olive_drab_terrain::Cover::colour`], wet ground tinted |
//! | `relief.png` | The ground's shading, lit from the north-west, as 8-bit grey: [`RELIEF_FLAT`] on flat ground, darker on slopes facing away from the light and lighter on slopes facing it |
//! | `map.json` | The map's name, its frame on the grid, the 1 km grid, and every feature the client draws: [`MapFile`] |
//!
//! The client finds a map by the `name` in `map.json`, which is the name
//! a world's snapshot gives its map, and checks that the two frames
//! agree.

use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};

use olive_drab_server::protocol::Frame;
use olive_drab_sim::field::scenario::short_ref;
use olive_drab_terrain::{DM_PER_M, Grid, Point, Terrain, Tier, colour_of};
use serde::Serialize;

use crate::Failure;

/// The format of the files this writes. The client refuses a map in a
/// format it does not know, so a change it would misread comes with a
/// new number.
pub const FORMAT: u32 = 1;

/// `relief.png`'s value on flat ground: the light comes from 45° above
/// the horizon, so flat ground gets sin 45° of the full 255.
pub const RELIEF_FLAT: u8 = 180;

/// How much steeper than they are the relief draws slopes, so that low
/// hills show: as the map builder's preview does.
const RELIEF_EXAGGERATION: f32 = 2.0;

/// What `client-map` was asked to do.
#[derive(Debug, PartialEq)]
pub struct ClientMapArgs {
    /// The terrain package to read.
    pub map: PathBuf,
    /// Where to write the files; the default is `client/map/` and the
    /// map's folder name.
    pub out: Option<PathBuf>,
}

/// `map.json`.
#[derive(Debug, Serialize)]
pub struct MapFile {
    pub format: u32,
    /// The map's name, as a world's snapshot gives it: `Sejny`.
    pub name: String,
    /// Credit for the data the map was built from, to show with it.
    pub credit: String,
    /// Where the map lies on the grid, as a seat is told it.
    pub frame: Frame,
    /// The side of one cell of `cover.png` and `relief.png`, in metres.
    pub cell_m: u32,
    pub cover: String,
    pub relief: Relief,
    pub grid: GridLines,
    pub buildings: Buildings,
    pub roads: Vec<Road>,
    pub watercourses: Vec<Watercourse>,
    pub barriers: Vec<Line>,
    pub crossings: Vec<Line>,
    /// Lakes and rivers, by name: where to write each name. Their shape
    /// is in `cover.png`.
    pub waters: Vec<Named>,
    /// Towns and villages, and parts of them.
    pub places: Vec<Named>,
    /// Masts, chimneys, shrines and the like.
    pub landmarks: Vec<Landmark>,
    /// Objectives and protected sites, as `sites.toml` lists them.
    pub sites: Vec<Site>,
}

/// `relief.png`, and its value on flat ground.
#[derive(Debug, Serialize)]
pub struct Relief {
    pub file: String,
    pub flat: u8,
}

/// The 1 km grid: each line, with its kilometre as maps label it.
#[derive(Debug, Serialize)]
pub struct GridLines {
    /// The lines that run north and south, by their place east of the
    /// map's west edge.
    pub eastings: Vec<GridLine>,
    /// The lines that run east and west, by their place north of the
    /// map's south edge.
    pub northings: Vec<GridLine>,
}

#[derive(Debug, Serialize)]
pub struct GridLine {
    /// Metres from the map's west edge, for an easting, or its south
    /// edge, for a northing.
    pub at: f64,
    /// The line's kilometre in two digits, such as `53`.
    pub label: String,
    /// True for a line where one 100 km square meets another, so that the
    /// letters of a grid reference change across it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub square_edge: bool,
}

/// Every building, as one set of triangles to fill and the outlines to
/// draw round them.
#[derive(Debug, Default, Serialize)]
pub struct Buildings {
    /// Each corner, as `x, y` one after the other.
    pub vertices: Vec<f64>,
    /// Each triangle, as three indices into the corners.
    pub triangles: Vec<u32>,
    /// Each outline, outer and inner: its first corner and how many
    /// corners it has. An outline closes back on its first corner.
    pub rings: Vec<[u32; 2]>,
    /// How many buildings there are: fewer than the outlines, since a
    /// building with a courtyard has an inner one.
    #[serde(skip)]
    pub count: usize,
}

/// A road, track or path.
#[derive(Debug, Serialize)]
pub struct Road {
    /// Such as `trunk`, `local` or `path`: see the terrain format.
    pub kind: String,
    /// The carriageway's width, where the map gives it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width_m: Option<f64>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub bridge: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The road's numbers, such as `16;653`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub number: Option<String>,
    /// Its line, as `x, y` one after the other.
    pub points: Vec<f64>,
}

/// A river, stream or ditch above the ground.
#[derive(Debug, Serialize)]
pub struct Watercourse {
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width_m: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub points: Vec<f64>,
}

/// A barrier, or a crossing over water.
#[derive(Debug, Serialize)]
pub struct Line {
    /// Such as `hedge`, or `bridge` for a crossing.
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Its line, as `x, y` one after the other: one point for a ford
    /// the map gives as a point.
    pub points: Vec<f64>,
}

/// A name to write on the map, at a place.
#[derive(Debug, Serialize)]
pub struct Named {
    pub name: String,
    /// Such as `lake`, `town` or `village`.
    pub kind: String,
    pub at: [f64; 2],
    /// A lake's or river's area on the map, in square metres, so that the
    /// client can leave out the names of small ones.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub area_m2: Option<u32>,
}

#[derive(Debug, Serialize)]
pub struct Landmark {
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub at: [f64; 2],
}

/// An objective or a protected site.
#[derive(Debug, Serialize)]
pub struct Site {
    pub name: String,
    pub kind: String,
    pub tier: Tier,
    /// Its grid reference to 10 m, such as `FE 5374 9773`.
    pub grid: String,
    pub at: [f64; 2],
}

/// Writes the client's files for a terrain map, and says what it wrote.
pub fn client_map(args: &ClientMapArgs, out: &mut impl Write) -> Result<(), Failure> {
    let terrain = Terrain::load(&args.map).map_err(|e| Failure::Other(e.to_string()))?;
    let folder = match &args.out {
        Some(folder) => folder.clone(),
        None => default_folder(&args.map),
    };
    let map = write(&terrain, &folder)?;
    writeln!(
        out,
        "Wrote the {} map for the desktop client to {}:",
        map.name,
        folder.display()
    )?;
    writeln!(
        out,
        "  cover.png and relief.png, {} by {} cells of {} m",
        terrain.cover.columns, terrain.cover.rows, map.cell_m
    )?;
    writeln!(
        out,
        "  map.json, with {} buildings, {} roads and paths, {} watercourses, {} barriers, {} crossings, {} places and {} sites",
        map.buildings.count,
        map.roads.len(),
        map.watercourses.len(),
        map.barriers.len(),
        map.crossings.len(),
        map.places.len(),
        map.sites.len()
    )?;
    Ok(())
}

/// Where the files go unless the command names a folder: `client/map/`
/// and the terrain package's own folder name, so the Sejny map's go to
/// `client/map/sejny`.
fn default_folder(map: &Path) -> PathBuf {
    let name = map
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "map".to_string());
    Path::new("client").join("map").join(name)
}

/// Writes the three files into `folder`, and gives back `map.json`'s
/// contents.
pub fn write(terrain: &Terrain, folder: &Path) -> Result<MapFile, Failure> {
    std::fs::create_dir_all(folder)
        .map_err(|e| Failure::Other(format!("could not make {}: {e}", folder.display())))?;
    let map = map_file(terrain)?;
    write_rgb(&folder.join(&map.cover), &cover_image(&terrain.cover))?;
    write_grey(&folder.join(&map.relief.file), &relief(terrain))?;
    let json = serde_json::to_string(&map).map_err(|e| Failure::Other(e.to_string()))?;
    let path = folder.join("map.json");
    std::fs::write(&path, json)
        .map_err(|e| Failure::Other(format!("could not write {}: {e}", path.display())))?;
    Ok(map)
}

/// A number to the decimetre.
fn tenths(x: f64) -> f64 {
    (x * 10.0).round() / 10.0
}

/// A point, in metres east and north of the map's south-west corner.
fn metres(p: Point) -> [f64; 2] {
    let d = f64::from(DM_PER_M);
    [f64::from(p[0]) / d, f64::from(p[1]) / d]
}

/// A line's points, as `x, y` one after the other.
fn flat(points: &[Point]) -> Vec<f64> {
    points.iter().flat_map(|p| metres(*p)).collect()
}

/// A width in decimetres, in metres.
fn width(dm: Option<u16>) -> Option<f64> {
    dm.map(|w| f64::from(w) / f64::from(DM_PER_M))
}

/// A kind's name, as the terrain format writes it, such as `tree_row`.
fn kind_name<T: Serialize>(kind: &T) -> String {
    match serde_json::to_value(kind) {
        Ok(serde_json::Value::String(name)) => name,
        _ => String::new(),
    }
}

/// `map.json`'s contents.
fn map_file(terrain: &Terrain) -> Result<MapFile, Failure> {
    let frame = *terrain.frame();
    let x = &terrain.features;
    let sites = terrain
        .sites
        .iter()
        .map(|s| {
            let p = frame
                .point_of(&s.grid_ref)
                .map_err(|e| Failure::Other(format!("site \"{}\": {e}", s.name)))?;
            Ok(Site {
                name: s.name.clone(),
                kind: s.kind.clone(),
                tier: s.tier,
                grid: short_ref(terrain, p),
                at: metres(p),
            })
        })
        .collect::<Result<Vec<_>, Failure>>()?;
    Ok(MapFile {
        format: FORMAT,
        name: terrain.manifest.name.clone(),
        credit: credit(terrain),
        frame: Frame::of(&frame),
        cell_m: frame.cell_m,
        cover: "cover.png".into(),
        relief: Relief {
            file: "relief.png".into(),
            flat: RELIEF_FLAT,
        },
        grid: grid_lines(&frame),
        buildings: buildings(terrain)?,
        roads: x
            .roads
            .iter()
            .map(|r| Road {
                kind: kind_name(&r.kind),
                width_m: width(r.width_dm),
                bridge: r.bridge,
                name: r.name.clone(),
                number: r.number.clone(),
                points: flat(&r.points),
            })
            .collect(),
        watercourses: x
            .watercourses
            .iter()
            .filter(|w| !w.underground)
            .map(|w| Watercourse {
                kind: kind_name(&w.kind),
                width_m: width(w.width_dm),
                name: w.name.clone(),
                points: flat(&w.points),
            })
            .collect(),
        barriers: x
            .barriers
            .iter()
            .map(|b| Line {
                kind: kind_name(&b.kind),
                name: None,
                points: flat(&b.points),
            })
            .collect(),
        crossings: x
            .crossings
            .iter()
            .map(|c| Line {
                kind: kind_name(&c.kind),
                name: c.name.clone(),
                points: flat(&c.points),
            })
            .collect(),
        waters: x
            .waters
            .iter()
            .map(|w| Named {
                name: w.name.clone(),
                kind: kind_name(&w.kind),
                at: metres(w.at),
                area_m2: Some(w.area_m2),
            })
            .collect(),
        places: x
            .places
            .iter()
            .map(|p| Named {
                name: p.name.clone(),
                kind: kind_name(&p.kind),
                at: metres(p.at),
                area_m2: None,
            })
            .collect(),
        landmarks: x
            .landmarks
            .iter()
            .map(|l| Landmark {
                kind: kind_name(&l.kind),
                name: l.name.clone(),
                at: metres(l.at),
            })
            .collect(),
        sites,
    })
}

/// The map's credit line: each source's licence, once.
fn credit(terrain: &Terrain) -> String {
    let mut credits: Vec<&str> = Vec::new();
    for source in &terrain.manifest.sources {
        if !credits.contains(&source.licence.as_str()) {
            credits.push(&source.licence);
        }
    }
    credits.join("; ")
}

/// The 1 km grid lines that cross the map.
fn grid_lines(frame: &olive_drab_terrain::Frame) -> GridLines {
    let lines = |first: i32, length: u32| {
        let mut out = Vec::new();
        let mut km = first.div_euclid(1_000) * 1_000;
        if km < first {
            km += 1_000;
        }
        while km <= first + length as i32 {
            out.push(GridLine {
                at: f64::from(km - first),
                label: format!("{:02}", km.div_euclid(1_000).rem_euclid(100)),
                square_edge: km.rem_euclid(100_000) == 0
                    && km != first
                    && km != first + length as i32,
            });
            km += 1_000;
        }
        out
    };
    GridLines {
        eastings: lines(frame.west_m, frame.width_m),
        northings: lines(frame.south_m, frame.height_m),
    }
}

/// Every building cut into triangles, with its outlines. The terrain
/// format fills a building's rings by the even-odd rule; the largest is
/// taken as the outer one, the rest as its holes.
fn buildings(terrain: &Terrain) -> Result<Buildings, Failure> {
    let mut out = Buildings::default();
    let mut earcut = earcut::Earcut::<f64>::new();
    let mut triangles: Vec<u32> = Vec::new();
    for (number, building) in terrain.features.buildings.iter().enumerate() {
        let mut rings: Vec<Vec<[f64; 2]>> = building
            .rings
            .iter()
            .map(|ring| open_ring(ring))
            .filter(|ring| ring.len() >= 3)
            .collect();
        if rings.is_empty() {
            continue;
        }
        rings.sort_by(|a, b| area(b).abs().total_cmp(&area(a).abs()));
        let first = (out.vertices.len() / 2) as u32;
        let mut holes = Vec::new();
        let mut corners: Vec<[f64; 2]> = Vec::new();
        for (i, ring) in rings.iter().enumerate() {
            if i > 0 {
                holes.push(corners.len() as u32);
            }
            out.rings
                .push([first + corners.len() as u32, ring.len() as u32]);
            corners.extend(ring.iter().copied());
        }
        earcut.earcut(corners.iter().copied(), &holes, &mut triangles);
        if triangles.is_empty() {
            return Err(Failure::Other(format!(
                "building {number} at {} could not be cut into triangles",
                short_ref(terrain, building.rings[0][0])
            )));
        }
        out.triangles.extend(triangles.iter().map(|t| first + t));
        out.vertices
            .extend(corners.iter().flat_map(|c| [tenths(c[0]), tenths(c[1])]));
        out.count += 1;
    }
    Ok(out)
}

/// A ring's corners in metres, without the closing corner that repeats
/// the first, and without a corner that repeats the one before it.
fn open_ring(ring: &[Point]) -> Vec<[f64; 2]> {
    let mut corners: Vec<Point> = Vec::with_capacity(ring.len());
    for p in ring {
        if corners.last() != Some(p) {
            corners.push(*p);
        }
    }
    while corners.len() > 1 && corners.first() == corners.last() {
        corners.pop();
    }
    corners.into_iter().map(metres).collect()
}

/// A ring's area by the shoelace formula: positive when its corners run
/// anticlockwise.
fn area(ring: &[[f64; 2]]) -> f64 {
    let n = ring.len();
    (0..n)
        .map(|i| {
            let (a, b) = (ring[i], ring[(i + 1) % n]);
            a[0] * b[1] - b[0] * a[1]
        })
        .sum::<f64>()
        / 2.0
}

/// `cover.png`'s pixels: each cell's colour, row by row from the north.
fn cover_image(cover: &Grid<u8>) -> Grid<[u8; 3]> {
    Grid {
        columns: cover.columns,
        rows: cover.rows,
        cells: cover.cells.iter().map(|code| colour_of(*code)).collect(),
    }
}

/// The ground lit from the north-west, 45° above the horizon, by Horn's
/// method: 255 on a slope facing the light, [`RELIEF_FLAT`] on flat
/// ground, 0 on one facing away from it. The edge cells, which lack
/// neighbours on one side, count as flat.
pub fn relief(terrain: &Terrain) -> Grid<u8> {
    let ground = &terrain.ground;
    let (columns, rows) = (ground.columns, ground.rows);
    let cell_m = terrain.frame().cell_m as f32;
    let at = |c: usize, r: usize| f32::from(ground.get(c, r)) / DM_PER_M as f32;
    let light = [-0.5f32, 0.5, std::f32::consts::FRAC_1_SQRT_2];
    let mut out = Grid::filled(columns, rows, RELIEF_FLAT);
    for r in 1..rows.saturating_sub(1) {
        for c in 1..columns.saturating_sub(1) {
            let east = at(c + 1, r - 1) + 2.0 * at(c + 1, r) + at(c + 1, r + 1);
            let west = at(c - 1, r - 1) + 2.0 * at(c - 1, r) + at(c - 1, r + 1);
            let north = at(c - 1, r - 1) + 2.0 * at(c, r - 1) + at(c + 1, r - 1);
            let south = at(c - 1, r + 1) + 2.0 * at(c, r + 1) + at(c + 1, r + 1);
            let dx = RELIEF_EXAGGERATION * (east - west) / (8.0 * cell_m);
            let dy = RELIEF_EXAGGERATION * (north - south) / (8.0 * cell_m);
            let lit =
                (-dx * light[0] - dy * light[1] + light[2]) / (dx * dx + dy * dy + 1.0).sqrt();
            out.set(c, r, (lit.max(0.0) * 255.0).round().min(255.0) as u8);
        }
    }
    out
}

fn png_error(path: &Path) -> impl Fn(png::EncodingError) -> Failure + '_ {
    move |e| Failure::Other(format!("could not write {}: {e}", path.display()))
}

/// Writes an 8-bit RGB PNG.
fn write_rgb(path: &Path, image: &Grid<[u8; 3]>) -> Result<(), Failure> {
    let data: Vec<u8> = image.cells.iter().flatten().copied().collect();
    write_png(path, image.columns, image.rows, png::ColorType::Rgb, &data)
}

/// Writes an 8-bit grey PNG.
fn write_grey(path: &Path, image: &Grid<u8>) -> Result<(), Failure> {
    write_png(
        path,
        image.columns,
        image.rows,
        png::ColorType::Grayscale,
        &image.cells,
    )
}

fn write_png(
    path: &Path,
    columns: usize,
    rows: usize,
    colour: png::ColorType,
    data: &[u8],
) -> Result<(), Failure> {
    let file = std::fs::File::create(path)
        .map_err(|e| Failure::Other(format!("could not create {}: {e}", path.display())))?;
    let mut encoder = png::Encoder::new(BufWriter::new(file), columns as u32, rows as u32);
    encoder.set_color(colour);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::High);
    let mut writer = encoder.write_header().map_err(png_error(path))?;
    writer.write_image_data(data).map_err(png_error(path))?;
    writer.finish().map_err(png_error(path))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sejny() -> Terrain {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/map/sejny");
        Terrain::load(&dir).expect("the Sejny map loads")
    }

    /// A fresh, empty folder for a test's files, in the workspace's
    /// `target` folder: not the system's temporary folder, whose place
    /// comes from the environment.
    fn scratch_dir(name: &str) -> PathBuf {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test-scratch")
            .join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("makes the test's folder");
        dir
    }

    fn png_size(path: &Path) -> (u32, u32, png::ColorType) {
        let file = std::fs::File::open(path).expect("the image is there");
        let decoder = png::Decoder::new(std::io::BufReader::new(file));
        let reader = decoder.read_info().expect("the image reads");
        let info = reader.info();
        (info.width, info.height, info.color_type)
    }

    #[test]
    fn the_sejny_map_exports_for_the_client() {
        let terrain = sejny();
        let dir = scratch_dir("client-map");
        let map = write(&terrain, &dir).expect("the map exports");

        assert_eq!(
            png_size(&dir.join("cover.png")),
            (2_000, 2_000, png::ColorType::Rgb)
        );
        assert_eq!(
            png_size(&dir.join("relief.png")),
            (2_000, 2_000, png::ColorType::Grayscale)
        );

        // map.json holds the map file, with the map's name and frame.
        let text = std::fs::read_to_string(dir.join("map.json")).expect("map.json is there");
        assert_eq!(
            text,
            serde_json::to_string(&map).expect("the map file is JSON")
        );
        let json = serde_json::to_value(&map).expect("the map file is JSON");
        assert_eq!(json["format"], FORMAT);
        assert_eq!(json["name"], "Sejny");
        assert_eq!(json["frame"]["width_m"], 10_000);
        assert_eq!(json["frame"]["zone_band"], "34U");
        assert_eq!(json["cell_m"], 5);

        // A site's place is the terrain crate's own answer for its grid
        // reference: the county office at 34U FE 5374 9773.
        let site = map
            .sites
            .iter()
            .find(|s| s.name == "Starostwo Powiatowe w Sejnach")
            .expect("the county office is a site");
        let p = terrain.frame().point_of("34U FE 5374 9773").expect("reads");
        assert_eq!(site.at, metres(p));
        assert_eq!(site.grid, "FE 5374 9773");
        assert_eq!(site.tier, Tier::Primary);
        assert_eq!(map.sites.len(), terrain.sites.len());

        // The grid runs from easting 48 to 58 and northing 93 to 03, with
        // the edge between squares FE and FF at northing 00.
        let labels =
            |lines: &[GridLine]| -> Vec<String> { lines.iter().map(|l| l.label.clone()).collect() };
        assert_eq!(
            labels(&map.grid.eastings),
            [
                "48", "49", "50", "51", "52", "53", "54", "55", "56", "57", "58"
            ]
        );
        assert_eq!(
            labels(&map.grid.northings),
            [
                "93", "94", "95", "96", "97", "98", "99", "00", "01", "02", "03"
            ]
        );
        let edges: Vec<f64> = map
            .grid
            .northings
            .iter()
            .filter(|l| l.square_edge)
            .map(|l| l.at)
            .collect();
        assert_eq!(edges, [7_000.0]);
        assert!(map.grid.eastings.iter().all(|l| !l.square_edge));
        let letters: Vec<&str> = map
            .frame
            .squares
            .iter()
            .map(|s| s.letters.as_str())
            .collect();
        assert_eq!(letters, ["FE", "FF"]);

        // Every feature the client draws is there.
        let x = &terrain.features;
        assert_eq!(
            map.buildings.rings.len(),
            4_456,
            "every ring of every building"
        );
        assert_eq!(map.buildings.count, x.buildings.len(), "every building");
        assert_eq!(map.roads.len(), x.roads.len());
        assert_eq!(map.crossings.len(), x.crossings.len());
        assert_eq!(map.places.len(), x.places.len());
        assert!(
            map.watercourses
                .iter()
                .any(|w| w.name.as_deref() == Some("Marycha"))
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn buildings_are_cut_into_triangles_that_fill_them() {
        let terrain = sejny();
        let b = buildings(&terrain).expect("every building triangulates");
        let corner = |i: u32| {
            let i = i as usize * 2;
            [b.vertices[i], b.vertices[i + 1]]
        };
        let (triangles, rest) = b.triangles.as_chunks::<3>();
        assert!(rest.is_empty(), "three corners to each triangle");
        let filled: f64 = triangles
            .iter()
            .map(|&[p, q, r]| area(&[corner(p), corner(q), corner(r)]).abs())
            .sum();
        // The outer rings' area less the holes', building by building.
        let mut outlined = 0.0;
        for building in &terrain.features.buildings {
            let mut rings: Vec<f64> = building
                .rings
                .iter()
                .map(|r| area(&open_ring(r)).abs())
                .collect();
            rings.sort_by(|a, b| b.total_cmp(a));
            outlined += rings[0] - rings[1..].iter().sum::<f64>();
        }
        assert!(
            (filled - outlined).abs() < outlined * 1e-6,
            "triangles fill {filled} m², outlines hold {outlined} m²"
        );
        assert!(
            b.triangles
                .iter()
                .all(|&i| (i as usize) < b.vertices.len() / 2)
        );
    }

    #[test]
    fn relief_is_flat_on_flat_ground_and_lit_from_the_north_west() {
        let mut terrain = sejny();
        let (columns, rows) = (terrain.ground.columns, terrain.ground.rows);
        // Flat ground everywhere: every cell gets the flat value.
        terrain.ground = Grid::filled(columns, rows, 1_300);
        assert!(relief(&terrain).cells.iter().all(|&v| v == RELIEF_FLAT));
        // Ground that rises to the south-east slopes down towards the
        // north-west, where the light comes from, so it is lighter.
        // Rows run from the north, columns from the west.
        for r in 0..rows {
            for c in 0..columns {
                terrain.ground.set(c, r, (1_300 + c + r) as u16);
            }
        }
        let lit = relief(&terrain);
        assert!(lit.get(100, 100) > RELIEF_FLAT, "faces the light");
        // Ground that rises to the north-west faces away from it.
        for r in 0..rows {
            for c in 0..columns {
                terrain.ground.set(c, r, (9_300 - c - r) as u16);
            }
        }
        let lit = relief(&terrain);
        assert!(lit.get(100, 100) < RELIEF_FLAT, "faces away from the light");
    }

    #[test]
    fn the_default_folder_is_the_maps_own_name_under_client_map() {
        assert_eq!(
            default_folder(Path::new("data/map/sejny")),
            Path::new("client/map/sejny")
        );
    }
}
