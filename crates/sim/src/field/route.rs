// SPDX-License-Identifier: AGPL-3.0-or-later
//! Routes over the real ground: the quickest way from one point to
//! another for a type of unit, in the weather of the moment.
//!
//! The engine finds a route the way a navigation app does. It searches
//! the cost map's 5 m cells for the quickest chain of steps to the
//! destination (an A* search), then straightens the chain, cutting every
//! corner that saves time, so the unit follows a natural line instead of
//! a staircase of cells. The time is worked out along the straightened
//! line, over every cell it crosses, with the slope of the ground under
//! each stretch.
//!
//! **Interpretations**, listed for review in `crates/README.md`:
//!
//! - A unit takes the quickest route. Nothing yet makes it prefer cover
//!   or keep away from the enemy.
//! - A unit is a point: the whole unit follows one line at its own speed.
//! - A destination a unit cannot stand on, such as a building for a
//!   vehicle or a lake for infantry, becomes the nearest point within
//!   300 m it can stand on. If it cannot reach that either, it goes as
//!   near as it can and stops. Within 10 m of where it was sent counts
//!   as there.

use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::f64::consts::SQRT_2;

use olive_drab_terrain::query::distance_m;
use olive_drab_terrain::{Cover, DM_PER_M, Point, Road, RoadKind, Terrain, WaterKind};

use super::costmap::{CostMap, Footing, LAKE, RIVER};
use super::stats::{Moves, Moving, Stats, UnitType, Water, Way, Weather};

/// How far from a place a unit cannot stand on the engine looks for one
/// it can, in metres.
pub const SNAP_M: f64 = 300.0;

/// A unit within this many metres of where it was sent is there: a grid
/// reference to 10 m names a 10 m square.
pub const THERE_M: f64 = 10.0;

/// A shortcut may be this many points of the found chain long, at most.
const MAX_SPAN: usize = 400;
/// The straightening gives up on a shortcut after this many longer ones
/// in a row cost more time.
const MAX_MISSES: usize = 12;
/// How far, in metres, a unit moving evenly between a route's points may
/// be from where it really is.
pub const EVEN_M: f64 = 10.0;

/// What a unit stands on in a cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Road,
    Ground,
    /// A bridge over water.
    Crossing,
    /// Wading or driving through a ford.
    Ford,
    /// Swimming, in boats, or a boat on the water.
    Water,
}

impl Step {
    fn sloped(self) -> bool {
        matches!(self, Step::Road | Step::Ground)
    }
}

/// A type of unit moving over a cost map in some weather.
pub struct Mover<'a> {
    map: &'a CostMap,
    unit: &'a UnitType,
    way: Option<Way>,
    moving: Option<&'a Moving>,
    /// The water it can go on: [`RIVER`] and [`LAKE`] bits.
    swims: u8,
    water_pace: f64,
    into_water_s: f64,
    /// Seconds to go into a ford across a river.
    into_ford_s: f64,
    weather: Weather,
    /// The fewest seconds a metre can take anywhere, for the search.
    min_pace: f64,
}

/// A straight piece of a route inside one cell.
#[derive(Clone, Copy, Debug)]
pub struct Piece {
    pub cell: usize,
    /// Where the piece starts.
    pub from: Point,
    pub length_m: f64,
    pub seconds: f64,
    pub step: Step,
}

