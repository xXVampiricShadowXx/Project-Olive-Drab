// SPDX-License-Identifier: AGPL-3.0-or-later
//! The cost map: what it costs to cross each 5 m cell of a terrain map.
//!
//! Players never see it. Units still stand and stop anywhere; the cost map
//! is only how the engine finds and times their routes, the way a
//! navigation app keeps a road graph.
//!
//! For each cell it keeps what matters for moving: the roads, tracks and
//! paths through it, its land cover and whether it is wet, river or lake
//! water, the ditches, streams and barriers in it, and the bridges and
//! fords. From those and the stats it works out, for each way of moving,
//! how many seconds a metre in the cell takes, or that the cell cannot be
//! entered.
//!
//! The crossing rules are the rule owner's (4 December 2026):
//!
//! - A road bridge carries everyone. A footbridge, or a path on a bridge,
//!   carries people on foot only.
//! - A river can be crossed away from a bridge only by a boat or a
//!   river-crossing vehicle.
//! - A lake can be crossed only by amphibious and naval units.
//!
//! **Interpretations**, listed for review in `crates/README.md`:
//!
//! - A river is the Marycha and anything else the map draws as a river:
//!   a watercourse of the river kind, or river cover. Streams and ditches
//!   only slow units (S3), and roads cross them on culverts.
//! - A ford carries every ground unit across a river. Its time (S3) is
//!   added once, on the way into it, however wide the river is.
//! - Lines are drawn into every cell they pass through. A bridge's line is
//!   drawn one cell longer at each end, so it spans the river's cells.
//! - Off a road, the slowest barrier and the slowest small water in a cell
//!   count, and their seconds are spread over the cell's 5 m.
//! - A diagonal step between two cells needs both cells beside it open
//!   too, so nothing slips through the corner of a line.

use std::sync::OnceLock;

use olive_drab_terrain::{Cover, CrossingKind, DM_PER_M, Frame, Point, Terrain, WatercourseKind};

use super::stats::{BARRIER_KINDS, Moving, ROAD_KINDS, Stats, Way};

/// River water in a cell.
pub const RIVER: u8 = 1;
/// Lake water in a cell.
pub const LAKE: u8 = 2;

const ROAD_BRIDGE: u8 = 1;
const FOOT_BRIDGE: u8 = 2;
const FORD: u8 = 4;

const DITCH: u8 = 1;
const STREAM: u8 = 2;

/// What a cell is to one way of moving on land.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Footing {
    /// It cannot enter the cell on land.
    Blocked,
    /// On a road, track or path it can use.
    Road,
    /// Off the roads.
    Ground,
    /// On a bridge over a river or lake.
    Crossing,
    /// In a ford across a river.
    Ford,
}

/// One way of moving's seconds per metre and footing in every cell.
struct Land {
    pace: Vec<f32>,
    footing: Vec<Footing>,
}

/// The cost map of one terrain map.
pub struct CostMap {
    frame: Frame,
    columns: usize,
    rows: usize,
    cell_m: f64,
    cover: Vec<u8>,
    ground_m: Vec<f32>,
    water: Vec<u8>,
    crossing: Vec<u8>,
    small_water: Vec<u8>,
    barriers: Vec<u8>,
    /// The kinds of road in each cell, one bit each in [`ROAD_KINDS`]
    /// order.
    roads: Vec<u16>,
    /// The most important road in each cell, as its place in the map's
    /// list of roads plus one, or 0: for naming routes.
    road_index: Vec<u32>,
    moving: Vec<Moving>,
    land: [OnceLock<Land>; 3],
}

