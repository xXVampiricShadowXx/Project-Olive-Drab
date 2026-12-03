// SPDX-License-Identifier: AGPL-3.0-or-later
//! The map: named sectors, their terrain, and which sectors touch.
//!
//! A map file such as `data/map/base.toml` follows the authoritative map
//! spec in `docs/reference/prototype/map-and-terrain.md`:
//!
//! - The map is a grid of named sectors. A sector is a named area, not a
//!   precise position.
//! - Sectors that share an edge are adjacent. Diagonals are not.
//! - A river boundary between two rows can be crossed only at the named
//!   crossings. **Assumption:** the spec names the crossings and calls them
//!   slow and vulnerable, so the engine treats every other edge along the
//!   river as impassable for movement. Units can still see across it.
//! - A real river does not follow one row boundary, so a map can instead
//!   list every edge the river runs along, as `river_edges = ["C3-D3",
//!   ...]`. The same assumption applies to those edges. A map built from
//!   OpenStreetMap by `olive-drab-mapgen` does this.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::error::{parse_toml, read_file};
use crate::{Error, Result};

/// A sector's label, such as `C3`.
pub type SectorId = String;

/// The six terrain categories of the timing aid, minus the river crossings,
/// which are links between sectors rather than sectors.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Terrain {
    Open,
    Road,
    Broken,
    Woods,
    Built,
}

