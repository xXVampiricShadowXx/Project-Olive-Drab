// SPDX-License-Identifier: AGPL-3.0-or-later
//! The map's features: everything drawn as points, lines and outlines
//! rather than in the rasters.
//!
//! Every position is a [`Point`]: whole decimetres east and north of the
//! map's south-west corner. Lines are lists of points; outlines are lists
//! of closed rings, filled by the even-odd rule, so a ring inside another
//! is a hole.

use serde::{Deserialize, Serialize};

/// Decimetres east and north of the map's south-west corner.
pub type Point = [i32; 2];

/// Every feature layer of a map.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Features {
    pub buildings: Vec<Building>,
    pub roads: Vec<Road>,
    pub watercourses: Vec<Watercourse>,
    pub crossings: Vec<Crossing>,
    pub barriers: Vec<Barrier>,
    pub power_lines: Vec<PowerLine>,
    pub landmarks: Vec<Landmark>,
    pub places: Vec<Place>,
    pub waters: Vec<Water>,
}

fn is_false(b: &bool) -> bool {
    !*b
}

/// A building.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Building {
    /// The footprint: closed rings, filled by the even-odd rule.
    pub rings: Vec<Vec<Point>>,
    #[serde(rename = "use")]
    pub usage: BuildingUse,
    /// Floors above ground, where the source gives them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub storeys: Option<u8>,
    /// The roof's height above the ground, in decimetres.
    pub height_dm: u16,
    /// Where the height came from.
    pub height_from: HeightFrom,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

/// What a building is used for, in the classes of the Polish building
/// register that BDOT10k uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BuildingUse {
    Residential,
    /// Barns, sheds and other farm buildings.
    Farm,
    /// Garages, stations and telecom buildings.
    Transport,
    /// Shops and services.
    Commercial,
    Industrial,
    Office,
    /// Warehouses, silos and tanks.
    Storage,
    /// Schools, culture and sport.
    Education,
    Health,
    Hotel,
    /// Everything else, including churches.
    Other,
}

impl BuildingUse {
    /// A short name for reports, such as `farm building`.
    pub fn label(self) -> &'static str {
        match self {
            BuildingUse::Residential => "residential building",
            BuildingUse::Farm => "farm building",
            BuildingUse::Transport => "transport building",
            BuildingUse::Commercial => "shop or service building",
            BuildingUse::Industrial => "industrial building",
            BuildingUse::Office => "office building",
            BuildingUse::Storage => "storage building",
            BuildingUse::Education => "school, culture or sport building",
            BuildingUse::Health => "health building",
            BuildingUse::Hotel => "hotel",
            BuildingUse::Other => "building",
        }
    }
}

/// Where a building's height came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HeightFrom {
    /// Measured: the surface model over the footprint.
    Surface,
    /// Estimated from the number of floors.
    Storeys,
}

/// A road, track or path, as one line.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Road {
    pub kind: RoadKind,
    pub surface: Surface,
    /// The carriageway's width, in decimetres, where the source gives it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width_dm: Option<u16>,
    /// True where this stretch runs on a bridge.
    #[serde(default, skip_serializing_if = "is_false")]
    pub bridge: bool,
    /// The street's name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The road's number, such as `16` or `653`. Where roads share a
    /// stretch, their numbers, most important first, joined with `;`:
    /// `16;653`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub number: Option<String>,
    pub points: Vec<Point>,
}

/// Road classes, from the Polish road classes BDOT10k records.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RoadKind {
    /// A main road for fast traffic (class GP), such as national road 16.
    Trunk,
    /// A main road (class G).
    Main,
    /// A collector road (class Z).
    Collector,
    /// A local road (class L).
    Local,
    /// An access road (class D).
    Access,
    /// An internal road: farm and forest tracks, yards and estates.
    Internal,
    /// A cleared line between forest compartments.
    Ride,
    /// A pedestrian alley or passage.
    Alley,
    /// A cycle path.
    Cycleway,
    /// A footpath.
    Path,
}

impl RoadKind {
    /// True for ways that carry people on foot but no vehicles: the rule
    /// owner's rule for paths and footbridges.
    pub fn is_foot_only(self) -> bool {
        matches!(self, RoadKind::Alley | RoadKind::Cycleway | RoadKind::Path)
    }

    /// A short name for reports, such as `local road`.
    pub fn label(self) -> &'static str {
        match self {
            RoadKind::Trunk => "trunk road",
            RoadKind::Main => "main road",
            RoadKind::Collector => "collector road",
            RoadKind::Local => "local road",
            RoadKind::Access => "access road",
            RoadKind::Internal => "track",
            RoadKind::Ride => "forest ride",
            RoadKind::Alley => "alley",
            RoadKind::Cycleway => "cycle path",
            RoadKind::Path => "footpath",
        }
    }
}