impl CostMap {
    /// Draws the cost map of a terrain map. The stats say what each kind
    /// of cell costs.
    pub fn new(terrain: &Terrain, stats: &Stats) -> CostMap {
        let frame = *terrain.frame();
        let (columns, rows) = (frame.columns(), frame.rows());
        let n = columns * rows;
        let mut map = CostMap {
            frame,
            columns,
            rows,
            cell_m: f64::from(frame.cell_m),
            cover: terrain.cover.cells.clone(),
            ground_m: terrain
                .ground
                .cells
                .iter()
                .map(|h| f32::from(*h) / DM_PER_M as f32)
                .collect(),
            water: vec![0; n],
            crossing: vec![0; n],
            small_water: vec![0; n],
            barriers: vec![0; n],
            roads: vec![0; n],
            road_index: vec![0; n],
            moving: Way::ALL.iter().map(|w| stats.moving(*w).clone()).collect(),
            land: [OnceLock::new(), OnceLock::new(), OnceLock::new()],
        };
        for (i, code) in map.cover.iter().enumerate() {
            map.water[i] = match Cover::from_code(*code) {
                Some(Cover::River) => RIVER,
                Some(Cover::Lake) => LAKE,
                _ => 0,
            };
        }
        let features = &terrain.features;
        for w in features.watercourses.iter().filter(|w| !w.underground) {
            for i in map.cells_of_line(&w.points, false) {
                match w.kind {
                    WatercourseKind::River if map.water[i] == 0 => map.water[i] = RIVER,
                    WatercourseKind::River => {}
                    WatercourseKind::Stream => map.small_water[i] |= STREAM,
                    WatercourseKind::Ditch => map.small_water[i] |= DITCH,
                }
            }
        }
        for (index, road) in features.roads.iter().enumerate() {
            let bit = 1u16 << road_bit(road.kind);
            for i in map.cells_of_line(&road.points, false) {
                map.roads[i] |= bit;
                let better = match map.road_index[i] {
                    0 => true,
                    k => road.kind < features.roads[k as usize - 1].kind,
                };
                if better {
                    map.road_index[i] = index as u32 + 1;
                }
            }
            if road.bridge {
                let flag = if road.kind.is_foot_only() {
                    FOOT_BRIDGE
                } else {
                    ROAD_BRIDGE
                };
                for i in map.cells_of_line(&road.points, true) {
                    map.crossing[i] |= flag;
                }
            }
        }
        for c in &features.crossings {
            let flag = match c.kind {
                CrossingKind::Bridge => ROAD_BRIDGE,
                CrossingKind::Footbridge => FOOT_BRIDGE,
                CrossingKind::Ford => FORD,
            };
            let cells = match c.points.as_slice() {
                [one] => map.block_around(*one),
                line => map.cells_of_line(line, true),
            };
            for i in cells {
                map.crossing[i] |= flag;
            }
        }
        for b in &features.barriers {
            let bit = 1u8 << barrier_bit(b.kind);
            for i in map.cells_of_line(&b.points, false) {
                map.barriers[i] |= bit;
            }
        }
        map
    }

    pub fn frame(&self) -> &Frame {
        &self.frame
    }

    pub fn columns(&self) -> usize {
        self.columns
    }

    pub fn rows(&self) -> usize {
        self.rows
    }

    pub fn cell_m(&self) -> f64 {
        self.cell_m
    }

    /// The index of the cell a point lies in.
    pub fn index(&self, p: Point) -> Option<usize> {
        let (c, r) = self.frame.cell(p)?;
        Some(r * self.columns + c)
    }

    /// The middle of a cell, in metres east and north of the map's
    /// south-west corner.
    pub fn middle_m(&self, i: usize) -> (f64, f64) {
        let (c, r) = (i % self.columns, i / self.columns);
        (
            (c as f64 + 0.5) * self.cell_m,
            ((self.rows - 1 - r) as f64 + 0.5) * self.cell_m,
        )
    }

    /// The middle of a cell as a point.
    pub fn middle(&self, i: usize) -> Point {
        self.frame.cell_center(i % self.columns, i / self.columns)
    }

    /// River or lake water in a cell: [`RIVER`], [`LAKE`] or 0.
    pub fn water(&self, i: usize) -> u8 {
        self.water[i]
    }

    /// The cover of a cell, and whether it is wet.
    pub fn cover(&self, i: usize) -> (Cover, bool) {
        let code = self.cover[i];
        (
            Cover::from_code(code).unwrap_or(Cover::None),
            code & olive_drab_terrain::WET != 0,
        )
    }