impl<'a> Mover<'a> {
    pub fn new(map: &'a CostMap, stats: &Stats, unit: &'a UnitType, weather: Weather) -> Mover<'a> {
        let way = unit.moves.way();
        let swims = match (way, unit.water) {
            (None, _) => RIVER | LAKE,
            (Some(_), Water::None) => 0,
            (Some(_), Water::Rivers) => RIVER,
            (Some(_), Water::RiversAndLakes) => RIVER | LAKE,
        };
        Mover {
            map,
            unit,
            way,
            moving: way.map(|w| map.moving(w)),
            swims,
            water_pace: unit.water_pace().unwrap_or(f64::INFINITY) * weather.off_road,
            into_water_s: unit.into_water_s(),
            into_ford_s: way.map_or(0.0, |w| map.moving(w).ford * weather.off_road),
            weather,
            min_pace: 3.6 / stats.top_kmh(unit) * weather.roads.min(weather.off_road),
        }
    }

    pub fn unit(&self) -> &UnitType {
        self.unit
    }

    pub fn map(&self) -> &CostMap {
        self.map
    }

    /// Seconds per metre in a cell, and what the unit stands on there, or
    /// `None` where it cannot go.
    pub fn cell(&self, i: usize) -> Option<(f64, Step)> {
        let Some(way) = self.way else {
            return (self.map.water(i) != 0).then_some((self.water_pace, Step::Water));
        };
        let (pace, footing) = self.map.land(way, i);
        match footing {
            Footing::Road => Some((pace * self.weather.roads, Step::Road)),
            Footing::Crossing => Some((pace * self.weather.roads, Step::Crossing)),
            Footing::Ford => Some((pace * self.weather.off_road, Step::Ford)),
            Footing::Ground => Some((pace * self.weather.off_road, Step::Ground)),
            Footing::Blocked => {
                (self.map.water(i) & self.swims != 0).then_some((self.water_pace, Step::Water))
            }
        }
    }

    /// True where the unit can stand.
    pub fn can_stand(&self, p: Point) -> bool {
        self.map.index(p).and_then(|i| self.cell(i)).is_some()
    }

    /// What the unit stands on at a point.
    pub fn step_at(&self, p: Point) -> Option<Step> {
        self.map.index(p).and_then(|i| self.cell(i)).map(|c| c.1)
    }

    /// The nearest point within [`SNAP_M`] where the unit can stand: the
    /// point itself if it can stand there.
    pub fn nearest_footing(&self, p: Point) -> Option<Point> {
        if self.can_stand(p) {
            return Some(p);
        }
        let f = self.map.frame();
        let (c0, r0) = f.cell(p)?;
        let reach = (SNAP_M / self.map.cell_m()).ceil() as i64;
        let side = self.map.cell_m() as i32 * DM_PER_M;
        let mut best: Option<(f64, Point)> = None;
        for dr in -reach..=reach {
            for dc in -reach..=reach {
                let (c, r) = (c0 as i64 + dc, r0 as i64 + dr);
                if !(0..self.map.columns() as i64).contains(&c)
                    || !(0..self.map.rows() as i64).contains(&r)
                {
                    continue;
                }
                let i = r as usize * self.map.columns() + c as usize;
                if self.cell(i).is_none() {
                    continue;
                }
                // The point of the cell nearest `p`, a decimetre inside it.
                let m = self.map.middle(i);
                let half = side / 2 - 1;
                let q = [
                    p[0].clamp(m[0] - half, m[0] + half),
                    p[1].clamp(m[1] - half, m[1] + half),
                ];
                let d = distance_m(p, q);
                if d <= SNAP_M && best.is_none_or(|(b, _)| d < b) {
                    best = Some((d, q));
                }
            }
        }
        best.map(|(_, q)| q)
    }

    /// The time of a step between two neighbouring cells.
    fn edge(&self, a: usize, b: usize, here: (f64, Step), there: (f64, Step)) -> Option<f64> {
        let cols = self.map.columns();
        let diagonal = a % cols != b % cols && a / cols != b / cols;
        let length = if diagonal {
            self.map.cell_m() * SQRT_2
        } else {
            self.map.cell_m()
        };
        let (ha, hb) = (self.map.cell_height_m(a), self.map.cell_height_m(b));
        // The ground's grade on each half of the step. A diagonal step
        // passes through the corner the two cells share with two more.
        let (grade_a, grade_b) = if diagonal {
            let corner = (ha
                + hb
                + self.map.cell_height_m(a / cols * cols + b % cols)
                + self.map.cell_height_m(b / cols * cols + a % cols))
                / 4.0;
            let half = length / 2.0;
            ((corner - ha) / half, (hb - corner) / half)
        } else {
            ((hb - ha) / length, (hb - ha) / length)
        };
        let factor = |step: Step, grade: f64| match self.moving {
            Some(m) if step.sloped() => m.slope_factor(grade * 100.0),
            _ => Some(1.0),
        };
        let t = length / 2.0
            * (here.0 * factor(here.1, grade_a)? + there.0 * factor(there.1, grade_b)?);
        Some(t + self.going_in(here.1, there.1))
    }

    /// The seconds it takes to go into the water or a ford, once, when a
    /// step takes the unit from one to the other.
    fn going_in(&self, from: Step, to: Step) -> f64 {
        match to {
            Step::Water if from != Step::Water => self.into_water_s,
            Step::Ford if from != Step::Ford => self.into_ford_s,
            _ => 0.0,
        }
    }

    /// The quickest chain of cells from one cell to another, and whether
    /// it gets there. If the unit cannot reach the goal, the chain leads
    /// to the reachable cell nearest it.
    fn search(&self, start: usize, goal: usize) -> (Vec<usize>, bool) {
        let (cols, rows) = (self.map.columns(), self.map.rows());
        let n = cols * rows;
        let cell_m = self.map.cell_m();
        let (gc, gr) = (goal % cols, goal / cols);
        let cells_to_goal = |i: usize| ((i % cols).abs_diff(gc), (i / cols).abs_diff(gr));
        let estimate = |i: usize| {
            let (dx, dy) = cells_to_goal(i);
            let (lo, hi) = (dx.min(dy) as f64, dx.max(dy) as f64);
            (hi - lo + SQRT_2 * lo) * cell_m * self.min_pace
        };
        let key = |f: f64| (f as f32).to_bits();
        // All three start at zero, which the system hands out without
        // touching the memory: a short search then costs only the cells it
        // comes to, not the whole map's. `came` holds the cell before each,
        // plus one; 0 marks a cell not reached yet, whose `g` says nothing.
        let mut g = vec![0.0_f32; n];
        let mut came = vec![0_u32; n];
        let mut done = vec![false; n];
        let mut queue = BinaryHeap::new();
        queue.push(Reverse((key(estimate(start)), start as u32)));
        let mut nearest = (usize::MAX, start);
        while let Some(Reverse((_, i))) = queue.pop() {
            let i = i as usize;
            if done[i] {
                continue;
            }
            done[i] = true;
            if i == goal {
                return (chain(&came, start, goal), true);
            }
            let (dx, dy) = cells_to_goal(i);
            if dx * dx + dy * dy < nearest.0 {
                nearest = (dx * dx + dy * dy, i);
            }
            let Some(here) = self.cell(i) else { continue };
            let (c, r) = (i % cols, i / cols);
            for (dc, dr) in NEIGHBOURS {
                let (Some(nc), Some(nr)) = (c.checked_add_signed(dc), r.checked_add_signed(dr))
                else {
                    continue;
                };
                if nc >= cols || nr >= rows {
                    continue;
                }
                let j = nr * cols + nc;
                if done[j] {
                    continue;
                }
                let Some(there) = self.cell(j) else { continue };
                if dc != 0
                    && dr != 0
                    && (self.cell(r * cols + nc).is_none() || self.cell(nr * cols + c).is_none())
                {
                    continue;
                }
                let Some(t) = self.edge(i, j, here, there) else {
                    continue;
                };
                let next = g[i] + t as f32;
                if came[j] == 0 || next < g[j] {
                    g[j] = next;
                    came[j] = i as u32 + 1;
                    queue.push(Reverse((key(f64::from(next) + estimate(j)), j as u32)));
                }
            }
        }
        (chain(&came, start, nearest.1), false)
    }

    /// Walks the straight line from `a` to `b`, calling `each` with every
    /// piece of it inside one cell. `before` is what the unit stands on
    /// just before `a`. `None` if the line crosses a cell the unit cannot
    /// enter, cuts the corner of one, or climbs ground too steep for it.
    pub fn walk(
        &self,
        a: Point,
        b: Point,
        before: Step,
        mut each: impl FnMut(Piece),
    ) -> Option<Step> {
        let cols = self.map.columns();
        let length = distance_m(a, b);
        let at = |t: f64| -> Point {
            [
                a[0] + (f64::from(b[0] - a[0]) * t).round() as i32,
                a[1] + (f64::from(b[1] - a[1]) * t).round() as i32,
            ]
        };
        let metres = |t: f64| -> (f64, f64) {
            let d = f64::from(DM_PER_M);
            (
                (f64::from(a[0]) + f64::from(b[0] - a[0]) * t) / d,
                (f64::from(a[1]) + f64::from(b[1] - a[1]) * t) / d,
            )
        };
        let mut last = before;
        let mut previous: Option<(usize, usize)> = None;
        for (c, r, enter, leave) in self.map.frame().cells_along(a, b) {
            let i = r * cols + c;
            let (pace, step) = self.cell(i)?;
            if let Some((pc, pr)) = previous
                && pc != c
                && pr != r
            {
                self.cell(pr * cols + c)?;
                self.cell(r * cols + pc)?;
            }
            let piece = (leave - enter) * length;
            let mut seconds = piece * pace;
            if step.sloped()
                && piece > 0.01
                && let Some(m) = self.moving
            {
                let (x0, y0) = metres(enter);
                let (x1, y1) = metres(leave);
                let grade = (self.map.height_m(x1, y1) - self.map.height_m(x0, y0)) / piece;
                seconds *= m.slope_factor(grade * 100.0)?;
            }
            seconds += self.going_in(last, step);
            each(Piece {
                cell: i,
                from: at(enter),
                length_m: piece,
                seconds,
                step,
            });
            last = step;
            previous = Some((c, r));
        }
        Some(last)
    }

    /// The time of the straight line from `a` to `b`, and what the unit
    /// stands on at `b`.
    pub fn straight(&self, a: Point, b: Point, before: Step) -> Option<(f64, Step)> {
        let mut seconds = 0.0;
        let last = self.walk(a, b, before, |p| seconds += p.seconds)?;
        Some((seconds, last))
    }

    /// Straightens a chain of points: from each point, it jumps to the
    /// furthest later point the straight line reaches no slower than the
    /// chain does. Returns the kept points with the seconds to reach each.
    fn straighten(&self, chain: &[Point], first: Step) -> Result<Vec<(Point, f64, Step)>, String> {
        let mut times = vec![0.0];
        let mut steps = vec![first];
        for w in chain.windows(2) {
            let (t, s) = self
                .straight(w[0], w[1], *steps.last().expect("never empty"))
                .ok_or("the route finder lost its way: a step it found cannot be walked")?;
            times.push(times.last().expect("never empty") + t);
            steps.push(s);
        }
        let mut kept = vec![(chain[0], 0.0, first)];
        let mut anchor = 0;
        let mut at_anchor = (0.0, first);
        while anchor + 1 < chain.len() {
            let mut best = (
                anchor + 1,
                times[anchor + 1] - times[anchor],
                steps[anchor + 1],
            );
            let mut misses = 0;
            let mut j = anchor + 2;
            while j < chain.len() && j - anchor <= MAX_SPAN && misses < MAX_MISSES {
                match self.straight(chain[anchor], chain[j], at_anchor.1) {
                    Some((t, s)) if t <= times[j] - times[anchor] + 1e-9 => {
                        best = (j, t, s);
                        misses = 0;
                    }
                    _ => misses += 1,
                }
                j += 1;
            }
            let (next, t, s) = best;
            at_anchor = (at_anchor.0 + t, s);
            kept.push((chain[next], at_anchor.0, s));
            anchor = next;
        }
        Ok(kept)
    }

    /// Adds points along each straight line of a route wherever the
    /// unit's speed changes, so that moving at an even speed from each
    /// point to the next keeps the unit within [`EVEN_M`] of where it
    /// really is. A line across a field and onto a road gets a point
    /// where it meets the road.
    fn even_out(&self, kept: &[(Point, f64, Step)]) -> Vec<(Point, f64, Step)> {
        let mut out = vec![kept[0]];
        for w in kept.windows(2) {
            let ((a, ta, sa), last) = (w[0], w[1]);
            // Seconds and metres from `a` to the end of each piece of the
            // line, and what the unit stands on there.
            let mut marks: Vec<(f64, f64, Step)> = vec![(0.0, 0.0, sa)];
            let _ = self.walk(a, last.0, sa, |p| {
                let &(t, d, _) = marks.last().expect("never empty");
                marks.push((t + p.seconds, d + p.length_m, p.step));
            });
            let n = marks.len();
            let (total_t, total_d, _) = marks[n - 1];
            if n < 3 || total_t <= 0.0 || total_d <= 0.0 {
                out.push(last);
                continue;
            }
            // Keep the marks where moving evenly would go furthest wrong,
            // until it never goes more than EVEN_M wrong.
            let mut keep = vec![false; n];
            let mut open = vec![(0, n - 1)];
            while let Some((i, j)) = open.pop() {
                let ((ti, di, _), (tj, dj, _)) = (marks[i], marks[j]);
                let mut worst = (EVEN_M, None);
                for (k, &(tk, dk, _)) in marks.iter().enumerate().take(j).skip(i + 1) {
                    let f = if tj > ti { (tk - ti) / (tj - ti) } else { 0.0 };
                    let off = (dk - (di + (dj - di) * f)).abs();
                    if off > worst.0 {
                        worst = (off, Some(k));
                    }
                }
                if let Some(k) = worst.1 {
                    keep[k] = true;
                    open.push((i, k));
                    open.push((k, j));
                }
            }
            let scale = (last.1 - ta) / total_t;
            for (k, &(tk, dk, step)) in marks.iter().enumerate().take(n - 1) {
                if keep[k] {
                    let f = dk / total_d;
                    let p = [
                        a[0] + (f64::from(last.0[0] - a[0]) * f).round() as i32,
                        a[1] + (f64::from(last.0[1] - a[1]) * f).round() as i32,
                    ];
                    out.push((p, ta + tk * scale, step));
                }
            }
            out.push(last);
        }
        out
    }

    /// The quickest route from `from` through each of `via` in turn to
    /// `to`. Places the unit cannot stand on become the nearest it can;
    /// if it cannot reach one, the route ends as near it as it gets.
    pub fn route(&self, from: Point, via: &[Point], to: Point) -> Result<Route, String> {
        let start = self
            .nearest_footing(from)
            .ok_or_else(|| "there is nowhere it can stand within 300 m of its start".to_string())?;
        let first = self.step_at(start).expect("it can stand at its start");
        let mut route = Route {
            points: vec![start],
            times: vec![0.0],
            steps: vec![first],
            asked: via.iter().copied().chain([to]).collect(),
            reached: true,
        };
        for (k, target) in via.iter().chain([&to]).enumerate() {
            let here = *route.points.last().expect("never empty");
            let step = *route.steps.last().expect("never empty");
            let goal = self.nearest_footing(*target);
            let goal_cell = goal
                .and_then(|g| self.map.index(g))
                .or_else(|| self.map.index(*target))
                .ok_or("the destination is off the map")?;
            let here_cell = self.map.index(here).expect("on the map");
            let (cells, got) = self.search(here_cell, goal_cell);
            let mut chain = vec![here];
            chain.extend(cells.iter().map(|i| self.map.middle(*i)));
            match goal {
                Some(g) if got => chain.push(g),
                _ => {}
            }
            chain.dedup();
            let start_time = *route.times.last().expect("never empty");
            let kept = self.straighten(&chain, step)?;
            for (p, t, s) in self.even_out(&kept).into_iter().skip(1) {
                route.points.push(p);
                route.times.push(start_time + t);
                route.steps.push(s);
            }
            // A point to pass that it cannot quite reach is passed as near
            // as it can; only the destination decides whether it got there.
            if !got {
                route.reached = false;
                break;
            }
            if k == via.len() && goal.is_none_or(|g| distance_m(g, *target) > THERE_M) {
                route.reached = false;
            }
        }
        Ok(route)
    }

    /// The route in stretches of one kind of going, and where it crosses
    /// water.
    pub fn describe(&self, route: &Route, terrain: &Terrain) -> Description {
        let mut stretches: Vec<Stretch> = Vec::new();
        let mut crossings: Vec<WaterCrossing> = Vec::new();
        let mut on_water = false;
        let mut elapsed = 0.0;
        for k in 1..route.points.len() {
            let (a, b) = (route.points[k - 1], route.points[k]);
            let walked: Vec<Piece> = {
                let mut v = Vec::new();
                let _ = self.walk(a, b, route.steps[k - 1], |p| v.push(p));
                v
            };
            // Walking a route's own line again gives its times; any
            // rounding is put right at the route's points.
            let scale = {
                let total: f64 = walked.iter().map(|p| p.seconds).sum();
                let want = route.times[k] - route.times[k - 1];
                if total > 0.0 { want / total } else { 0.0 }
            };
            for p in walked {
                let going = self.going(p.cell, p.step, terrain);
                let seconds = p.seconds * scale;
                match stretches.last_mut() {
                    Some(s) if s.going == going => {
                        s.length_m += p.length_m;
                        s.seconds += seconds;
                    }
                    _ => stretches.push(Stretch {
                        going,
                        from: p.from,
                        at_s: elapsed,
                        length_m: p.length_m,
                        seconds,
                    }),
                }
                let water = self.map.water(p.cell) != 0;
                if water && !on_water && self.way.is_some() {
                    crossings.push(WaterCrossing {
                        at_s: elapsed,
                        ..self.crossing(p.cell, p.step, p.from, terrain)
                    });
                }
                on_water = water;
                elapsed += seconds;
            }
        }
        Description {
            stretches,
            crossings,
        }
    }

    fn going(&self, cell: usize, step: Step, terrain: &Terrain) -> Going {
        match step {
            Step::Road => match self.map.road_at(cell) {
                Some(r) => Going::Road(road_label(&terrain.features.roads[r])),
                None => Going::Road("roads".into()),
            },
            Step::Ground => {
                let (cover, wet) = self.map.cover(cell);
                Going::Ground { cover, wet }
            }
            Step::Crossing => Going::Bridge,
            Step::Ford => Going::Ford,
            Step::Water => Going::Water,
        }
    }

    /// How the unit crosses the water in a cell.
    fn crossing(&self, cell: usize, step: Step, at: Point, terrain: &Terrain) -> WaterCrossing {
        let water = water_name(self.map, cell, at, terrain);
        let by = match step {
            Step::Ford => CrossingBy::Ford,
            Step::Crossing if self.map.is_footbridge(cell) => {
                CrossingBy::Bridge("a footbridge".into())
            }
            Step::Crossing => CrossingBy::Bridge(
                match self.map.road_at(cell).map(|r| &terrain.features.roads[r]) {
                    Some(road) if road.number.is_some() || road.name.is_some() => {
                        format!("the bridge on {}", road_label(road))
                    }
                    Some(road) => format!("a bridge on a {}", road.kind.label()),
                    None => "a bridge".to_string(),
                },
            ),
            _ if self.unit.moves == Moves::Foot => CrossingBy::Boats,
            _ => CrossingBy::Swimming,
        };
        WaterCrossing {
            at_s: 0.0,
            point: at,
            water,
            by,
        }
    }
}