/// A road's surface.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Surface {
    /// Asphalt, concrete, paving stones or cobbles.
    Paved,
    /// Gravel or crushed stone.
    Gravel,
    /// Bare earth.
    Dirt,
    Unknown,
}

impl Surface {
    pub fn label(self) -> &'static str {
        match self {
            Surface::Paved => "paved",
            Surface::Gravel => "gravel",
            Surface::Dirt => "dirt",
            Surface::Unknown => "unknown surface",
        }
    }
}

/// A river, stream or ditch, as one line along its middle.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Watercourse {
    pub kind: WatercourseKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Width in decimetres, where the source gives it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width_dm: Option<u16>,
    /// True where it runs in a pipe or culvert under the ground.
    #[serde(default, skip_serializing_if = "is_false")]
    pub underground: bool,
    pub points: Vec<Point>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WatercourseKind {
    River,
    Stream,
    /// A drainage ditch.
    Ditch,
}

impl WatercourseKind {
    pub fn label(self) -> &'static str {
        match self {
            WatercourseKind::River => "river",
            WatercourseKind::Stream => "stream",
            WatercourseKind::Ditch => "ditch",
        }
    }
}

/// A place where a way crosses water: a bridge, a footbridge or a ford.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Crossing {
    pub kind: CrossingKind,
    /// The load a bridge carries, in tonnes, where the source gives it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capacity_t: Option<u16>,
    /// Width in decimetres, where the source gives it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width_dm: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The crossing's line, or a single point.
    pub points: Vec<Point>,
    /// Where it came from, such as `osm:way/195180279`.
    pub source: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CrossingKind {
    /// A bridge that carries vehicles.
    Bridge,
    /// A bridge for people on foot only.
    Footbridge,
    /// A place to wade or drive through the water.
    Ford,
}

impl CrossingKind {
    pub fn label(self) -> &'static str {
        match self {
            CrossingKind::Bridge => "bridge",
            CrossingKind::Footbridge => "footbridge",
            CrossingKind::Ford => "ford",
        }
    }
}

/// A line on the ground that hinders movement or blocks the view.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Barrier {
    pub kind: BarrierKind,
    /// Height or depth in decimetres, where the source gives it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height_dm: Option<u16>,
    pub points: Vec<Point>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BarrierKind {
    /// A hedge or belt of bushes.
    Hedge,
    /// A row of trees.
    TreeRow,
    /// A retaining wall.
    Wall,
    /// A steep bank.
    Escarpment,
    /// A raised bank, such as under a road.
    Embankment,
    /// A cutting or dry ditch.
    Cutting,
    /// A flood bank or dike.
    Levee,
}

impl BarrierKind {
    pub fn label(self) -> &'static str {
        match self {
            BarrierKind::Hedge => "hedge",
            BarrierKind::TreeRow => "row of trees",
            BarrierKind::Wall => "retaining wall",
            BarrierKind::Escarpment => "escarpment",
            BarrierKind::Embankment => "embankment",
            BarrierKind::Cutting => "cutting",
            BarrierKind::Levee => "levee",
        }
    }
}

/// An overhead power line.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PowerLine {
    pub voltage: Voltage,
    pub points: Vec<Point>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Voltage {
    High,
    Medium,
}

impl Voltage {
    /// A short name for reports, such as `high-voltage power line`.
    pub fn label(self) -> &'static str {
        match self {
            Voltage::High => "high-voltage power line",
            Voltage::Medium => "medium-voltage power line",
        }
    }
}

/// A point that stands out: a mast, a chimney, a wayside shrine.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Landmark {
    pub kind: LandmarkKind,
    /// Height in decimetres, where the source gives it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height_dm: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub at: Point,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LandmarkKind {
    /// A telecom mast or tower.
    Mast,
    Chimney,
    /// A power line pylon.
    Pylon,
    /// An observation tower.
    Tower,
    /// A wayside shrine, figure or cross.
    Shrine,
    Monument,
    /// A lone grave, such as a war grave.
    Grave,
    /// A deep well.
    Well,
    Fountain,
}

impl LandmarkKind {
    pub fn label(self) -> &'static str {
        match self {
            LandmarkKind::Mast => "mast",
            LandmarkKind::Chimney => "chimney",
            LandmarkKind::Pylon => "pylon",
            LandmarkKind::Tower => "observation tower",
            LandmarkKind::Shrine => "wayside shrine",
            LandmarkKind::Monument => "monument",
            LandmarkKind::Grave => "grave",
            LandmarkKind::Well => "well",
            LandmarkKind::Fountain => "fountain",
        }
    }
}

