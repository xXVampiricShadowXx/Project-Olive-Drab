// SPDX-License-Identifier: AGPL-3.0-or-later
//! Reading an Overpass API answer, `[out:json]` with `out geom`, into
//! points, lines and areas in grid metres.
//!
//! Grid metres: `x` runs east from the grid's west edge and `y` runs south
//! from its north edge, so sector `A1` covers `0 <= x < sector_m` and
//! `0 <= y < sector_m`.

use std::collections::BTreeMap;

use serde::Deserialize;

use crate::settings::Settings;
use crate::{Error, Result};

pub type Tags = BTreeMap<String, String>;

/// A point in grid metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pt {
    pub x: f64,
    pub y: f64,
}

/// A tagged OpenStreetMap node.
#[derive(Clone, Debug)]
pub struct Node {
    pub id: i64,
    pub tags: Tags,
    pub at: Pt,
}

/// An OpenStreetMap way. A way with missing points is split into parts.
#[derive(Clone, Debug)]
pub struct Way {
    pub id: i64,
    pub tags: Tags,
    pub parts: Vec<Vec<Pt>>,
}

/// A relation and its members. Way members carry their own points.
#[derive(Clone, Debug)]
pub struct Relation {
    pub id: i64,
    pub tags: Tags,
    pub members: Vec<Member>,
}

#[derive(Clone, Debug)]
pub struct Member {
    /// `node`, `way` or `relation`.
    pub kind: String,
    pub id: i64,
    pub role: String,
    pub parts: Vec<Vec<Pt>>,
}

/// An area: a closed way or a multipolygon relation. Its rings are filled
/// by the even-odd rule, so inner rings are holes.
#[derive(Clone, Debug)]
pub struct Area {
    /// Such as `way 123` or `relation 45`, for reports.
    pub source: String,
    pub tags: Tags,
    pub rings: Vec<Vec<Pt>>,
}

/// Everything read from one Overpass answer.
#[derive(Clone, Debug, Default)]
pub struct Extract {
    pub nodes: Vec<Node>,
    pub ways: BTreeMap<i64, Way>,
    pub relations: Vec<Relation>,
    pub areas: Vec<Area>,
    /// When the Overpass database was last updated, as it reports.
    pub timestamp: Option<String>,
    /// Data the reader had to skip, in words.
    pub warnings: Vec<String>,
}

#[derive(Deserialize)]
struct RawAnswer {
    #[serde(default)]
    osm3s: Option<RawMeta>,
    elements: Vec<RawElement>,
}

#[derive(Deserialize)]
struct RawMeta {
    timestamp_osm_base: Option<String>,
}

#[derive(Deserialize)]
struct RawElement {
    #[serde(rename = "type")]
    kind: String,
    id: i64,
    lat: Option<f64>,
    lon: Option<f64>,
    #[serde(default)]
    geometry: Vec<Option<LatLon>>,
    #[serde(default)]
    members: Vec<RawMember>,
    #[serde(default)]
    tags: Tags,
}

#[derive(Deserialize)]
struct RawMember {
    #[serde(rename = "type")]
    kind: String,
    #[serde(rename = "ref")]
    id: i64,
    #[serde(default)]
    role: String,
    lat: Option<f64>,
    lon: Option<f64>,
    #[serde(default)]
    geometry: Vec<Option<LatLon>>,
}

#[derive(Clone, Copy, Deserialize)]
struct LatLon {
    lat: f64,
    lon: f64,
}

/// Two points closer than this, in metres, are the same point.
const SAME: f64 = 0.01;

impl Pt {
    pub fn dist(self, other: Pt) -> f64 {
        (self.x - other.x).hypot(self.y - other.y)
    }
}

/// True when the tags match a pattern such as `landuse=forest`, or `building=*`
/// for any value except `no`.
pub fn has(tags: &Tags, pattern: &str) -> bool {
    let (key, value) = pattern.split_once('=').unwrap_or((pattern, "*"));
    match tags.get(key) {
        None => false,
        Some(v) if value == "*" => v != "no",
        Some(v) => v == value,
    }
}

/// True when the tags match any of the patterns.
pub fn has_any(tags: &Tags, patterns: &[String]) -> bool {
    patterns.iter().any(|p| has(tags, p))
}

impl Extract {
    /// Reads an Overpass answer, placing every point on the settings' grid.
    pub fn parse(json: &str, settings: &Settings) -> Result<Extract> {
        let raw: RawAnswer = serde_json::from_str(json)
            .map_err(|e| Error::new(format!("not an Overpass JSON answer: {e}")))?;
        let utm = settings.utm();
        let (west, north) = (settings.grid.west, settings.grid.north);
        let place = |ll: LatLon| {
            let (e, n) = utm.forward(ll.lat, ll.lon);
            Pt {
                x: e - west,
                y: north - n,
            }
        };
        let parts = |geometry: &[Option<LatLon>]| -> Vec<Vec<Pt>> {
            let mut out = vec![Vec::new()];
            for p in geometry {
                match p {
                    Some(ll) => out.last_mut().expect("never empty").push(place(*ll)),
                    None => out.push(Vec::new()),
                }
            }
            out.retain(|part| part.len() >= 2);
            out
        };

        let mut x = Extract {
            timestamp: raw.osm3s.and_then(|m| m.timestamp_osm_base),
            ..Extract::default()
        };
        for el in raw.elements {
            match el.kind.as_str() {
                "node" => {
                    if let (Some(lat), Some(lon)) = (el.lat, el.lon) {
                        x.nodes.push(Node {
                            id: el.id,
                            tags: el.tags,
                            at: place(LatLon { lat, lon }),
                        });
                    }
                }
                "way" => {
                    let way = Way {
                        id: el.id,
                        parts: parts(&el.geometry),
                        tags: el.tags,
                    };
                    if way.parts.is_empty() {
                        x.warnings
                            .push(format!("way {} has no usable points", el.id));
                        continue;
                    }
                    x.ways.insert(el.id, way);
                }
                "relation" => {
                    let members = el
                        .members
                        .iter()
                        .map(|m| Member {
                            kind: m.kind.clone(),
                            id: m.id,
                            role: m.role.clone(),
                            parts: match (m.lat, m.lon) {
                                (Some(lat), Some(lon)) => vec![vec![place(LatLon { lat, lon })]],
                                _ => parts(&m.geometry),
                            },
                        })
                        .collect();
                    x.relations.push(Relation {
                        id: el.id,
                        tags: el.tags,
                        members,
                    });
                }
                _ => {}
            }
        }
        x.collect_areas();
        Ok(x)
    }