/// The eight neighbouring cells: four sides, then four corners.
const NEIGHBOURS: [(isize, isize); 8] = [
    (0, -1),
    (1, 0),
    (0, 1),
    (-1, 0),
    (1, -1),
    (1, 1),
    (-1, 1),
    (-1, -1),
];

/// Follows the search's trail back from `end` to `start`.
fn chain(came: &[u32], start: usize, end: usize) -> Vec<usize> {
    let mut cells = vec![end];
    let mut at = end;
    while at != start {
        at = came[at] as usize - 1;
        cells.push(at);
    }
    cells.reverse();
    cells
}

/// A route: where it bends, and when the unit gets there.
#[derive(Clone, Debug, PartialEq)]
pub struct Route {
    /// The points where the route bends, from its start to its end.
    pub points: Vec<Point>,
    /// Seconds from setting off to each point.
    pub times: Vec<f64>,
    /// What the unit stands on at each point.
    pub steps: Vec<Step>,
    /// Where it was asked to go: each point to pass, then the destination.
    pub asked: Vec<Point>,
    /// False when it ends more than [`THERE_M`] short of its destination.
    pub reached: bool,
}

impl Route {
    /// Seconds from start to end.
    pub fn seconds(&self) -> f64 {
        *self.times.last().unwrap_or(&0.0)
    }