impl Terrain {
    pub fn label(self) -> &'static str {
        match self {
            Terrain::Open => "open",
            Terrain::Road => "road",
            Terrain::Broken => "broken",
            Terrain::Woods => "woods",
            Terrain::Built => "built",
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Sector {
    pub id: SectorId,
    pub name: String,
    pub terrain: Terrain,
}

/// A way to move from one sector into a neighbor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    pub to: SectorId,
    /// True for a river crossing, which uses the difficult-crossing time.
    pub crossing: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Approach {
    pub name: String,
    pub edge: String,
    pub sectors: Vec<SectorId>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Objective {
    pub name: String,
    pub kind: String,
    pub sectors: Vec<SectorId>,
}

/// Two sectors a side must both hold to control the pair.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct ControlPair {
    pub name: String,
    pub sectors: Vec<SectorId>,
}

#[derive(Clone, Debug)]
pub struct Map {
    pub name: String,
    pub river_name: Option<String>,
    sectors: BTreeMap<SectorId, Sector>,
    /// Sectors that share an edge. Used for observation.
    neighbors: BTreeMap<SectorId, Vec<SectorId>>,
    /// Neighbors a unit can move into. Used for movement.
    links: BTreeMap<SectorId, Vec<Link>>,
    pub approaches: Vec<Approach>,
    pub objectives: Vec<Objective>,
    pub control_pairs: Vec<ControlPair>,
}

#[derive(Deserialize)]
struct MapFile {
    name: String,
    columns: Vec<String>,
    rows: Vec<u32>,
    river_name: Option<String>,
    river_boundary: Option<String>,
    /// Every pair of neighboring sectors the river runs between, such as
    /// `C3-D3`. Use this or `river_boundary`.
    #[serde(default)]
    river_edges: Vec<String>,
    #[serde(default)]
    crossings: Vec<String>,
    sectors: Vec<SectorFile>,
    #[serde(default)]
    approaches: Vec<Approach>,
    #[serde(default)]
    objectives: Vec<Objective>,
    #[serde(default)]
    control_pairs: Vec<ControlPair>,
}

#[derive(Deserialize)]
struct SectorFile {
    id: SectorId,
    name: String,
    terrain: Terrain,
}

impl Map {
    pub fn load(path: &Path) -> Result<Map> {
        let text = read_file(path)?;
        let file: MapFile = parse_toml(&text, path)?;
        Map::build(file).map_err(|e| Error::new(format!("{}: {e}", path.display())))
    }

    pub fn from_toml(text: &str) -> Result<Map> {
        let file: MapFile = toml::from_str(text).map_err(|e| Error::new(e.to_string()))?;
        Map::build(file)
    }

    fn build(file: MapFile) -> Result<Map> {
        // Place every sector on the grid.
        let mut grid: BTreeMap<(usize, usize), SectorId> = BTreeMap::new();
        let mut sectors = BTreeMap::new();
        for s in file.sectors {
            let (col, row) = grid_position(&s.id, &file.columns, &file.rows)?;
            if grid.insert((col, row), s.id.clone()).is_some() {
                return Err(Error::new(format!("sector {} is listed twice", s.id)));
            }
            sectors.insert(
                s.id.clone(),
                Sector {
                    id: s.id,
                    name: s.name,
                    terrain: s.terrain,
                },
            );
        }
        let expected = file.columns.len() * file.rows.len();
        if sectors.len() != expected {
            return Err(Error::new(format!(
                "the grid has {expected} cells but the file lists {} sectors",
                sectors.len()
            )));
        }

        // The river runs along sector edges: either every edge between two
        // rows, or the edges the file lists. Only the crossings link the
        // sectors on either side of it.
        let mut river: BTreeSet<(SectorId, SectorId)> = BTreeSet::new();
        if let Some(text) = &file.river_boundary {
            let (upper, lower) = parse_boundary(text, &file.rows)?;
            for col in 0..file.columns.len() {
                if let (Some(a), Some(b)) = (grid.get(&(col, upper)), grid.get(&(col, lower))) {
                    river.insert((a.clone(), b.clone()));
                    river.insert((b.clone(), a.clone()));
                }
            }
        }
        let place: BTreeMap<&SectorId, (usize, usize)> =
            grid.iter().map(|(&pos, id)| (id, pos)).collect();
        for e in &file.river_edges {
            let (a, b) = sector_pair(e, "river edge", &sectors)?;
            let ((ac, ar), (bc, br)) = (place[&a], place[&b]);
            if ac.abs_diff(bc) + ar.abs_diff(br) != 1 {
                return Err(Error::new(format!(
                    "river edge {e} joins sectors that do not share an edge"
                )));
            }
            river.insert((a.clone(), b.clone()));
            river.insert((b, a));
        }
        let mut crossings: BTreeSet<(SectorId, SectorId)> = BTreeSet::new();
        for c in &file.crossings {
            let (a, b) = sector_pair(c, "crossing", &sectors)?;
            crossings.insert((a.clone(), b.clone()));
            crossings.insert((b, a));
        }

        let mut neighbors: BTreeMap<SectorId, Vec<SectorId>> = BTreeMap::new();
        let mut links: BTreeMap<SectorId, Vec<Link>> = BTreeMap::new();
        for (&(col, row), id) in &grid {
            let mut near = Vec::new();
            let mut ways = Vec::new();
            let candidates = [
                (col, row.wrapping_sub(1)),
                (col + 1, row),
                (col, row + 1),
                (col.wrapping_sub(1), row),
            ];
            for (c, r) in candidates {
                let Some(other) = grid.get(&(c, r)) else {
                    continue;
                };
                near.push(other.clone());
                let crosses_river = river.contains(&(id.clone(), other.clone()));
                if !crosses_river {
                    ways.push(Link {
                        to: other.clone(),
                        crossing: false,
                    });
                } else if crossings.contains(&(id.clone(), other.clone())) {
                    ways.push(Link {
                        to: other.clone(),
                        crossing: true,
                    });
                }
            }
            near.sort();
            ways.sort_by(|a, b| a.to.cmp(&b.to));
            neighbors.insert(id.clone(), near);
            links.insert(id.clone(), ways);
        }
        for (a, b) in &crossings {
            if !links[a].iter().any(|l| &l.to == b && l.crossing) {
                return Err(Error::new(format!(
                    "crossing {a}-{b} does not cross the river"
                )));
            }
        }

        let map = Map {
            name: file.name,
            river_name: file.river_name,
            sectors,
            neighbors,
            links,
            approaches: file.approaches,
            objectives: file.objectives,
            control_pairs: file.control_pairs,
        };
        let named = map
            .approaches
            .iter()
            .flat_map(|a| &a.sectors)
            .chain(map.objectives.iter().flat_map(|o| &o.sectors))
            .chain(map.control_pairs.iter().flat_map(|p| &p.sectors));
        for id in named {
            if !map.contains(id) {
                return Err(Error::new(format!("unknown sector {id}")));
            }
        }
        Ok(map)
    }

    pub fn contains(&self, id: &str) -> bool {
        self.sectors.contains_key(id)
    }

    pub fn sector(&self, id: &str) -> Option<&Sector> {
        self.sectors.get(id)
    }

    /// The terrain of a sector. Panics on an unknown sector, which the
    /// scenario loader rules out.
    pub fn terrain(&self, id: &str) -> Terrain {
        self.sectors[id].terrain
    }

    pub fn sectors(&self) -> impl Iterator<Item = &Sector> {
        self.sectors.values()
    }

    /// Sectors that share an edge with `id`, river or not.
    pub fn neighbors(&self, id: &str) -> &[SectorId] {
        self.neighbors.get(id).map(Vec::as_slice).unwrap_or(&[])
    }

    pub fn are_neighbors(&self, a: &str, b: &str) -> bool {
        self.neighbors(a).iter().any(|n| n == b)
    }

    /// Neighbors a unit can move into from `id`.
    pub fn links(&self, id: &str) -> &[Link] {
        self.links.get(id).map(Vec::as_slice).unwrap_or(&[])
    }

    pub fn link(&self, from: &str, to: &str) -> Option<&Link> {
        self.links(from).iter().find(|l| l.to == to)
    }

    /// Every sector that belongs to a control pair.
    pub fn control_sectors(&self) -> BTreeSet<SectorId> {
        self.control_pairs
            .iter()
            .flat_map(|p| p.sectors.iter().cloned())
            .collect()
    }
}

/// Splits `C4` into its column and row positions on the grid.
fn grid_position(id: &str, columns: &[String], rows: &[u32]) -> Result<(usize, usize)> {
    let split = id.find(|c: char| c.is_ascii_digit()).unwrap_or(id.len());
    let (col, row) = id.split_at(split);
    let bad = || Error::new(format!("sector {id} is not on the grid"));
    let col = columns.iter().position(|c| c == col).ok_or_else(bad)?;
    let row: u32 = row.parse().map_err(|_| bad())?;
    let row = rows.iter().position(|r| *r == row).ok_or_else(bad)?;
    Ok((col, row))
}

/// Reads a pair of sectors such as `C4-C5`, for a crossing or a river edge.
fn sector_pair(
    text: &str,
    what: &str,
    sectors: &BTreeMap<SectorId, Sector>,
) -> Result<(SectorId, SectorId)> {
    let (a, b) = text
        .split_once('-')
        .ok_or_else(|| Error::new(format!("{what} \"{text}\" should look like C4-C5")))?;
    for id in [a, b] {
        if !sectors.contains_key(id) {
            return Err(Error::new(format!(
                "{what} {text} names unknown sector {id}"
            )));
        }
    }
    Ok((a.to_string(), b.to_string()))
}

/// Reads "between rows 4 and 5" as the two row positions it separates.
fn parse_boundary(text: &str, rows: &[u32]) -> Result<(usize, usize)> {
    let numbers: Vec<u32> = text
        .split(|c: char| !c.is_ascii_digit())
        .filter(|s| !s.is_empty())
        .filter_map(|s| s.parse().ok())
        .collect();
    let bad = || {
        Error::new(format!(
            "river boundary \"{text}\" should name two neighboring rows"
        ))
    };
    let [a, b] = numbers.as_slice() else {
        return Err(bad());
    };
    let a = rows.iter().position(|r| r == a).ok_or_else(bad)?;
    let b = rows.iter().position(|r| r == b).ok_or_else(bad)?;
    if a.abs_diff(b) != 1 {
        return Err(bad());
    }
    Ok((a.min(b), a.max(b)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::base_map;

    #[test]
    fn loads_the_authoritative_grid() {
        let map = base_map();
        assert_eq!(map.sectors().count(), 30);
        assert_eq!(map.terrain("C3"), Terrain::Built);
        assert_eq!(map.terrain("A1"), Terrain::Woods);
        assert_eq!(map.terrain("C2"), Terrain::Road);
        assert_eq!(map.control_pairs.len(), 2);
    }

    #[test]
    fn adjacency_is_edge_sharing_only() {
        let map = base_map();
        assert_eq!(map.neighbors("C3"), ["B3", "C2", "C4", "D3"]);
        assert_eq!(map.neighbors("A1"), ["A2", "B1"]);
        assert!(!map.are_neighbors("C3", "D4"), "diagonals are not adjacent");
    }

    #[test]
    fn the_river_is_crossed_only_at_the_crossings() {
        let map = base_map();
        assert_eq!(
            map.link("C4", "C5"),
            Some(&Link {
                to: "C5".into(),
                crossing: true
            })
        );
        assert_eq!(
            map.link("D5", "D4"),
            Some(&Link {
                to: "D4".into(),
                crossing: true
            })
        );
        assert_eq!(map.link("B4", "B5"), None);
        assert_eq!(map.link("F4", "F5"), None);
        // Units still see across the river.
        assert!(map.are_neighbors("B4", "B5"));
    }

    /// A 3-by-2 map whose river runs north to south, between columns A
    /// and B, then turns east along the bottom of B1 and C1.
    const BENDING_RIVER: &str = r#"
name = "Test"
columns = ["A", "B", "C"]
rows = [1, 2]
river_name = "Test River"
river_edges = ["A1-B1", "A2-B2", "B1-B2", "C1-C2"]
crossings = ["A1-B1", "C1-C2"]
sectors = [
  { id = "A1", name = "a", terrain = "open" },
  { id = "B1", name = "b", terrain = "open" },
  { id = "C1", name = "c", terrain = "open" },
  { id = "A2", name = "d", terrain = "open" },
  { id = "B2", name = "e", terrain = "open" },
  { id = "C2", name = "f", terrain = "open" },
]
"#;

    #[test]
    fn a_river_can_run_along_any_edges() {
        let map = Map::from_toml(BENDING_RIVER).unwrap();
        let crossing = |to: &str| {
            Some(Link {
                to: to.into(),
                crossing: true,
            })
        };
        assert_eq!(map.link("A1", "B1").cloned(), crossing("B1"));
        assert_eq!(map.link("C2", "C1").cloned(), crossing("C1"));
        assert_eq!(map.link("A2", "B2"), None);
        assert_eq!(map.link("B1", "B2"), None);
        // Edges off the river are ordinary links.
        assert_eq!(map.link("B1", "C1").map(|l| l.crossing), Some(false));
        assert_eq!(map.link("B2", "C2").map(|l| l.crossing), Some(false));
        assert!(map.are_neighbors("A2", "B2"));
    }

    #[test]
    fn river_edges_must_join_neighbors() {
        let diagonal = BENDING_RIVER.replace(r#""A1-B1", "A2-B2""#, r#""A1-B2", "A2-B2""#);
        let err = Map::from_toml(&diagonal).unwrap_err().to_string();
        assert!(
            err.contains("A1-B2 joins sectors that do not share an edge"),
            "{err}"
        );

        let off_river = BENDING_RIVER.replace(r#"crossings = ["A1-B1""#, r#"crossings = ["B1-C1""#);
        let err = Map::from_toml(&off_river).unwrap_err().to_string();
        assert!(err.contains("does not cross the river"), "{err}");
    }
}