/// A named town, village or part of one.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Place {
    pub name: String,
    pub kind: PlaceKind,
    /// People living there, where the source gives it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub population: Option<u32>,
    pub at: Point,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlaceKind {
    Town,
    /// A named part of a town.
    TownPart,
    Village,
    /// A named part of a village.
    VillagePart,
    /// A colony: scattered farms.
    Colony,
    /// A settlement, such as a forester's lodge.
    Settlement,
}

impl PlaceKind {
    pub fn label(self) -> &'static str {
        match self {
            PlaceKind::Town => "town",
            PlaceKind::TownPart => "part of town",
            PlaceKind::Village => "village",
            PlaceKind::VillagePart => "part of village",
            PlaceKind::Colony => "colony",
            PlaceKind::Settlement => "settlement",
        }
    }
}

/// A named lake or river, with a point to label it at. Its shape is in
/// the cover raster.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Water {
    pub name: String,
    pub kind: WaterKind,
    pub at: Point,
    /// Its area inside the map, in square metres.
    pub area_m2: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WaterKind {
    Lake,
    River,
}

impl WaterKind {
    pub fn label(self) -> &'static str {
        match self {
            WaterKind::Lake => "lake",
            WaterKind::River => "river",
        }
    }
}

impl Features {
    /// Every point of every feature, for bounds checks.
    pub fn all_points(&self) -> impl Iterator<Item = Point> + '_ {
        let rings = self
            .buildings
            .iter()
            .flat_map(|b| b.rings.iter().flatten().copied());
        let lines = self
            .roads
            .iter()
            .flat_map(|r| r.points.iter().copied())
            .chain(
                self.watercourses
                    .iter()
                    .flat_map(|w| w.points.iter().copied()),
            )
            .chain(self.crossings.iter().flat_map(|c| c.points.iter().copied()))
            .chain(self.barriers.iter().flat_map(|b| b.points.iter().copied()))
            .chain(
                self.power_lines
                    .iter()
                    .flat_map(|p| p.points.iter().copied()),
            );
        let points = self
            .landmarks
            .iter()
            .map(|l| l.at)
            .chain(self.places.iter().map(|p| p.at))
            .chain(self.waters.iter().map(|w| w.at));
        rings.chain(lines).chain(points)
    }

    /// The features as JSON with one feature per line, so a rebuilt map
    /// shows as a readable diff.
    pub fn to_json(&self) -> String {
        fn layer<T: Serialize>(out: &mut String, name: &str, items: &[T], last: bool) {
            out.push_str(&format!("\"{name}\": ["));
            for (i, item) in items.iter().enumerate() {
                out.push_str(if i == 0 { "\n" } else { ",\n" });
                out.push_str(&serde_json::to_string(item).expect("features serialize"));
            }
            out.push_str(if items.is_empty() { "]" } else { "\n]" });
            out.push_str(if last { "\n" } else { ",\n" });
        }
        let mut out = String::from("{\n");
        layer(&mut out, "buildings", &self.buildings, false);
        layer(&mut out, "roads", &self.roads, false);
        layer(&mut out, "watercourses", &self.watercourses, false);
        layer(&mut out, "crossings", &self.crossings, false);
        layer(&mut out, "barriers", &self.barriers, false);
        layer(&mut out, "power_lines", &self.power_lines, false);
        layer(&mut out, "landmarks", &self.landmarks, false);
        layer(&mut out, "places", &self.places, false);
        layer(&mut out, "waters", &self.waters, true);
        out.push_str("}\n");
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_round_trips_one_feature_per_line() {
        let features = Features {
            roads: vec![Road {
                kind: RoadKind::Local,
                surface: Surface::Paved,
                width_dm: Some(55),
                bridge: false,
                name: Some("Łąkowa".into()),
                number: None,
                points: vec![[0, 0], [100, 20]],
            }],
            places: vec![Place {
                name: "Sejny".into(),
                kind: PlaceKind::Town,
                population: Some(5_100),
                at: [56_156, 48_371],
            }],
            ..Features::default()
        };
        let json = features.to_json();
        assert!(json.contains("\n{\"kind\":\"local\",\"surface\":\"paved\",\"width_dm\":55,"));
        assert!(!json.contains("\"bridge\""), "false flags are left out");
        let back: Features = serde_json::from_str(&json).expect("parses");
        assert_eq!(back, features);
    }

    #[test]
    fn paths_are_for_people_on_foot() {
        assert!(RoadKind::Path.is_foot_only());
        assert!(RoadKind::Alley.is_foot_only());
        assert!(!RoadKind::Internal.is_foot_only());
        assert!(!RoadKind::Trunk.is_foot_only());
    }
}