    pub fn length_m(&self) -> f64 {
        self.points.windows(2).map(|w| distance_m(w[0], w[1])).sum()
    }

    pub fn start(&self) -> Point {
        self.points[0]
    }

    pub fn end(&self) -> Point {
        *self.points.last().expect("never empty")
    }

    /// Where the unit is `t` seconds after setting off.
    pub fn position(&self, t: f64) -> Point {
        let k = self.times.partition_point(|&s| s <= t);
        if k == 0 {
            return self.points[0];
        }
        if k >= self.points.len() {
            return self.end();
        }
        let (t0, t1) = (self.times[k - 1], self.times[k]);
        let f = if t1 > t0 { (t - t0) / (t1 - t0) } else { 1.0 };
        let (a, b) = (self.points[k - 1], self.points[k]);
        [
            a[0] + (f64::from(b[0] - a[0]) * f).round() as i32,
            a[1] + (f64::from(b[1] - a[1]) * f).round() as i32,
        ]
    }

    /// Takes at least `seconds`, at a slower, even pace: a deliberate
    /// move.
    pub fn slow_to(&mut self, seconds: f64) {
        let total = self.seconds();
        if total > 0.0 && seconds > total {
            let k = seconds / total;
            for t in &mut self.times {
                *t *= k;
            }
        }
    }

