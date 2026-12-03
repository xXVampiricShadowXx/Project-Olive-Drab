// SPDX-License-Identifier: AGPL-3.0-or-later
//! Formulas M2 and M3: where the river runs between sectors, and where it
//! can be crossed.
//!
//! The engine's river runs along sector edges, while a real river winds
//! through the middle of sectors. So the river is moved onto edges:
//!
//! - **PLACEHOLDER formula M2.** Two neighboring sectors are on opposite
//!   banks when the straight line between their centres crosses the river
//!   an odd number of times. The edge between them is then a river edge.
//! - **PLACEHOLDER formula M3.** Every point where a road or path in
//!   `crossing_highways` crosses the river line is a crossing point. It
//!   belongs to the river edge whose two sectors contain it, nearest that
//!   edge. A river edge with at least one crossing point is a crossing.
//!   Points no river edge's sectors contain are left out: there the river
//!   does not split sectors.

use std::collections::{BTreeMap, BTreeSet};

use crate::osm::{Extract, Pt};
use crate::settings::Settings;

/// Where a road or path crosses the river.
#[derive(Clone, Debug)]
pub struct CrossingPoint {
    /// The two sectors' indexes, lower first.
    pub edge: (usize, usize),
    pub at: Pt,
    /// What crosses there, in words, such as `secondary road 653 (way 7)`.
    pub what: String,
}

/// The river's line, in parts, from every way that belongs to it.
pub fn river_lines(settings: &Settings, extract: &Extract) -> Vec<Vec<Pt>> {
    let rule = &settings.river;
    let named = |tags: &crate::osm::Tags| tags.get("name") == Some(&rule.name);
    let flowing = |tags: &crate::osm::Tags| {
        tags.get("waterway")
            .is_some_and(|w| rule.waterways.iter().any(|v| v == w))
    };
    let mut lines: BTreeMap<i64, Vec<Vec<Pt>>> = BTreeMap::new();
    for way in extract.ways.values() {
        if named(&way.tags) && flowing(&way.tags) {
            lines.insert(way.id, way.parts.clone());
        }
    }
    // A river can also be a relation whose member ways carry no name.
    for rel in &extract.relations {
        let is_river =
            rel.tags.get("type").map(String::as_str) == Some("waterway") || flowing(&rel.tags);
        if !(named(&rel.tags) && is_river) {
            continue;
        }
        for m in rel.members.iter().filter(|m| m.kind == "way") {
            let parts = match extract.ways.get(&m.id) {
                Some(way) => way.parts.clone(),
                None => m.parts.clone(),
            };
            lines.entry(m.id).or_insert(parts);
        }
    }
    lines.into_values().flatten().collect()
}

/// Which side of the line through `a` and `b` the point `c` lies on.
fn orient(a: Pt, b: Pt, c: Pt) -> f64 {
    (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)
}

/// True when segment `a`-`b` crosses segment `p`-`q`. Each segment counts
/// as including its first point and not its last, so a line passing
/// through a shared point is counted once.
pub fn crosses(a: Pt, b: Pt, p: Pt, q: Pt) -> bool {
    (orient(a, b, p) >= 0.0) != (orient(a, b, q) >= 0.0)
        && (orient(p, q, a) >= 0.0) != (orient(p, q, b) >= 0.0)
}

fn intersection(a: Pt, b: Pt, p: Pt, q: Pt) -> Pt {
    let d = (b.x - a.x) * (q.y - p.y) - (b.y - a.y) * (q.x - p.x);
    if d.abs() < 1e-12 {
        return p;
    }
    let t = ((p.x - a.x) * (q.y - p.y) - (p.y - a.y) * (q.x - p.x)) / d;
    Pt {
        x: a.x + t * (b.x - a.x),
        y: a.y + t * (b.y - a.y),
    }
}

fn centre(settings: &Settings, index: usize) -> Pt {
    let g = &settings.grid;
    let (col, row) = (index % g.columns, index / g.columns);
    Pt {
        x: (col as f64 + 0.5) * g.sector_m,
        y: (row as f64 + 0.5) * g.sector_m,
    }
}

/// Every pair of edge-sharing sectors, as indexes, lower first.
pub fn neighbor_pairs(settings: &Settings) -> Vec<(usize, usize)> {
    let g = &settings.grid;
    let mut pairs = Vec::new();
    for row in 0..g.rows {
        for col in 0..g.columns {
            let i = row * g.columns + col;
            if col + 1 < g.columns {
                pairs.push((i, i + 1));
            }
            if row + 1 < g.rows {
                pairs.push((i, i + g.columns));
            }
        }
    }
    pairs
}