    /// True where a footbridge, and no road bridge, crosses.
    pub fn is_footbridge(&self, i: usize) -> bool {
        self.crossing[i] & (FOOT_BRIDGE | ROAD_BRIDGE) == FOOT_BRIDGE
    }

    /// True where a ford crosses.
    pub fn is_ford(&self, i: usize) -> bool {
        self.crossing[i] & FORD != 0
    }

    /// The most important road in a cell, as its place in the map's list
    /// of roads.
    pub fn road_at(&self, i: usize) -> Option<usize> {
        (self.road_index[i] > 0).then(|| self.road_index[i] as usize - 1)
    }

    /// Whether a cell holds a road, track or path a way of moving can use.
    pub fn has_road_for(&self, way: Way, i: usize) -> bool {
        let usable: u16 = ROAD_KINDS
            .iter()
            .enumerate()
            .filter(|(_, k)| way.can_use(**k))
            .fold(0, |m, (b, _)| m | 1 << b);
        self.roads[i] & usable != 0
    }

    /// The ground's height at a point given in metres, interpolated
    /// between the middles of the four nearest cells.
    pub fn height_m(&self, x: f64, y: f64) -> f64 {
        let axis = |v: f64, cells: usize| {
            let g = v / self.cell_m - 0.5;
            let low = g.floor().clamp(0.0, (cells - 1) as f64);
            let weight = (g - low).clamp(0.0, 1.0);
            let low = low as usize;
            (low, (low + 1).min(cells - 1), weight)
        };
        let (west, east, tx) = axis(x, self.columns);
        let (south, north, ty) = axis(y, self.rows);
        let h =
            |c: usize, s: usize| f64::from(self.ground_m[(self.rows - 1 - s) * self.columns + c]);
        let low = h(west, south) * (1.0 - tx) + h(east, south) * tx;
        let high = h(west, north) * (1.0 - tx) + h(east, north) * tx;
        low * (1.0 - ty) + high * ty
    }

    /// The ground's height in a cell, its average, in metres.
    pub fn cell_height_m(&self, i: usize) -> f64 {
        f64::from(self.ground_m[i])
    }

    /// The stats of a way of moving.
    pub fn moving(&self, way: Way) -> &Moving {
        &self.moving[way.index()]
    }

    /// Seconds per metre in a cell for a way of moving on land, before
    /// slope and weather, and the footing there.
    pub fn land(&self, way: Way, i: usize) -> (f64, Footing) {
        let land = self.land[way.index()].get_or_init(|| self.draw_land(way));
        (f64::from(land.pace[i]), land.footing[i])
    }