    /// The route up to `t` seconds after setting off, ending where the
    /// unit is then.
    pub fn until(&self, t: f64) -> Route {
        let k = self.times.partition_point(|&s| s < t);
        let mut cut = Route {
            points: self.points[..k.max(1)].to_vec(),
            times: self.times[..k.max(1)].to_vec(),
            steps: self.steps[..k.max(1)].to_vec(),
            asked: self.asked.clone(),
            reached: false,
        };
        if k < self.points.len() && t > 0.0 {
            cut.points.push(self.position(t));
            cut.times.push(t);
            cut.steps.push(self.steps[k]);
        }
        cut
    }

    /// The rest of the route from `t` seconds after setting off: it
    /// starts where the unit is then, and counts its times from there.
    pub fn after(&self, t: f64) -> Route {
        let k = self.times.partition_point(|&s| s <= t).max(1);
        let mut rest = Route {
            points: vec![self.position(t)],
            times: vec![0.0],
            steps: vec![self.steps[(k - 1).min(self.steps.len() - 1)]],
            asked: self.asked.clone(),
            reached: self.reached,
        };
        for i in k..self.points.len() {
            rest.points.push(self.points[i]);
            rest.times.push(self.times[i] - t.max(0.0));
            rest.steps.push(self.steps[i]);
        }
        rest
    }
}

/// The kind of ground a stretch of route covers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Going {
    /// On a road, track or path, named as [`road_label`] names it.
    Road(String),
    /// Off the roads.
    Ground { cover: Cover, wet: bool },
    /// Over a bridge.
    Bridge,
    /// Through a ford.
    Ford,
    /// On the water.
    Water,
}

impl Going {
    /// The going in words, after "on" or "across", such as `road 653` or
    /// `open ground`.
    pub fn label(&self) -> String {
        match self {
            Going::Road(name) => name.clone(),
            Going::Ground { cover, wet } => {
                let ground = match cover {
                    Cover::Open => "open ground",
                    Cover::Orchard => "orchards",
                    Cover::Scrub => "scrub",
                    Cover::Woods => "woods",
                    Cover::Built => "yards and gardens",
                    Cover::Paved => "paved ground",
                    Cover::Building => "buildings",
                    Cover::Pit => "pits",
                    _ => "ground",
                };
                if *wet {
                    format!("wet {ground}")
                } else {
                    ground.to_string()
                }
            }
            Going::Bridge => "a bridge".into(),
            Going::Ford => "a ford".into(),
            Going::Water => "the water".into(),
        }
    }

    /// The word before the label: `on` a road, `through` woods, `across`
    /// open ground.
    pub fn preposition(&self) -> &'static str {
        match self {
            Going::Road(_) | Going::Water => "on",
            Going::Bridge => "over",
            Going::Ford => "through",
            Going::Ground {
                cover: Cover::Woods | Cover::Scrub | Cover::Orchard | Cover::Building,
                ..
            } => "through",
            Going::Ground { .. } => "across",
        }
    }
}