/// Formula M2: the river edges.
pub fn river_edges(settings: &Settings, lines: &[Vec<Pt>]) -> Vec<(usize, usize)> {
    neighbor_pairs(settings)
        .into_iter()
        .filter(|&(a, b)| {
            let (ca, cb) = (centre(settings, a), centre(settings, b));
            let hits = lines
                .iter()
                .flat_map(|l| l.windows(2))
                .filter(|s| crosses(ca, cb, s[0], s[1]))
                .count();
            hits % 2 == 1
        })
        .collect()
}

/// Formula M3: every crossing point, sorted by edge.
pub fn crossing_points(
    settings: &Settings,
    extract: &Extract,
    lines: &[Vec<Pt>],
    edges: &[(usize, usize)],
) -> Vec<CrossingPoint> {
    let g = &settings.grid;
    let s = g.sector_m;
    let allowed: BTreeSet<&str> = settings
        .river
        .crossing_highways
        .iter()
        .map(String::as_str)
        .collect();
    let river: Vec<(Pt, Pt)> = lines
        .iter()
        .flat_map(|l| l.windows(2).map(|w| (w[0], w[1])))
        .collect();
    let mut points = Vec::new();
    for way in extract.ways.values() {
        let Some(kind) = way.tags.get("highway") else {
            continue;
        };
        if !allowed.contains(kind.as_str()) {
            continue;
        }
        for seg in way.parts.iter().flat_map(|p| p.windows(2)) {
            for &(p, q) in &river {
                if !crosses(seg[0], seg[1], p, q) {
                    continue;
                }
                let at = intersection(seg[0], seg[1], p, q);
                let nearest = edges
                    .iter()
                    .filter_map(|&(a, b)| {
                        let (ca, cb) = (centre(settings, a), centre(settings, b));
                        let (x0, x1) = (ca.x.min(cb.x) - s / 2.0, ca.x.max(cb.x) + s / 2.0);
                        let (y0, y1) = (ca.y.min(cb.y) - s / 2.0, ca.y.max(cb.y) + s / 2.0);
                        let inside = (x0..=x1).contains(&at.x) && (y0..=y1).contains(&at.y);
                        // The shared edge runs through the midpoint of the
                        // two centres, across the line between them.
                        let mid = Pt {
                            x: (ca.x + cb.x) / 2.0,
                            y: (ca.y + cb.y) / 2.0,
                        };
                        let dist = if ca.y == cb.y {
                            (at.x - mid.x).abs()
                        } else {
                            (at.y - mid.y).abs()
                        };
                        inside.then_some(((a, b), dist))
                    })
                    .min_by(|x, y| x.1.total_cmp(&y.1));
                if let Some((edge, _)) = nearest {
                    points.push(CrossingPoint {
                        edge,
                        at,
                        what: describe(&way.tags, way.id),
                    });
                }
            }
        }
    }
    points.sort_by(|x, y| x.edge.cmp(&y.edge).then(x.what.cmp(&y.what)));
    points.dedup_by(|x, y| x.edge == y.edge && x.what == y.what);
    points
}

/// A road or path in words, such as `bridge on ulica Mostowa (residential, way 7)`.
pub fn describe(tags: &crate::osm::Tags, id: i64) -> String {
    let kind = tags.get("highway").map(String::as_str).unwrap_or("way");
    let label = match (tags.get("name"), tags.get("ref")) {
        (Some(name), _) => name.clone(),
        (None, Some(r)) => format!("road {r}"),
        (None, None) => "an unnamed way".to_string(),
    };
    let bridge = if tags.get("bridge").is_some_and(|b| b != "no") {
        "bridge on "
    } else if tags.get("ford").is_some_and(|b| b != "no") {
        "ford on "
    } else {
        ""
    };
    format!("{bridge}{label} ({kind}, way {id})")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pt(x: f64, y: f64) -> Pt {
        Pt { x, y }
    }

    #[test]
    fn a_line_through_a_shared_point_counts_once() {
        let (a, b) = (pt(0.0, 0.0), pt(10.0, 0.0));
        // The polyline crosses the segment at its own vertex (5, 0).
        let line = [pt(5.0, -5.0), pt(5.0, 0.0), pt(5.0, 5.0)];
        let hits = line
            .windows(2)
            .filter(|s| crosses(a, b, s[0], s[1]))
            .count();
        assert_eq!(hits, 1);
        // Touching from one side and turning back is not a crossing.
        let touch = [pt(5.0, -5.0), pt(5.0, 0.0), pt(6.0, -5.0)];
        let hits = touch
            .windows(2)
            .filter(|s| crosses(a, b, s[0], s[1]))
            .count();
        assert_eq!(hits % 2, 0);
    }

    #[test]
    fn intersection_point() {
        let at = intersection(pt(0.0, 0.0), pt(10.0, 10.0), pt(0.0, 10.0), pt(10.0, 0.0));
        assert!(at.dist(pt(5.0, 5.0)) < 1e-9);
    }
}