    fn draw_land(&self, way: Way) -> Land {
        let m = self.moving(way);
        let road_pace: Vec<Option<f64>> = ROAD_KINDS
            .iter()
            .map(|k| {
                if way.can_use(*k) {
                    m.road_pace(*k)
                } else {
                    None
                }
            })
            .collect();
        let barrier_s: Vec<Option<f64>> = BARRIER_KINDS
            .iter()
            .map(|k| m.barrier_seconds(*k))
            .collect();
        // A bridge or ford drawn where no usable road runs is crossed at
        // a local road's or a path's speed.
        let bridge_pace = |flags: u8| {
            if flags & ROAD_BRIDGE != 0 {
                m.road_pace(olive_drab_terrain::RoadKind::Local)
            } else {
                m.road_pace(olive_drab_terrain::RoadKind::Path)
            }
        };
        let n = self.columns * self.rows;
        let mut pace = vec![f32::INFINITY; n];
        let mut footing = vec![Footing::Blocked; n];
        for i in 0..n {
            let best_road = (0..ROAD_KINDS.len())
                .filter(|b| self.roads[i] & (1 << b) != 0)
                .filter_map(|b| road_pace[b])
                .min_by(f64::total_cmp);
            let crossing = self.crossing[i];
            let bridged = match way {
                Way::Foot => crossing & (ROAD_BRIDGE | FOOT_BRIDGE),
                _ => crossing & ROAD_BRIDGE,
            };
            let (cover, wet) = self.cover(i);
            let cell = if self.water[i] != 0 {
                if bridged != 0 {
                    best_road
                        .or_else(|| bridge_pace(bridged))
                        .map(|p| (p, Footing::Crossing))
                } else if self.water[i] == RIVER && crossing & FORD != 0 {
                    // The ford's own time (S3) is added once, on the way
                    // in: see the route finder.
                    best_road
                        .or_else(|| m.ground_pace(Cover::Open, false))
                        .map(|p| (p, Footing::Ford))
                } else {
                    None
                }
            } else if let Some(p) = best_road {
                Some((p, Footing::Road))
            } else if let Some(mut p) = m.ground_pace(cover, wet) {
                let small = self.small_water[i];
                if small != 0 {
                    let s = if crossing & FORD != 0 {
                        m.ford
                    } else {
                        let ditch = if small & DITCH != 0 { m.ditch } else { 0.0 };
                        let stream = if small & STREAM != 0 { m.stream } else { 0.0 };
                        ditch.max(stream)
                    };
                    p += s / self.cell_m;
                }
                let mut worst = Some(0.0f64);
                for (b, s) in barrier_s.iter().enumerate() {
                    if self.barriers[i] & (1 << b) != 0 {
                        worst = match (worst, s) {
                            (Some(w), Some(s)) => Some(w.max(*s)),
                            _ => None,
                        };
                    }
                }
                worst.map(|w| (p + w / self.cell_m, Footing::Ground))
            } else {
                None
            };
            if let Some((p, f)) = cell {
                pace[i] = p as f32;
                footing[i] = f;
            }
        }
        Land { pace, footing }
    }

    /// The cells a line passes through, in order, each once. With
    /// `extend`, the line runs one cell further at each end.
    fn cells_of_line(&self, points: &[Point], extend: bool) -> Vec<usize> {
        let mut pts = points.to_vec();
        if extend && pts.len() >= 2 {
            let reach = self.cell_m * f64::from(DM_PER_M);
            let push = |from: Point, to: Point| -> Point {
                let (dx, dy) = (f64::from(to[0] - from[0]), f64::from(to[1] - from[1]));
                let len = dx.hypot(dy);
                if len == 0.0 {
                    return to;
                }
                [
                    to[0] + (dx / len * reach).round() as i32,
                    to[1] + (dy / len * reach).round() as i32,
                ]
            };
            let last = pts.len() - 1;
            pts[0] = push(points[1], points[0]);
            pts[last] = push(points[last - 1], points[last]);
        }
        let mut out: Vec<usize> = Vec::new();
        for w in pts.windows(2) {
            for (c, r, _, _) in self.frame.cells_along(w[0], w[1]) {
                let i = r * self.columns + c;
                if out.last() != Some(&i) {
                    out.push(i);
                }
            }
        }
        if pts.len() == 1
            && let Some(i) = self.index(pts[0])
        {
            out.push(i);
        }
        out
    }

    /// The cell a point lies in and the eight around it.
    fn block_around(&self, p: Point) -> Vec<usize> {
        let Some((c, r)) = self.frame.cell(p) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for dr in -1i64..=1 {
            for dc in -1i64..=1 {
                let (cc, rr) = (c as i64 + dc, r as i64 + dr);
                if (0..self.columns as i64).contains(&cc) && (0..self.rows as i64).contains(&rr) {
                    out.push(rr as usize * self.columns + cc as usize);
                }
            }
        }
        out
    }
}

fn road_bit(kind: olive_drab_terrain::RoadKind) -> usize {
    ROAD_KINDS
        .iter()
        .position(|k| *k == kind)
        .expect("every road kind is listed")
}

fn barrier_bit(kind: olive_drab_terrain::BarrierKind) -> usize {
    BARRIER_KINDS
        .iter()
        .position(|k| *k == kind)
        .expect("every barrier kind is listed")
}
