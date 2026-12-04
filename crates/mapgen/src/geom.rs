// SPDX-License-Identifier: AGPL-3.0-or-later
//! Geometry in map metres: points, lines and rings, cutting lines at the
//! map's edge, and finding the raster cells a ring covers or a line
//! crosses.
//!
//! Map metres: `x` runs east from the map's west edge and `y` north from
//! its south edge, as in the terrain package's points, but in metres.

use olive_drab_terrain::{DM_PER_M, Point};

/// A point in map metres.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pt {
    pub x: f64,
    pub y: f64,
}

impl Pt {
    pub fn new(x: f64, y: f64) -> Pt {
        Pt { x, y }
    }

    pub fn dist(self, other: Pt) -> f64 {
        (self.x - other.x).hypot(self.y - other.y)
    }

    /// The nearest point in whole decimetres.
    pub fn dm(self) -> Point {
        let d = f64::from(DM_PER_M);
        [(self.x * d).round() as i32, (self.y * d).round() as i32]
    }

    /// A point in whole decimetres, back in metres.
    pub fn from_dm(p: Point) -> Pt {
        let d = f64::from(DM_PER_M);
        Pt::new(f64::from(p[0]) / d, f64::from(p[1]) / d)
    }
}

/// A line in whole decimetres, without repeated points.
pub fn dm_line(points: &[Pt]) -> Vec<Point> {
    let mut out: Vec<Point> = Vec::with_capacity(points.len());
    for p in points {
        let q = p.dm();
        if out.last() != Some(&q) {
            out.push(q);
        }
    }
    out
}

/// A line's length.
pub fn length(points: &[Pt]) -> f64 {
    points.windows(2).map(|w| w[0].dist(w[1])).sum()
}

/// The distance from `p` to the segment from `a` to `b`.
pub fn segment_dist(p: Pt, a: Pt, b: Pt) -> f64 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let len2 = dx * dx + dy * dy;
    if len2 == 0.0 {
        return p.dist(a);
    }
    let t = (((p.x - a.x) * dx + (p.y - a.y) * dy) / len2).clamp(0.0, 1.0);
    p.dist(Pt::new(a.x + t * dx, a.y + t * dy))
}

/// The distance from `p` to a line.
pub fn line_dist(p: Pt, line: &[Pt]) -> f64 {
    match line {
        [] => f64::INFINITY,
        [only] => p.dist(*only),
        _ => line
            .windows(2)
            .map(|w| segment_dist(p, w[0], w[1]))
            .fold(f64::INFINITY, f64::min),
    }
}

/// The point halfway along a line.
pub fn midpoint(points: &[Pt]) -> Pt {
    let half = length(points) / 2.0;
    let mut gone = 0.0;
    for w in points.windows(2) {
        let step = w[0].dist(w[1]);
        if gone + step >= half && step > 0.0 {
            let t = (half - gone) / step;
            return Pt::new(
                w[0].x + t * (w[1].x - w[0].x),
                w[0].y + t * (w[1].y - w[0].y),
            );
        }
        gone += step;
    }
    points.first().copied().unwrap_or_default()
}

/// A rectangle: west, south, east, north.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}

impl Rect {
    pub fn contains(&self, p: Pt) -> bool {
        (self.x0..self.x1).contains(&p.x) && (self.y0..self.y1).contains(&p.y)
    }
}

/// Cuts a line at a rectangle's edges and keeps the pieces inside.
pub fn clip_line(points: &[Pt], r: Rect) -> Vec<Vec<Pt>> {
    let mut pieces: Vec<Vec<Pt>> = Vec::new();
    let mut current: Vec<Pt> = Vec::new();
    for w in points.windows(2) {
        match clip_segment(w[0], w[1], r) {
            Some((a, b)) => {
                if current.last().is_none_or(|last| last.dist(a) > 1e-9) {
                    if current.len() >= 2 {
                        pieces.push(std::mem::take(&mut current));
                    }
                    current = vec![a];
                }
                current.push(b);
            }
            None => {
                if current.len() >= 2 {
                    pieces.push(std::mem::take(&mut current));
                }
                current.clear();
            }
        }
    }
    if current.len() >= 2 {
        pieces.push(current);
    }
    pieces
}

