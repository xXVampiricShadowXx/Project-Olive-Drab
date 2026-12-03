// SPDX-License-Identifier: AGPL-3.0-or-later
//! Ground cover per sector, and formula M1: each sector's terrain.
//!
//! The grid is sampled at evenly spaced points (`sample_m` apart). Each
//! point takes the cover class of the areas it falls in. Where areas
//! overlap, the higher class wins, in this order: water, building,
//! built-up, woods, broken, open. So a building inside a residential area
//! counts as building, and a pond in a forest counts as water.
//!
//! **PLACEHOLDER formula M1.** A sector gets a terrain label for each
//! threshold its cover passes, then takes the most restrictive label, as
//! `docs/reference/prototype/map-and-terrain.md` says for a sector with
//! more than one: built, then woods, then broken, then road, then open.
//!
//! - built: built-up land covers at least `built_area` of the land, or
//!   buildings cover at least `building_cover` of it;
//! - woods: trees cover at least `woods` of the land;
//! - broken: trees and broken ground together cover at least `broken`;
//! - road: at least `road_m` metres of main road run through the sector;
//! - open: none of the above.
//!
//! Water is not a terrain in the rules, so shares of cover are shares of
//! the land. A sector at least `water_flag` under water is flagged for the
//! rule owner.

use olive_drab_sim::map::Terrain;

use crate::osm::{Extract, Pt, has_any};
use crate::settings::{CoverClasses, Settings, TerrainRule};

/// Cover classes, lowest first. A higher class wins where areas overlap.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Class {
    Open = 0,
    Broken = 1,
    Woods = 2,
    Built = 3,
    Building = 4,
    Water = 5,
}

const CLASSES: usize = 6;

impl Class {
    /// The highest class the tags put an area in, if any.
    pub fn of(tags: &crate::osm::Tags, classes: &CoverClasses) -> Option<Class> {
        [
            (Class::Water, &classes.water),
            (Class::Building, &classes.building),
            (Class::Built, &classes.built),
            (Class::Woods, &classes.woods),
            (Class::Broken, &classes.broken),
        ]
        .into_iter()
        .find(|(_, patterns)| has_any(tags, patterns))
        .map(|(class, _)| class)
    }
}

/// Sample points over the whole grid, each holding a class.
pub struct Raster {
    pub width: usize,
    pub height: usize,
    pub step: f64,
    cells: Vec<u8>,
}

impl Raster {
    pub fn new(width_m: f64, height_m: f64, step: f64) -> Raster {
        let (width, height) = (
            (width_m / step).round() as usize,
            (height_m / step).round() as usize,
        );
        Raster {
            width,
            height,
            step,
            cells: vec![Class::Open as u8; width * height],
        }
    }

    pub fn get(&self, col: usize, row: usize) -> u8 {
        self.cells[row * self.width + col]
    }

    /// Fills the rings by the even-odd rule. A sample point inside takes
    /// `class` unless it already holds a higher one.
    pub fn fill(&mut self, rings: &[Vec<Pt>], class: Class) {
        let edges: Vec<(Pt, Pt)> = rings
            .iter()
            .flat_map(|r| r.windows(2).map(|w| (w[0], w[1])))
            .collect();
        let Some((top, bottom)) = edges.iter().fold(None, |acc: Option<(f64, f64)>, (p, q)| {
            let (lo, hi) = (p.y.min(q.y), p.y.max(q.y));
            Some(acc.map_or((lo, hi), |(a, b)| (a.min(lo), b.max(hi))))
        }) else {
            return;
        };
        let s = self.step;
        let first = ((top / s - 0.5).ceil().max(0.0)) as usize;
        let last = ((bottom / s - 0.5).floor()).min(self.height as f64 - 1.0);
        if last < 0.0 {
            return;
        }
        let mut xs = Vec::new();
        for row in first..=last as usize {
            let y = (row as f64 + 0.5) * s;
            xs.clear();
            for (p, q) in &edges {
                if (p.y <= y) != (q.y <= y) {
                    xs.push(p.x + (y - p.y) * (q.x - p.x) / (q.y - p.y));
                }
            }
            xs.sort_by(f64::total_cmp);
            for [enter, leave] in xs.as_chunks::<2>().0 {
                // Sample columns whose centre lies in [enter, leave).
                let from = (enter / s - 0.5).ceil().max(0.0) as usize;
                let to = ((leave / s - 0.5).ceil()).clamp(0.0, self.width as f64) as usize;
                for col in from..to {
                    let cell = &mut self.cells[row * self.width + col];
                    *cell = (*cell).max(class as u8);
                }
            }
        }
    }
}