/// A road's name in a route: its number, its street name, or its kind.
pub fn road_label(road: &Road) -> String {
    if let Some(number) = &road.number {
        let first = number.split(';').next().unwrap_or(number);
        format!("road {first}")
    } else if let Some(name) = &road.name {
        name.clone()
    } else {
        match road.kind {
            RoadKind::Internal => "tracks".into(),
            RoadKind::Ride => "forest rides".into(),
            RoadKind::Alley => "alleys".into(),
            RoadKind::Cycleway => "cycle paths".into(),
            RoadKind::Path => "footpaths".into(),
            kind => format!("{}s", kind.label()),
        }
    }
}

/// A stretch of route over one kind of going.
#[derive(Clone, Debug, PartialEq)]
pub struct Stretch {
    pub going: Going,
    /// Where it starts.
    pub from: Point,
    /// Seconds from setting off to its start.
    pub at_s: f64,
    pub length_m: f64,
    pub seconds: f64,
}

/// Where a route crosses a river or lake.
#[derive(Clone, Debug, PartialEq)]
pub struct WaterCrossing {
    /// Seconds from setting off.
    pub at_s: f64,
    pub point: Point,
    /// The water's name, such as `the Marycha` or `Jezioro Sejny`.
    pub water: String,
    pub by: CrossingBy,
}

/// How a unit gets across a river or lake.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CrossingBy {
    /// Over a bridge: `the bridge on road 653`, `a footbridge`.
    Bridge(String),
    Ford,
    /// Infantry in its boats.
    Boats,
    /// An amphibious vehicle in the water, or a boat.
    Swimming,
}

impl WaterCrossing {
    /// The crossing as done: `crossed the Marycha by the bridge on road
    /// 653`.
    pub fn done(&self) -> String {
        let w = &self.water;
        match &self.by {
            CrossingBy::Bridge(b) => format!("crossed {w} by {b}"),
            CrossingBy::Ford => format!("forded {w}"),
            CrossingBy::Boats => format!("crossed {w} in its boats"),
            CrossingBy::Swimming => format!("swam across {w}"),
        }
    }

    /// The crossing as planned: `crosses the Marycha by the bridge on
    /// road 653`.
    pub fn planned(&self) -> String {
        let w = &self.water;
        match &self.by {
            CrossingBy::Bridge(b) => format!("crosses {w} by {b}"),
            CrossingBy::Ford => format!("fords {w}"),
            CrossingBy::Boats => format!("crosses {w} in its boats"),
            CrossingBy::Swimming => format!("swims across {w}"),
        }
    }
}

/// A route in words.
#[derive(Clone, Debug, PartialEq)]
pub struct Description {
    pub stretches: Vec<Stretch>,
    pub crossings: Vec<WaterCrossing>,
}

impl Description {
    /// The ground the route mostly covers: its longest kinds of going,
    /// such as `2.1 km on road 653, 900 m across open ground`.
    pub fn mostly(&self, at_most: usize) -> String {
        let mut totals: Vec<(String, f64)> = Vec::new();
        // Bridges and fords are told as crossings instead.
        let crossings = |s: &&Stretch| matches!(s.going, Going::Bridge | Going::Ford);
        for s in self.stretches.iter().filter(|s| !crossings(s)) {
            let label = format!("{} {}", s.going.preposition(), s.going.label());
            match totals.iter_mut().find(|(l, _)| *l == label) {
                Some((_, m)) => *m += s.length_m,
                None => totals.push((label, s.length_m)),
            }
        }
        totals.sort_by(|a, b| b.1.total_cmp(&a.1));
        totals
            .iter()
            .filter(|(_, m)| *m >= 50.0)
            .take(at_most)
            .map(|(l, m)| format!("{} {l}", distance(*m)))
            .collect::<Vec<_>>()
            .join(", ")
    }
}

/// The name of the river or lake whose water is in a cell, such as `the
/// Marycha` or `lake Sejny`.
fn water_name(map: &CostMap, cell: usize, at: Point, terrain: &Terrain) -> String {
    let named = |w: &olive_drab_terrain::Water| match w.kind {
        WaterKind::River => format!("the {}", w.name),
        WaterKind::Lake if w.name.starts_with("Jezioro") => w.name.clone(),
        WaterKind::Lake => format!("lake {}", w.name),
    };
    let middle = map.middle(cell);
    if let Some(w) = terrain.water_at(middle).or_else(|| terrain.water_at(at)) {
        return named(w);
    }
    // A river drawn as a line: the nearest one with a name.
    let (x, y) = map.middle_m(cell);
    let mut best: Option<(f64, &str)> = None;
    for w in &terrain.features.watercourses {
        if w.kind != olive_drab_terrain::WatercourseKind::River {
            continue;
        }
        let Some(name) = &w.name else { continue };
        for p in &w.points {
            let d = (f64::from(p[0]) / 10.0 - x).hypot(f64::from(p[1]) / 10.0 - y);
            if best.is_none_or(|(b, _)| d < b) {
                best = Some((d, name));
            }
        }
    }
    match (best, map.water(cell)) {
        (Some((d, name)), _) if d < 200.0 => format!("the {name}"),
        (_, LAKE) => "a lake".into(),
        _ => "the river".into(),
    }
}

/// A distance in words: `350 m` or `5.3 km`.
pub fn distance(m: f64) -> String {
    // Rounded to 10 m first, so 998 m reads as 1.0 km, not 1000 m.
    let tens = (m / 10.0).round() * 10.0;
    if tens < 1_000.0 {
        format!("{} m", tens as i64)
    } else {
        format!("{:.1} km", m / 1_000.0)
    }
}