/// The part of a segment inside a rectangle, by Liang and Barsky's method.
fn clip_segment(a: Pt, b: Pt, r: Rect) -> Option<(Pt, Pt)> {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let (mut t0, mut t1) = (0.0f64, 1.0f64);
    for (p, q) in [
        (-dx, a.x - r.x0),
        (dx, r.x1 - a.x),
        (-dy, a.y - r.y0),
        (dy, r.y1 - a.y),
    ] {
        if p == 0.0 {
            if q < 0.0 {
                return None;
            }
        } else {
            let t = q / p;
            if p < 0.0 {
                t0 = t0.max(t);
            } else {
                t1 = t1.min(t);
            }
        }
    }
    if t0 > t1 || (t1 - t0) * dx.hypot(dy) < 1e-9 && (dx, dy) != (0.0, 0.0) {
        return None;
    }
    let at = |t: f64| Pt::new(a.x + t * dx, a.y + t * dy);
    Some((at(t0), at(t1)))
}

/// A ring's area, by the shoelace formula, and its centroid.
pub fn ring_centroid(ring: &[Pt]) -> (f64, Pt) {
    let (mut a, mut cx, mut cy) = (0.0, 0.0, 0.0);
    let n = ring.len();
    for i in 0..n {
        let (p, q) = (ring[i], ring[(i + 1) % n]);
        let cross = p.x * q.y - q.x * p.y;
        a += cross;
        cx += (p.x + q.x) * cross;
        cy += (p.y + q.y) * cross;
    }
    if a.abs() < 1e-9 {
        return (0.0, ring.first().copied().unwrap_or_default());
    }
    ((a / 2.0).abs(), Pt::new(cx / (3.0 * a), cy / (3.0 * a)))
}

/// The area of rings filled by the even-odd rule, taking every ring
/// inside another as a hole.
pub fn area(rings: &[Vec<Pt>]) -> f64 {
    let mut total = 0.0;
    for (i, ring) in rings.iter().enumerate() {
        let (a, _) = ring_centroid(ring);
        let depth = rings
            .iter()
            .enumerate()
            .filter(|(j, other)| *j != i && ring.first().is_some_and(|p| inside(*p, other)))
            .count();
        total += if depth % 2 == 0 { a } else { -a };
    }
    total.max(0.0)
}

/// A point standing for rings: the centroid of the largest.
pub fn center(rings: &[Vec<Pt>]) -> Pt {
    rings
        .iter()
        .map(|r| ring_centroid(r))
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, c)| c)
        .unwrap_or_default()
}

/// True when `p` lies inside the ring, by the even-odd rule.
pub fn inside(p: Pt, ring: &[Pt]) -> bool {
    let mut odd = false;
    let n = ring.len();
    for i in 0..n {
        let (a, b) = (ring[i], ring[(i + 1) % n]);
        if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) * (b.x - a.x) / (b.y - a.y) {
            odd = !odd;
        }
    }
    odd
}

/// True when `p` lies inside rings filled by the even-odd rule.
pub fn inside_rings(p: Pt, rings: &[Vec<Pt>]) -> bool {
    rings.iter().filter(|r| inside(p, r)).count() % 2 == 1
}

/// Leaves out points that change a line by less than `tolerance`, by
/// Douglas and Peucker's method.
pub fn simplify(points: &[Pt], tolerance: f64) -> Vec<Pt> {
    if points.len() < 3 {
        return points.to_vec();
    }
    let mut keep = vec![false; points.len()];
    let (first, last) = (0, points.len() - 1);
    keep[first] = true;
    keep[last] = true;
    let mut stack = vec![(first, last)];
    while let Some((i, j)) = stack.pop() {
        let (mut far, mut at) = (0.0, i);
        for k in i + 1..j {
            let d = segment_dist(points[k], points[i], points[j]);
            if d > far {
                (far, at) = (d, k);
            }
        }
        if far > tolerance {
            keep[at] = true;
            stack.push((i, at));
            stack.push((at, j));
        }
    }
    points
        .iter()
        .zip(keep)
        .filter_map(|(p, k)| k.then_some(*p))
        .collect()
}

/// A raster's shape: columns and rows of square cells of side `cell`
/// metres, row 0 along the north edge.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cells {
    pub columns: usize,
    pub rows: usize,
    pub cell: f64,
}