/// What covers one sector.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SectorCover {
    /// Share of the whole sector under water.
    pub water: f64,
    /// Shares of the sector's land.
    pub building: f64,
    /// Built-up land, buildings included.
    pub built: f64,
    pub woods: f64,
    pub broken: f64,
    pub open: f64,
    /// Metres of main road in the sector.
    pub road_m: f64,
}

/// The cover of every sector, row by row from the north-west.
pub fn measure(settings: &Settings, extract: &Extract) -> (Vec<SectorCover>, Raster) {
    let rule = &settings.terrain;
    let (w, h) = settings.size_m();
    let mut raster = Raster::new(w, h, rule.sample_m);
    let mut areas: Vec<(Class, &Vec<Vec<Pt>>)> = extract
        .areas
        .iter()
        .filter_map(|a| Class::of(&a.tags, &rule.classes).map(|c| (c, &a.rings)))
        .collect();
    areas.sort_by_key(|(c, _)| *c);
    for (class, rings) in areas {
        raster.fill(rings, class);
    }

    let g = &settings.grid;
    let per = (g.sector_m / rule.sample_m).round() as usize;
    let mut covers = Vec::with_capacity(g.columns * g.rows);
    for row in 0..g.rows {
        for col in 0..g.columns {
            let mut counts = [0usize; CLASSES];
            for r in row * per..(row + 1) * per {
                for c in col * per..(col + 1) * per {
                    counts[usize::from(raster.get(c, r))] += 1;
                }
            }
            let total = (per * per) as f64;
            let land = total - counts[Class::Water as usize] as f64;
            let share = |n: usize| if land > 0.0 { n as f64 / land } else { 0.0 };
            let building = share(counts[Class::Building as usize]);
            covers.push(SectorCover {
                water: counts[Class::Water as usize] as f64 / total,
                building,
                built: building + share(counts[Class::Built as usize]),
                woods: share(counts[Class::Woods as usize]),
                broken: share(counts[Class::Broken as usize]),
                open: share(counts[Class::Open as usize]),
                road_m: 0.0,
            });
        }
    }

    // Main roads: the length of each road segment inside each sector.
    for way in extract.ways.values() {
        if !way
            .tags
            .get("highway")
            .is_some_and(|v| rule.road_highways.iter().any(|h| h == v))
        {
            continue;
        }
        for part in &way.parts {
            for seg in part.windows(2) {
                add_road(settings, &mut covers, seg[0], seg[1]);
            }
        }
    }
    (covers, raster)
}

fn add_road(settings: &Settings, covers: &mut [SectorCover], p: Pt, q: Pt) {
    let g = &settings.grid;
    let s = g.sector_m;
    let span = |a: f64, b: f64, n: usize| {
        let lo = (a.min(b) / s).floor().max(0.0) as usize;
        let hi = ((a.max(b) / s).floor()).min(n as f64 - 1.0);
        (lo, hi)
    };
    let (c0, c1) = span(p.x, q.x, g.columns);
    let (r0, r1) = span(p.y, q.y, g.rows);
    if c1 < 0.0 || r1 < 0.0 {
        return;
    }
    for row in r0..=r1 as usize {
        for col in c0..=c1 as usize {
            let rect = (
                col as f64 * s,
                row as f64 * s,
                (col + 1) as f64 * s,
                (row + 1) as f64 * s,
            );
            covers[row * g.columns + col].road_m += clipped_length(p, q, rect);
        }
    }
}