/// A duration in words: `45 s`, `22 min 30 s` or `1 h 05 min`.
pub fn duration(seconds: f64) -> String {
    let s = seconds.round() as i64;
    if s < 60 {
        format!("{s} s")
    } else if s < 3_600 {
        match s % 60 {
            0 => format!("{} min", s / 60),
            r => format!("{} min {r:02} s", s / 60),
        }
    } else {
        let m = (s + 30) / 60;
        format!("{} h {:02} min", m / 60, m % 60)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::field::testmap::{m, stats, valley, with_ford};

    /// A unit type's route over a map, and the route in words.
    fn route(
        terrain: &Terrain,
        kind: &str,
        from: Point,
        via: &[Point],
        to: Point,
        weather: Weather,
    ) -> (Route, Description) {
        let stats = stats();
        let map = CostMap::new(terrain, &stats);
        let unit = stats.unit_type(kind).expect("a unit type in the stats");
        let mover = Mover::new(&map, &stats, unit, weather);
        let route = mover.route(from, via, to).expect("a route");
        let description = mover.describe(&route, terrain);
        (route, description)
    }

    fn clear(terrain: &Terrain, kind: &str, from: Point, to: Point) -> (Route, Description) {
        route(terrain, kind, from, &[], to, Weather::CLEAR)
    }

    /// Where the unit is each second of the route, in metres.
    fn every_second(route: &Route) -> Vec<(f64, f64)> {
        (0..=route.seconds().ceil() as u32)
            .map(|t| {
                let p = route.position(f64::from(t));
                (f64::from(p[0]) / 10.0, f64::from(p[1]) / 10.0)
            })
            .collect()
    }

    #[test]
    fn open_ground_is_crossed_in_a_straight_line() {
        let (r, d) = clear(&valley(), "infantry", m(230.0, 100.0), m(290.0, 100.0));
        assert!(r.reached);
        assert_eq!(r.points, vec![m(230.0, 100.0), m(290.0, 100.0)]);
        // 60 m at 3 km/h.
        assert!((r.seconds() - 72.0).abs() < 1e-3, "{}", r.seconds());
        assert!(d.crossings.is_empty());
        assert_eq!(d.mostly(3), "60 m across open ground");
    }

    #[test]
    fn the_weather_slows_every_move() {
        let rain = stats().weather[&crate::rules::ConditionKind::HeavyRain];
        let (r, _) = route(
            &valley(),
            "infantry",
            m(230.0, 100.0),
            &[],
            m(290.0, 100.0),
            rain,
        );
        assert!((r.seconds() - 72.0 * 1.3).abs() < 1e-3, "{}", r.seconds());
    }

    #[test]
    fn trucks_cross_the_river_by_the_road_bridge() {
        let (r, d) = clear(&valley(), "truck", m(150.0, 20.0), m(260.0, 20.0));
        assert!(r.reached);
        for (x, y) in every_second(&r) {
            if (199.0..=216.0).contains(&x) {
                assert!((44.0..=56.0).contains(&y), "off the bridge at {x} {y}");
            }
        }
        assert_eq!(d.crossings.len(), 1);
        assert_eq!(
            d.crossings[0].done(),
            "crossed the Marycha by the bridge on Polna"
        );
    }

    #[test]
    fn infantry_takes_the_footbridge_and_trucks_cannot() {
        let (from, to) = (m(170.0, 160.0), m(240.0, 160.0));
        let (_, d) = clear(&valley(), "infantry", from, to);
        assert_eq!(d.crossings.len(), 1);
        assert_eq!(d.crossings[0].done(), "crossed the Marycha by a footbridge");
        let (r, d) = clear(&valley(), "truck", from, to);
        assert_eq!(d.crossings.len(), 1);
        assert!(d.crossings[0].done().contains("bridge on Polna"));
        let south = every_second(&r)
            .iter()
            .map(|p| p.1)
            .fold(f64::MAX, f64::min);
        assert!(south < 56.0, "the truck went round by the road bridge");
    }

    #[test]
    fn boats_cross_rivers_but_not_lakes() {
        // Far from both bridges, the boats are quicker than walking round.
        let (r, d) = clear(
            &valley(),
            "infantry-with-boats",
            m(180.0, 590.0),
            m(240.0, 590.0),
        );
        assert!(r.reached);
        assert_eq!(d.crossings.len(), 1);
        assert_eq!(d.crossings[0].done(), "crossed the Marycha in its boats");
        // 10 minutes to launch, cross and land, plus the paddling and the
        // walking either side.
        assert!(
            r.seconds() > 600.0 && r.seconds() < 700.0,
            "{}",
            r.seconds()
        );
        // Infantry without boats walks round by the footbridge.
        let (walk, d) = clear(&valley(), "infantry", m(180.0, 590.0), m(240.0, 590.0));
        assert!(walk.seconds() > r.seconds());
        assert!(d.crossings[0].done().contains("footbridge"));
        // Sent into the lake, the boats stop on its shore.
        let (r, d) = clear(
            &valley(),
            "infantry-with-boats",
            m(280.0, 240.0),
            m(320.0, 240.0),
        );
        assert!(!r.reached);
        assert!(d.crossings.is_empty());
        assert!(distance_m(r.end(), m(300.0, 240.0)) < 1.0, "{:?}", r.end());
    }

    #[test]
    fn amphibious_carriers_go_into_lakes() {
        let (r, d) = clear(
            &valley(),
            "tracked-carrier",
            m(280.0, 240.0),
            m(340.0, 240.0),
        );
        assert!(r.reached);
        assert_eq!(d.crossings.len(), 1);
        assert_eq!(d.crossings[0].done(), "swam across Jezioro Testowe");
        // A truck sent there stops on the shore.
        let (r, _) = clear(&valley(), "truck", m(280.0, 240.0), m(340.0, 240.0));
        assert!(!r.reached);
    }

    #[test]
    fn a_patrol_boat_stays_on_the_water() {
        let (r, _) = clear(&valley(), "patrol-boat", m(310.0, 210.0), m(370.0, 270.0));
        assert!(r.reached);
        // 85 m of lake at 20 km/h.
        assert!((r.seconds() - 85.0 * 0.18).abs() < 0.2, "{}", r.seconds());
        // The river does not join the lake.
        let (r, _) = clear(&valley(), "patrol-boat", m(310.0, 210.0), m(207.0, 300.0));
        assert!(!r.reached);
        let (x, _) = (f64::from(r.end()[0]) / 10.0, 0);
        assert!(x >= 300.0, "it stays in the lake");
    }

    #[test]
    fn a_ford_carries_trucks_across_the_river() {
        let (r, d) = clear(&with_ford(), "truck", m(180.0, 550.0), m(240.0, 550.0));
        assert!(r.reached);
        assert_eq!(d.crossings.len(), 1);
        assert_eq!(d.crossings[0].done(), "forded the Marycha");
        // The ford's two minutes count once, not once for each cell of
        // river.
        assert!(
            r.seconds() > 120.0 && r.seconds() < 140.0,
            "{}",
            r.seconds()
        );
    }

    #[test]
    fn places_a_unit_cannot_stand_on_become_the_nearest_it_can() {
        let (r, _) = clear(&valley(), "truck", m(20.0, 150.0), m(60.0, 150.0));
        assert!(!r.reached);
        assert!(distance_m(r.end(), m(40.0, 150.0)) < 1.0, "{:?}", r.end());
        let (r, d) = clear(&valley(), "infantry", m(20.0, 150.0), m(100.0, 150.0));
        assert!(r.reached);
        assert_eq!(d.mostly(3), "60 m through woods");
    }

    #[test]
    fn hedges_slow_infantry_and_stop_trucks() {
        let (from, to) = (m(290.0, 20.0), m(310.0, 20.0));
        let (r, _) = clear(&valley(), "infantry", from, to);
        // 15 m of open ground at 3 km/h, then 5 m with the hedge's 30 s.
        assert!((r.seconds() - 54.0).abs() < 1e-3, "{}", r.seconds());
        let (r, _) = clear(&valley(), "truck", from, to);
        let north = every_second(&r).iter().map(|p| p.1).fold(0.0, f64::max);
        assert!(north > 44.0, "the truck went through the gap at the road");
    }

    #[test]
    fn steep_ground_slows_tanks_and_stops_trucks() {
        let (from, to) = (m(110.0, 450.0), m(170.0, 450.0));
        let (terrain, stats) = (valley(), stats());
        let map = CostMap::new(&terrain, &stats);
        let mover = |kind: &str| {
            let unit = stats.unit_type(kind).expect("a unit type");
            Mover::new(&map, &stats, unit, Weather::CLEAR)
        };
        let (truck, tank) = (mover("truck"), mover("tank"));
        // Straight over the ridge's 58% slopes: too steep for a truck, not
        // for a tank, which slows on them.
        assert_eq!(truck.straight(from, to, Step::Ground), None);
        let (t, _) = tank
            .straight(from, to, Step::Ground)
            .expect("a tank climbs 58%");
        let flat = 60.0 * 0.18;
        assert!(
            t > flat * 1.2 && t < flat * 2.0,
            "{t} against {flat} on the flat"
        );
        // The truck still gets there, by a longer way.
        let r = truck.route(from, &[], to).expect("a route");
        assert!(r.reached);
        assert!(r.length_m() > 70.0, "{}", r.length_m());
    }

    #[test]
    fn via_points_are_passed_in_turn() {
        let via = m(260.0, 130.0);
        let (r, _) = route(
            &valley(),
            "infantry",
            m(230.0, 100.0),
            &[via],
            m(290.0, 100.0),
            Weather::CLEAR,
        );
        assert!(r.reached);
        assert!(r.points.contains(&via));
        let leg = 30.0 * SQRT_2 * 1.2;
        assert!((r.seconds() - 2.0 * leg).abs() < 1e-3, "{}", r.seconds());
    }

    #[test]
    fn positions_follow_speed_changes_along_a_line() {
        // Along Polna and then off it across the field: the unit moves
        // faster on the road, and its position each second shows it.
        let (r, _) = clear(&valley(), "infantry", m(250.0, 50.0), m(250.0, 90.0));
        for w in r.points.windows(2) {
            assert!(distance_m(w[0], w[1]) > 0.0);
        }
        let half = r.position(r.seconds() / 2.0);
        let walked = distance_m(m(250.0, 50.0), half);
        assert!((walked - 20.0).abs() < EVEN_M, "{walked}");
    }

    #[test]
    fn the_rest_of_a_route_starts_where_the_unit_is() {
        let via = m(260.0, 130.0);
        let (r, _) = route(
            &valley(),
            "infantry",
            m(230.0, 100.0),
            &[via],
            m(290.0, 100.0),
            Weather::CLEAR,
        );
        let half = r.seconds() / 2.0 - 10.0;
        let rest = r.after(half);
        assert_eq!(rest.start(), r.position(half));
        assert_eq!(rest.end(), r.end());
        assert!((rest.seconds() + half - r.seconds()).abs() < 1e-6);
        // Each second of the rest is where the whole route has the unit.
        for t in [0.0, 5.0, 10.0, 30.0] {
            let gap = distance_m(rest.position(t), r.position(half + t));
            assert!(gap < 0.2, "{gap} m off at {t} s");
        }
        assert!((r.until(half).length_m() + rest.length_m() - r.length_m()).abs() < 0.5);
        // From the start, it is the whole route; past the end, only its end.
        assert_eq!(r.after(0.0).points, r.points);
        assert_eq!(r.after(r.seconds() + 5.0).points, vec![r.end()]);
    }

    #[test]
    fn durations_and_distances_read_naturally() {
        assert_eq!(duration(45.0), "45 s");
        assert_eq!(duration(1_350.0), "22 min 30 s");
        assert_eq!(duration(1_200.0), "20 min");
        assert_eq!(duration(3_900.0), "1 h 05 min");
        assert_eq!(distance(347.0), "350 m");
        assert_eq!(distance(998.0), "1.0 km");
        assert_eq!(distance(5_290.0), "5.3 km");
    }
}