impl Cells {
    /// The cell a point lies in, as (column, row).
    pub fn of(&self, p: Pt) -> Option<(usize, usize)> {
        let c = (p.x / self.cell).floor();
        let from_south = (p.y / self.cell).floor();
        if c < 0.0 || from_south < 0.0 {
            return None;
        }
        let (c, s) = (c as usize, from_south as usize);
        (c < self.columns && s < self.rows).then(|| (c, self.rows - 1 - s))
    }

    /// The middle of a cell.
    pub fn center(&self, column: usize, row: usize) -> Pt {
        Pt::new(
            (column as f64 + 0.5) * self.cell,
            ((self.rows - 1 - row) as f64 + 0.5) * self.cell,
        )
    }

    /// Calls `f(column, row)` for every cell whose middle lies inside the
    /// rings, filled by the even-odd rule.
    pub fn fill(&self, rings: &[Vec<Pt>], mut f: impl FnMut(usize, usize)) {
        let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
        for p in rings.iter().flatten() {
            lo = lo.min(p.y);
            hi = hi.max(p.y);
        }
        if lo > hi {
            return;
        }
        // Rows counted from the south whose middles lie between lo and hi.
        let first = ((lo / self.cell - 0.5).ceil().max(0.0)) as usize;
        let last = (hi / self.cell - 0.5).floor();
        if last < 0.0 {
            return;
        }
        let last = (last as usize).min(self.rows.saturating_sub(1));
        let mut xs = Vec::new();
        for s in first..=last {
            let y = (s as f64 + 0.5) * self.cell;
            xs.clear();
            for ring in rings {
                let n = ring.len();
                for i in 0..n {
                    let (a, b) = (ring[i], ring[(i + 1) % n]);
                    if (a.y > y) != (b.y > y) {
                        xs.push(a.x + (y - a.y) * (b.x - a.x) / (b.y - a.y));
                    }
                }
            }
            xs.sort_by(f64::total_cmp);
            for pair in xs.as_chunks::<2>().0 {
                let c0 = (pair[0] / self.cell - 0.5).ceil().max(0.0) as usize;
                let c1 = (pair[1] / self.cell - 0.5).ceil();
                if c1 <= 0.0 {
                    continue;
                }
                for c in c0..(c1 as usize).min(self.columns) {
                    f(c, self.rows - 1 - s);
                }
            }
        }
    }