/// The length of segment `p`-`q` inside the rectangle (x0, y0, x1, y1), by
/// Liang-Barsky clipping.
pub fn clipped_length(p: Pt, q: Pt, (x0, y0, x1, y1): (f64, f64, f64, f64)) -> f64 {
    let (dx, dy) = (q.x - p.x, q.y - p.y);
    let (mut t0, mut t1) = (0.0f64, 1.0f64);
    for (d, room) in [
        (-dx, p.x - x0),
        (dx, x1 - p.x),
        (-dy, p.y - y0),
        (dy, y1 - p.y),
    ] {
        if d == 0.0 {
            if room < 0.0 {
                return 0.0;
            }
        } else {
            let t = room / d;
            if d < 0.0 {
                t0 = t0.max(t);
            } else {
                t1 = t1.min(t);
            }
        }
    }
    if t1 <= t0 {
        0.0
    } else {
        (t1 - t0) * dx.hypot(dy)
    }
}

/// Formula M1: the sector's terrain, and every label whose threshold it
/// passed, most restrictive first.
pub fn terrain(c: &SectorCover, rule: &TerrainRule) -> (Terrain, Vec<Terrain>) {
    let mut labels = Vec::new();
    if c.built >= rule.built_area || c.building >= rule.building_cover {
        labels.push(Terrain::Built);
    }
    if c.woods >= rule.woods {
        labels.push(Terrain::Woods);
    }
    if c.woods + c.broken >= rule.broken {
        labels.push(Terrain::Broken);
    }
    if c.road_m >= rule.road_m {
        labels.push(Terrain::Road);
    }
    (labels.first().copied().unwrap_or(Terrain::Open), labels)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pt(x: f64, y: f64) -> Pt {
        Pt { x, y }
    }

    fn square(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<Pt> {
        vec![pt(x0, y0), pt(x1, y0), pt(x1, y1), pt(x0, y1), pt(x0, y0)]
    }

    fn count(r: &Raster, class: Class) -> usize {
        (0..r.height)
            .flat_map(|row| (0..r.width).map(move |col| (col, row)))
            .filter(|&(c, w)| r.get(c, w) == class as u8)
            .count()
    }

    #[test]
    fn filling_follows_the_even_odd_rule() {
        let mut r = Raster::new(100.0, 100.0, 1.0);
        // A 60 m square with a 20 m hole.
        r.fill(
            &[
                square(10.0, 10.0, 70.0, 70.0),
                square(30.0, 30.0, 50.0, 50.0),
            ],
            Class::Woods,
        );
        assert_eq!(count(&r, Class::Woods), 60 * 60 - 20 * 20);
        // A lower class never covers a higher one; a higher one does.
        r.fill(&[square(0.0, 0.0, 100.0, 100.0)], Class::Broken);
        assert_eq!(count(&r, Class::Woods), 60 * 60 - 20 * 20);
        r.fill(&[square(10.0, 10.0, 20.0, 20.0)], Class::Water);
        assert_eq!(count(&r, Class::Water), 100);
        assert_eq!(count(&r, Class::Woods), 60 * 60 - 20 * 20 - 100);
    }

    #[test]
    fn areas_past_the_edge_are_clipped() {
        let mut r = Raster::new(100.0, 100.0, 1.0);
        r.fill(&[square(-50.0, -50.0, 50.0, 150.0)], Class::Built);
        assert_eq!(count(&r, Class::Built), 50 * 100);
    }

    #[test]
    fn segment_length_inside_a_box() {
        let boxed = (0.0, 0.0, 10.0, 10.0);
        assert!((clipped_length(pt(-5.0, 5.0), pt(15.0, 5.0), boxed) - 10.0).abs() < 1e-9);
        assert!((clipped_length(pt(5.0, 5.0), pt(8.0, 9.0), boxed) - 5.0).abs() < 1e-9);
        assert_eq!(clipped_length(pt(-5.0, -5.0), pt(-1.0, 20.0), boxed), 0.0);
    }
}