    /// Turns closed ways and multipolygon relations into areas.
    fn collect_areas(&mut self) {
        for way in self.ways.values() {
            if let [ring] = way.parts.as_slice()
                && ring.len() >= 4
                && ring[0].dist(ring[ring.len() - 1]) < SAME
            {
                self.areas.push(Area {
                    source: format!("way {}", way.id),
                    tags: way.tags.clone(),
                    rings: vec![ring.clone()],
                });
            }
        }
        for rel in &self.relations {
            if !matches!(
                rel.tags.get("type").map(String::as_str),
                Some("multipolygon")
            ) {
                continue;
            }
            let pieces: Vec<Vec<Pt>> = rel
                .members
                .iter()
                .filter(|m| m.kind == "way" && matches!(m.role.as_str(), "outer" | "inner" | ""))
                .flat_map(|m| m.parts.iter().cloned())
                .collect();
            match assemble_rings(pieces) {
                Some(rings) => self.areas.push(Area {
                    source: format!("relation {}", rel.id),
                    tags: rel.tags.clone(),
                    rings,
                }),
                None => self.warnings.push(format!(
                    "relation {} does not close into rings, so it was skipped",
                    rel.id
                )),
            }
        }
    }
}

/// Joins pieces of outline end to end into closed rings. `None` when some
/// piece cannot be closed.
pub fn assemble_rings(mut pieces: Vec<Vec<Pt>>) -> Option<Vec<Vec<Pt>>> {
    let mut rings = Vec::new();
    while let Some(mut ring) = pieces.pop() {
        loop {
            let (first, last) = (ring[0], ring[ring.len() - 1]);
            if ring.len() >= 4 && first.dist(last) < SAME {
                break;
            }
            let next = pieces
                .iter()
                .position(|p| p[0].dist(last) < SAME || p[p.len() - 1].dist(last) < SAME)?;
            let mut piece = pieces.swap_remove(next);
            if piece[0].dist(last) >= SAME {
                piece.reverse();
            }
            ring.extend_from_slice(&piece[1..]);
        }
        rings.push(ring);
    }
    Some(rings)
}

/// The area enclosed by a ring, by the shoelace formula, and its centroid.
pub fn ring_centroid(ring: &[Pt]) -> (f64, Pt) {
    let (mut a, mut cx, mut cy) = (0.0, 0.0, 0.0);
    for w in ring.windows(2) {
        let (p, q) = (w[0], w[1]);
        let cross = p.x * q.y - q.x * p.y;
        a += cross;
        cx += (p.x + q.x) * cross;
        cy += (p.y + q.y) * cross;
    }
    if a.abs() < 1e-9 {
        return (0.0, ring[0]);
    }
    (
        (a / 2.0).abs(),
        Pt {
            x: cx / (3.0 * a),
            y: cy / (3.0 * a),
        },
    )
}

impl Area {
    /// A point standing for the area: the centroid of its largest ring.
    pub fn center(&self) -> Pt {
        self.rings
            .iter()
            .map(|r| ring_centroid(r))
            .max_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, c)| c)
            .unwrap_or(Pt { x: 0.0, y: 0.0 })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pt(x: f64, y: f64) -> Pt {
        Pt { x, y }
    }

    #[test]
    fn tag_patterns() {
        let tags: Tags = [("building".into(), "yes".into())].into();
        assert!(has(&tags, "building=*"));
        assert!(has(&tags, "building=yes"));
        assert!(!has(&tags, "building=house"));
        let no: Tags = [("building".into(), "no".into())].into();
        assert!(!has(&no, "building=*"));
    }

    #[test]
    fn rings_assemble_from_pieces_in_any_direction() {
        let pieces = vec![
            vec![pt(0.0, 0.0), pt(10.0, 0.0)],
            vec![pt(10.0, 10.0), pt(10.0, 0.0)],
            vec![pt(10.0, 10.0), pt(0.0, 10.0), pt(0.0, 0.0)],
        ];
        let rings = assemble_rings(pieces).expect("closes");
        assert_eq!(rings.len(), 1);
        let (area, center) = ring_centroid(&rings[0]);
        assert!((area - 100.0).abs() < 1e-9);
        assert!(center.dist(pt(5.0, 5.0)) < 1e-9);
    }

    #[test]
    fn an_open_outline_is_refused() {
        let pieces = vec![vec![pt(0.0, 0.0), pt(10.0, 0.0), pt(10.0, 10.0)]];
        assert!(assemble_rings(pieces).is_none());
    }
}