    /// Calls `f(column, row)` for the cells a line passes through, as a
    /// chain in which each cell shares a side with the next, so nothing
    /// can slip between them diagonally.
    pub fn trace(&self, points: &[Pt], mut f: impl FnMut(usize, usize)) {
        let mut last: Option<(i64, i64)> = None;
        let visit = |c: i64, s: i64, f: &mut dyn FnMut(usize, usize)| {
            if c >= 0 && s >= 0 && (c as usize) < self.columns && (s as usize) < self.rows {
                f(c as usize, self.rows - 1 - s as usize);
            }
        };
        for w in points.windows(2) {
            let steps = (w[0].dist(w[1]) / (self.cell / 4.0)).ceil().max(1.0) as usize;
            for k in 0..=steps {
                let t = k as f64 / steps as f64;
                let p = Pt::new(
                    w[0].x + t * (w[1].x - w[0].x),
                    w[0].y + t * (w[1].y - w[0].y),
                );
                let here = (
                    (p.x / self.cell).floor() as i64,
                    (p.y / self.cell).floor() as i64,
                );
                match last {
                    Some(prev) if prev == here => continue,
                    Some(prev) if prev.0 != here.0 && prev.1 != here.1 => {
                        visit(here.0, prev.1, &mut f);
                    }
                    _ => {}
                }
                visit(here.0, here.1, &mut f);
                last = Some(here);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(x0: f64, y0: f64, side: f64) -> Vec<Pt> {
        vec![
            Pt::new(x0, y0),
            Pt::new(x0 + side, y0),
            Pt::new(x0 + side, y0 + side),
            Pt::new(x0, y0 + side),
        ]
    }

    #[test]
    fn lines_are_cut_at_the_edge() {
        let r = Rect {
            x0: 0.0,
            y0: 0.0,
            x1: 10.0,
            y1: 10.0,
        };
        let line = [
            Pt::new(-5.0, 5.0),
            Pt::new(5.0, 5.0),
            Pt::new(5.0, 15.0),
            Pt::new(8.0, 15.0),
            Pt::new(8.0, 5.0),
        ];
        let pieces = clip_line(&line, r);
        assert_eq!(pieces.len(), 2);
        assert_eq!(
            pieces[0],
            vec![Pt::new(0.0, 5.0), Pt::new(5.0, 5.0), Pt::new(5.0, 10.0)]
        );
        assert_eq!(pieces[1], vec![Pt::new(8.0, 10.0), Pt::new(8.0, 5.0)]);
        assert!(clip_line(&[Pt::new(20.0, 0.0), Pt::new(30.0, 0.0)], r).is_empty());
    }

    #[test]
    fn rings_have_areas_centres_and_insides() {
        let outer = square(0.0, 0.0, 10.0);
        let hole = square(2.0, 2.0, 2.0);
        let (a, c) = ring_centroid(&outer);
        assert!((a - 100.0).abs() < 1e-9 && c.dist(Pt::new(5.0, 5.0)) < 1e-9);
        assert!((area(&[outer.clone(), hole.clone()]) - 96.0).abs() < 1e-9);
        assert!(inside_rings(
            Pt::new(1.0, 1.0),
            &[outer.clone(), hole.clone()]
        ));
        assert!(!inside_rings(Pt::new(3.0, 3.0), &[outer.clone(), hole]));
        assert!(!inside(Pt::new(11.0, 3.0), &outer));
        assert_eq!(
            midpoint(&[Pt::new(0.0, 0.0), Pt::new(4.0, 0.0), Pt::new(4.0, 6.0)]),
            Pt::new(4.0, 1.0)
        );
    }

    #[test]
    fn fills_take_the_cells_whose_middles_are_inside() {
        let cells = Cells {
            columns: 4,
            rows: 4,
            cell: 5.0,
        };
        // A square from 4 to 11 m covers the middles at 7.5 m only... and
        // 2.5 m is outside it.
        let mut got = Vec::new();
        cells.fill(&[square(4.0, 4.0, 7.0)], |c, r| got.push((c, r)));
        assert_eq!(got, vec![(1, 2)]);
        // A ring with a hole.
        let mut got = Vec::new();
        cells.fill(&[square(0.0, 0.0, 20.0), square(4.0, 4.0, 7.0)], |c, r| {
            got.push((c, r))
        });
        assert_eq!(got.len(), 15);
        assert!(!got.contains(&(1, 2)));
        // Off the raster: nothing, and no panic.
        cells.fill(&[square(-30.0, -30.0, 10.0)], |_, _| panic!("outside"));
        let mut got = 0;
        cells.fill(&[square(-30.0, -30.0, 100.0)], |_, _| got += 1);
        assert_eq!(got, 16);
    }

    #[test]
    fn traces_leave_no_diagonal_gaps() {
        let cells = Cells {
            columns: 4,
            rows: 4,
            cell: 5.0,
        };
        let mut got = Vec::new();
        cells.trace(&[Pt::new(0.5, 0.5), Pt::new(19.5, 19.5)], |c, r| {
            got.push((c, r))
        });
        // From the south-west cell to the north-east one, stepping through
        // a side-sharing neighbour at each corner.
        assert_eq!(got.first(), Some(&(0, 3)));
        assert_eq!(got.last(), Some(&(3, 0)));
        for w in got.windows(2) {
            let (a, b) = (w[0], w[1]);
            assert_eq!(a.0.abs_diff(b.0) + a.1.abs_diff(b.1), 1, "{a:?} to {b:?}");
        }
    }

    #[test]
    fn simplifying_keeps_the_corners() {
        let line = [
            Pt::new(0.0, 0.0),
            Pt::new(5.0, 0.1),
            Pt::new(10.0, 0.0),
            Pt::new(10.0, 10.0),
        ];
        assert_eq!(simplify(&line, 1.0), vec![line[0], line[2], line[3]]);
        assert_eq!(
            dm_line(&[Pt::new(0.01, 0.0), Pt::new(0.02, 0.0), Pt::new(1.0, 0.0)]),
            vec![[0, 0], [10, 0]]
        );
    }
}
