// SPDX-License-Identifier: AGPL-3.0-or-later
//! Unit and terrain stats: `data/rules/stats.toml`.
//!
//! Every number in the file is a placeholder for the rule owner to set,
//! listed as S1 to S13 in `crates/README.md`:
//!
//! - **S1, speed:** each way of moving on land (on foot, wheeled, tracked)
//!   has a speed on each kind of road and on each kind of land cover, and
//!   a factor for wet ground.
//! - **S2, slope:** each 1% of uphill grade adds a share to the time
//!   taken; so does each 1% of downhill grade beyond an easy grade.
//!   Steeper ground than a way of moving's limit cannot be crossed.
//! - **S3, water:** seconds to cross a ditch, a stream or a ford; and, for
//!   units that cross rivers or lakes away from bridges, their speed on
//!   the water and the time to get into it.
//! - **S4, barriers:** which barriers block each way of moving, and the
//!   seconds to cross the others.
//! - **S5, weather:** how much longer moving takes in each condition, on
//!   roads and off them.
//! - **S6, unit types:** each type's way of moving, which water it can
//!   cross, and its footprint.
//! - **S7, sight:** how far each type sees, how high its eyes are, how
//!   tall and how big a target it makes; how much cover, standing still
//!   and the weather hide a target; and how near a sighting must be to be
//!   confirmed or reported. [`super::sight`] applies them.
//! - **S8, weapons:** how far each type's weapons reach. [`super::contact`]
//!   opens a contact when a unit sees an enemy within that reach.
//! - **S9, contact on the map:** how far a unit falls back when it gives
//!   ground or withdraws.
//! - **S10, objectives on the map:** how near a unit must stand to take
//!   or hold an objective, which types can, and how near a fight must be
//!   to a protected site to count as fire on it. [`super::control`]
//!   applies them.
//! - **S11, the dark:** how much longer moving takes in twilight and at
//!   night, and how far units see then, as for weather. [`super::light`]
//!   says when it is light.
//! - **S12, watching:** how much farther a unit that observes sees than
//!   one that holds, and how much less far one that reorganizes.
//! - **S13, recovery:** how long a unit out of contact takes to get back
//!   a step of readiness, holding or reorganizing, and a step of
//!   strength, reorganizing. [`super::recovery`] applies them.
//!
//! The crossing rules themselves are the rule owner's (4 December 2026):
//! a road bridge carries everyone, a footbridge or a path only people on
//! foot, a river can be crossed away from a bridge only by a boat or a
//! river-crossing vehicle, and a lake only by amphibious and naval units.
//! [`super::costmap`] applies them.

use std::collections::BTreeMap;
use std::path::Path;

use olive_drab_terrain::{BarrierKind, Cover, RoadKind};
use serde::{Deserialize, Serialize};

use super::light::Light;
use crate::error::{parse_toml, read_file};
use crate::rules::ConditionKind;
use crate::units::Posture;
use crate::{Error, Result};

/// Seconds per metre at 1 km/h.
const S_PER_M_AT_1_KMH: f64 = 3.6;

/// Every kind of road, track and path, in the map's order.
pub const ROAD_KINDS: [RoadKind; 10] = [
    RoadKind::Trunk,
    RoadKind::Main,
    RoadKind::Collector,
    RoadKind::Local,
    RoadKind::Access,
    RoadKind::Internal,
    RoadKind::Ride,
    RoadKind::Alley,
    RoadKind::Cycleway,
    RoadKind::Path,
];

/// The land covers a unit can stand on, with a speed each.
pub const LAND_COVERS: [Cover; 8] = [
    Cover::Open,
    Cover::Orchard,
    Cover::Scrub,
    Cover::Woods,
    Cover::Built,
    Cover::Paved,
    Cover::Building,
    Cover::Pit,
];

/// Every kind of barrier.
pub const BARRIER_KINDS: [BarrierKind; 7] = [
    BarrierKind::Hedge,
    BarrierKind::TreeRow,
    BarrierKind::Wall,
    BarrierKind::Escarpment,
    BarrierKind::Embankment,
    BarrierKind::Cutting,
    BarrierKind::Levee,
];

/// A way of moving on land.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Way {
    Foot,
    Wheeled,
    Tracked,
}

impl Way {
    pub const ALL: [Way; 3] = [Way::Foot, Way::Wheeled, Way::Tracked];

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn label(self) -> &'static str {
        match self {
            Way::Foot => "foot",
            Way::Wheeled => "wheeled",
            Way::Tracked => "tracked",
        }
    }

    /// Whether this way of moving can use a kind of road at all: paths,
    /// cycle paths and alleys carry people on foot only.
    pub fn can_use(self, road: RoadKind) -> bool {
        self == Way::Foot || !road.is_foot_only()
    }
}

/// How a unit type moves: one way of moving on land, or by boat on water
/// only.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Moves {
    Foot,
    Wheeled,
    Tracked,
    Boat,
}

impl Moves {
    /// The way of moving on land, or `None` for a boat.
    pub fn way(self) -> Option<Way> {
        match self {
            Moves::Foot => Some(Way::Foot),
            Moves::Wheeled => Some(Way::Wheeled),
            Moves::Tracked => Some(Way::Tracked),
            Moves::Boat => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Moves::Foot => "on foot",
            Moves::Wheeled => "wheeled",
            Moves::Tracked => "tracked",
            Moves::Boat => "boat",
        }
    }
}

/// Which water a land unit can cross away from a bridge or a ford.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Water {
    /// None: it crosses only by bridges and fords.
    #[default]
    None,
    /// A boat or a river-crossing vehicle: rivers, but not lakes.
    Rivers,
    /// Amphibious: rivers and lakes.
    RiversAndLakes,
}

/// S1 to S4 for one way of moving on land. Speeds are in km/h.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Moving {
    pub name: String,
    /// S1: the speed on each kind of road, track and path.
    pub roads: BTreeMap<RoadKind, f64>,
    /// S1: the speed off the roads on each kind of land cover.
    pub ground: BTreeMap<Cover, f64>,
    /// S1: multiplies the off-road speed on wet ground.
    pub wet: f64,
    /// S2: the share of time each 1% of uphill grade adds.
    pub uphill: f64,
    /// S2: the share of time each 1% of downhill grade beyond
    /// `easy_downhill_percent` adds.
    pub downhill: f64,
    pub easy_downhill_percent: f64,
    /// S2: ground steeper than this, in percent, cannot be crossed.
    pub max_grade_percent: f64,
    /// S3: seconds to cross a ditch, a stream or a ford.
    pub ditch: f64,
    pub stream: f64,
    pub ford: f64,
    /// S4: the barriers it cannot cross.
    pub blocked_by: Vec<BarrierKind>,
    /// S4: seconds to cross each other barrier.
    pub barriers: BTreeMap<BarrierKind, f64>,
}

impl Moving {
    /// Seconds per metre on a kind of road, or `None` where it cannot go.
    pub fn road_pace(&self, road: RoadKind) -> Option<f64> {
        pace(self.roads.get(&road).copied().unwrap_or(0.0))
    }

    /// Seconds per metre off the roads, or `None` where it cannot go.
    pub fn ground_pace(&self, cover: Cover, wet: bool) -> Option<f64> {
        let speed = self.ground.get(&cover).copied().unwrap_or(0.0);
        pace(if wet { speed * self.wet } else { speed })
    }

    /// How many times as long the going takes on a grade, in percent,
    /// positive uphill: 1 on the flat. `None` where it is too steep.
    pub fn slope_factor(&self, grade_percent: f64) -> Option<f64> {
        // A hair of slack, so a grade worked out a little differently on
        // two paths over the same ground gets the same answer.
        if grade_percent.abs() > self.max_grade_percent + 1e-9 {
            return None;
        }
        Some(if grade_percent >= 0.0 {
            1.0 + self.uphill * grade_percent
        } else {
            1.0 + self.downhill * (-grade_percent - self.easy_downhill_percent).max(0.0)
        })
    }

    /// Seconds to cross a barrier, or `None` if it blocks this way of
    /// moving.
    pub fn barrier_seconds(&self, kind: BarrierKind) -> Option<f64> {
        if self.blocked_by.contains(&kind) {
            None
        } else {
            Some(self.barriers.get(&kind).copied().unwrap_or(0.0))
        }
    }

    /// The fastest speed anywhere, in km/h.
    pub fn top_kmh(&self) -> f64 {
        self.roads
            .values()
            .chain(self.ground.values())
            .fold(0.0, |a, &b| a.max(b))
    }

    fn check(&self, way: Way) -> std::result::Result<(), String> {
        for kind in ROAD_KINDS {
            match (way.can_use(kind), self.roads.get(&kind)) {
                (true, None) => return Err(format!("roads has no speed for {}", key(&kind))),
                (false, Some(_)) => {
                    return Err(format!(
                        "roads gives a speed for {}, which carries people on foot only",
                        key(&kind)
                    ));
                }
                _ => {}
            }
        }
        for cover in LAND_COVERS {
            if !self.ground.contains_key(&cover) {
                return Err(format!("ground has no speed for {}", key(&cover)));
            }
        }
        if let Some(cover) = self.ground.keys().find(|c| !LAND_COVERS.contains(c)) {
            return Err(format!(
                "ground gives a speed for {}; water is crossed by the water rules and the unit types' water speeds",
                key(cover)
            ));
        }
        let speeds = self.roads.values().chain(self.ground.values());
        if speeds.clone().any(|s| !s.is_finite() || *s < 0.0) {
            return Err("a speed is below 0".into());
        }
        if self.roads.values().all(|s| *s == 0.0) {
            return Err("every road speed is 0".into());
        }
        for (name, value) in [
            ("wet", self.wet),
            ("uphill", self.uphill),
            ("downhill", self.downhill),
            ("easy_downhill_percent", self.easy_downhill_percent),
            ("ditch", self.ditch),
            ("stream", self.stream),
            ("ford", self.ford),
        ] {
            if !value.is_finite() || value < 0.0 {
                return Err(format!("{name} is below 0"));
            }
        }
        if self.max_grade_percent.is_nan() || self.max_grade_percent <= 0.0 {
            return Err("max_grade_percent must be above 0".into());
        }
        for kind in BARRIER_KINDS {
            let blocked = self.blocked_by.contains(&kind);
            match (blocked, self.barriers.get(&kind)) {
                (true, Some(_)) => {
                    return Err(format!("{} is in both blocked_by and barriers", key(&kind)));
                }
                (false, None) => {
                    return Err(format!(
                        "{} is in neither blocked_by nor barriers",
                        key(&kind)
                    ));
                }
                (false, Some(s)) if !s.is_finite() || *s < 0.0 => {
                    return Err(format!("barriers gives {} below 0 seconds", key(&kind)));
                }
                _ => {}
            }
        }
        Ok(())
    }
}

/// Seconds per metre at a speed in km/h, or `None` at 0.
fn pace(kmh: f64) -> Option<f64> {
    (kmh > 0.0).then(|| S_PER_M_AT_1_KMH / kmh)
}

/// A value's name in the stats file, such as `tree_row`.
fn key<T: Serialize>(value: &T) -> String {
    toml::Value::try_from(value)
        .ok()
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_else(|| "?".into())
}

/// S5: how many times as long moving takes in a condition, and S7: how
/// far units see in it.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Weather {
    pub roads: f64,
    pub off_road: f64,
    /// Sight reaches this share of its clear-weather distance.
    pub sight: f64,
}

impl Weather {
    /// Clear weather: no change.
    pub const CLEAR: Weather = Weather {
        roads: 1.0,
        off_road: 1.0,
        sight: 1.0,
    };

    /// Two conditions together: on roads and off them, only the larger
    /// slowing applies, and only the shorter sight.
    pub fn worst(self, other: Weather) -> Weather {
        Weather {
            roads: self.roads.max(other.roads),
            off_road: self.off_road.max(other.off_road),
            sight: self.sight.min(other.sight),
        }
    }

    /// Checks that it only slows units and shortens sight. `what` names
    /// it, such as `weather`.
    fn check(&self, what: &str) -> std::result::Result<(), String> {
        if !(self.roads >= 1.0
            && self.off_road >= 1.0
            && self.roads.is_finite()
            && self.off_road.is_finite())
        {
            return Err(format!(
                "{what} can only slow units, so roads and off_road must be at least 1"
            ));
        }
        if !(self.sight.is_finite() && self.sight > 0.0 && self.sight <= 1.0) {
            return Err(format!(
                "{what} can only shorten sight, so sight must be above 0 and at most 1"
            ));
        }
        Ok(())
    }
}

/// What a target stands in, as far as being seen goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Hiding {
    /// Fields, roads, water and anything else without trees or
    /// buildings.
    Open,
    /// Woods, orchards and scrub.
    Trees,
    /// Buildings, and the yards and gardens between them.
    Built,
}

impl Hiding {
    pub const ALL: [Hiding; 3] = [Hiding::Open, Hiding::Trees, Hiding::Built];

    /// The kind of hiding a cell's cover gives.
    pub fn of(cover: Cover) -> Hiding {
        match cover {
            Cover::Woods | Cover::Orchard | Cover::Scrub => Hiding::Trees,
            Cover::Building | Cover::Built => Hiding::Built,
            _ => Hiding::Open,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Hiding::Open => "in the open",
            Hiding::Trees => "among trees",
            Hiding::Built => "among buildings",
        }
    }
}

/// S7: what hides a target, and how sure a sighting is.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SightRules {
    /// A target in each kind of ground is seen only within this share of
    /// the distance.
    pub cover: BTreeMap<Hiding, f64>,
    /// A target that is not moving is seen only within this share.
    pub still: f64,
    /// A sighting within this share of the distance is confirmed, and
    /// within `reported` reported; beyond it, only suspected.
    pub confirmed: f64,
    pub reported: f64,
    /// A side gets a new report of an enemy it keeps in view once the
    /// enemy has moved this far, in metres, since the last report.
    pub report_moved_m: f64,
}

impl SightRules {
    /// The share of the distance a target in this kind of ground is seen
    /// within.
    pub fn cover(&self, hiding: Hiding) -> f64 {
        self.cover.get(&hiding).copied().unwrap_or(1.0)
    }

    fn check(&self) -> std::result::Result<(), String> {
        let share = |v: f64| v.is_finite() && v > 0.0 && v <= 1.0;
        for hiding in Hiding::ALL {
            match self.cover.get(&hiding) {
                None => return Err(format!("cover has no share for {}", key(&hiding))),
                Some(v) if !share(*v) => {
                    return Err(format!(
                        "cover gives {} a share outside 0 to 1",
                        key(&hiding)
                    ));
                }
                Some(_) => {}
            }
        }
        if !share(self.still) {
            return Err("still must be above 0 and at most 1".into());
        }
        if !(share(self.confirmed) && share(self.reported) && self.confirmed < self.reported) {
            return Err(
                "confirmed and reported must be shares from 0 to 1, confirmed the smaller".into(),
            );
        }
        if !(self.report_moved_m.is_finite() && self.report_moved_m > 0.0) {
            return Err("report_moved_m must be above 0".into());
        }
        Ok(())
    }
}

/// S9: contact on the map.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContactRules {
    /// J6: how far a unit falls back when it gives ground or withdraws,
    /// in metres. A move paused by a contact closes instead of resuming
    /// when the rest of its route passes this close to an enemy its side
    /// knows of, or to an enemy unit it fought, unless the unit was
    /// attacking.
    pub fall_back_m: f64,
    /// How long, in seconds, a contact goes on with no two of its units
    /// on opposite sides engaged before it ends. A moment out of sight,
    /// such as a unit falling back past a house, does not end the fight.
    pub ends_after_s: f64,
}

/// S10: objectives and protected sites on the map.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ControlRules {
    /// A unit that can hold ground takes or holds an objective within
    /// this distance of it, in metres.
    pub hold_m: f64,
    /// An exchange in which a unit stands within this distance of a
    /// protected site counts as fire on that site, in metres.
    pub protected_m: f64,
}

/// S12: how closely a unit watches, by what it does where it stands.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WatchRules {
    /// A unit that observes sees this many times as far as one that
    /// holds.
    pub observing: f64,
    /// A unit that reorganizes sees this share of the distance one that
    /// holds sees.
    pub reorganizing: f64,
}

impl WatchRules {
    /// How many times as far as a holding unit a unit in this posture
    /// sees.
    pub fn factor(&self, posture: Posture) -> f64 {
        match posture {
            Posture::Observing => self.observing,
            Posture::Reorganizing => self.reorganizing,
            _ => 1.0,
        }
    }

    fn check(&self) -> std::result::Result<(), String> {
        if !(self.observing.is_finite() && self.observing >= 1.0) {
            return Err(
                "observing must be at least 1: watching closely never shortens sight".into(),
            );
        }
        if !(self.reorganizing.is_finite() && self.reorganizing > 0.0 && self.reorganizing <= 1.0) {
            return Err("reorganizing must be above 0 and at most 1".into());
        }
        Ok(())
    }
}

/// S13: recovery out of contact, in whole minutes a step.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecoveryRules {
    /// A step of readiness, for a unit that holds.
    pub holding_minutes: u32,
    /// A step of readiness, for a unit that reorganizes.
    pub reorganizing_minutes: u32,
    /// A step of strength, for a steady unit that reorganizes.
    pub strength_minutes: u32,
}

impl RecoveryRules {
    fn check(&self) -> std::result::Result<(), String> {
        for (name, value) in [
            ("holding_minutes", self.holding_minutes),
            ("reorganizing_minutes", self.reorganizing_minutes),
            ("strength_minutes", self.strength_minutes),
        ] {
            if value == 0 {
                return Err(format!("{name} must be above 0"));
            }
        }
        Ok(())
    }
}

/// S6: a type of unit.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UnitType {
    /// Its key in the file, such as `infantry`.
    #[serde(skip)]
    pub id: String,
    /// What it is, such as `infantry platoon on foot`.
    pub name: String,
    pub moves: Moves,
    /// The water it can cross away from bridges and fords.
    #[serde(default)]
    pub water: Water,
    /// Its speed on the water, in km/h: a boat's speed, or a land unit's
    /// when it crosses water.
    #[serde(default)]
    pub water_kmh: Option<f64>,
    /// For a land unit that crosses water: minutes each time it goes into
    /// the water.
    #[serde(default)]
    pub into_water_minutes: Option<f64>,
    /// The width of ground it covers, in metres.
    pub footprint_m: f64,
    /// S7: how far it sees an enemy vehicle platoon moving in the open,
    /// in clear weather, in metres.
    pub sight_m: f64,
    /// S7: how high its eyes are above the ground, in metres.
    pub eye_m: f64,
    /// S7: how tall it stands: the height above the ground an enemy must
    /// see to see it, in metres.
    pub height_m: f64,
    /// S7: how big a target it makes, beside a vehicle platoon's 1.
    pub size: f64,
    /// S8: how far its weapons reach, in metres. 0 for a unit with no
    /// weapons to fight with.
    pub weapon_m: f64,
    /// S10: whether it is an infantry presence that can take and hold an
    /// objective.
    #[serde(default)]
    pub holds_ground: bool,
}

impl UnitType {
    /// Whether it has weapons to fight with.
    pub fn is_armed(&self) -> bool {
        self.weapon_m > 0.0
    }

    /// Seconds per metre on the water, if it moves on water at all.
    pub fn water_pace(&self) -> Option<f64> {
        self.water_kmh.and_then(pace)
    }

    /// Seconds it takes to go into the water.
    pub fn into_water_s(&self) -> f64 {
        self.into_water_minutes.unwrap_or(0.0) * 60.0
    }

    fn check(&self) -> std::result::Result<(), String> {
        let positive = |v: Option<f64>| v.is_some_and(|v| v.is_finite() && v > 0.0);
        match (self.moves, self.water) {
            (Moves::Boat, Water::None) => {
                if !positive(self.water_kmh) {
                    return Err("a boat needs a water_kmh above 0".into());
                }
                if self.into_water_minutes.is_some() {
                    return Err(
                        "a boat is always in the water: leave out into_water_minutes".into(),
                    );
                }
            }
            (Moves::Boat, _) => {
                return Err("a boat moves only on water: leave out water".into());
            }
            (_, Water::None) => {
                if self.water_kmh.is_some() || self.into_water_minutes.is_some() {
                    return Err(
                        "water_kmh and into_water_minutes need water = \"rivers\" or \"rivers_and_lakes\""
                            .into(),
                    );
                }
            }
            (_, _) => {
                if !positive(self.water_kmh) {
                    return Err("a unit that crosses water needs a water_kmh above 0".into());
                }
                if self
                    .into_water_minutes
                    .is_some_and(|m| !m.is_finite() || m < 0.0)
                {
                    return Err("into_water_minutes is below 0".into());
                }
            }
        }
        if !(self.footprint_m.is_finite() && self.footprint_m > 0.0) {
            return Err("footprint_m must be above 0".into());
        }
        for (name, value) in [
            ("sight_m", self.sight_m),
            ("height_m", self.height_m),
            ("size", self.size),
        ] {
            if !(value.is_finite() && value > 0.0) {
                return Err(format!("{name} must be above 0"));
            }
        }
        for (name, value) in [("eye_m", self.eye_m), ("weapon_m", self.weapon_m)] {
            if !(value.is_finite() && value >= 0.0) {
                return Err(format!("{name} is below 0"));
            }
        }
        Ok(())
    }
}

/// The whole stats file.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stats {
    pub moving: BTreeMap<Way, Moving>,
    pub weather: BTreeMap<ConditionKind, Weather>,
    /// S11: the dark, as weather: twilight and night.
    pub light: BTreeMap<Light, Weather>,
    pub sight: SightRules,
    pub contact: ContactRules,
    pub control: ControlRules,
    pub watch: WatchRules,
    pub recovery: RecoveryRules,
    pub types: BTreeMap<String, UnitType>,
}

impl Stats {
    /// Reads and checks a stats file.
    pub fn load(path: &Path) -> Result<Stats> {
        let mut stats: Stats = parse_toml(&read_file(path)?, path)?;
        stats
            .finish()
            .map_err(|e| Error::new(format!("{}: {e}", path.display())))?;
        Ok(stats)
    }

    /// Reads and checks stats from text.
    pub fn parse(text: &str) -> Result<Stats> {
        let mut stats: Stats = toml::from_str(text).map_err(|e| Error::new(e.to_string()))?;
        stats.finish().map_err(Error::new)?;
        Ok(stats)
    }

    fn finish(&mut self) -> std::result::Result<(), String> {
        for way in Way::ALL {
            let moving = self
                .moving
                .get(&way)
                .ok_or_else(|| format!("there is no [moving.{}] table", way.label()))?;
            moving
                .check(way)
                .map_err(|e| format!("[moving.{}]: {e}", way.label()))?;
        }
        for kind in ConditionKind::ALL {
            let w = self
                .weather
                .get(&kind)
                .ok_or_else(|| format!("there is no [weather.{}] table", key(&kind)))?;
            w.check("weather")
                .map_err(|e| format!("[weather.{}]: {e}", key(&kind)))?;
        }
        if self.light.contains_key(&Light::Day) {
            return Err("[light.day]: daylight is clear weather; leave the table out".into());
        }
        for light in [Light::Twilight, Light::Night] {
            let w = self
                .light
                .get(&light)
                .ok_or_else(|| format!("there is no [light.{}] table", light.label()))?;
            w.check("the dark")
                .map_err(|e| format!("[light.{}]: {e}", light.label()))?;
        }
        self.sight.check().map_err(|e| format!("[sight]: {e}"))?;
        if !(self.contact.fall_back_m.is_finite() && self.contact.fall_back_m > 0.0) {
            return Err("[contact]: fall_back_m must be above 0".into());
        }
        if !(self.contact.ends_after_s.is_finite() && self.contact.ends_after_s >= 0.0) {
            return Err("[contact]: ends_after_s must be 0 or more".into());
        }
        for (name, value) in [
            ("hold_m", self.control.hold_m),
            ("protected_m", self.control.protected_m),
        ] {
            if !(value.is_finite() && value > 0.0) {
                return Err(format!("[control]: {name} must be above 0"));
            }
        }
        self.watch.check().map_err(|e| format!("[watch]: {e}"))?;
        self.recovery
            .check()
            .map_err(|e| format!("[recovery]: {e}"))?;
        if self.types.is_empty() {
            return Err("there are no unit types".into());
        }
        for (id, t) in &mut self.types {
            t.id = id.clone();
            t.check().map_err(|e| format!("[types.{id}]: {e}"))?;
        }
        Ok(())
    }

    /// The stats for a way of moving.
    pub fn moving(&self, way: Way) -> &Moving {
        &self.moving[&way]
    }

    /// A unit type by its key.
    pub fn unit_type(&self, id: &str) -> Option<&UnitType> {
        self.types.get(id)
    }

    /// The weather's effect: the largest of the conditions given, or
    /// clear weather if none.
    pub fn weather_of(&self, conditions: impl IntoIterator<Item = ConditionKind>) -> Weather {
        conditions
            .into_iter()
            .filter_map(|c| self.weather.get(&c).copied())
            .fold(Weather::CLEAR, Weather::worst)
    }

    /// The dark's effect on moving and sight, as weather: clear weather
    /// by day.
    pub fn light_weather(&self, light: Light) -> Weather {
        self.light.get(&light).copied().unwrap_or(Weather::CLEAR)
    }

    /// A unit type's fastest speed anywhere, in km/h.
    pub fn top_kmh(&self, unit: &UnitType) -> f64 {
        let land = unit.moves.way().map_or(0.0, |w| self.moving(w).top_kmh());
        land.max(unit.water_kmh.unwrap_or(0.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::data_dir;

    pub(crate) fn stats() -> Stats {
        Stats::load(&data_dir().join("rules/stats.toml")).expect("data/rules/stats.toml loads")
    }

    #[test]
    fn the_stats_file_loads() {
        let s = stats();
        assert_eq!(s.types["infantry"].moves, Moves::Foot);
        assert_eq!(s.types["infantry"].id, "infantry");
        let foot = s.moving(Way::Foot);
        // 4 km/h on a road is 0.9 seconds a metre.
        assert_eq!(foot.road_pace(RoadKind::Local), Some(0.9));
        assert_eq!(s.moving(Way::Wheeled).road_pace(RoadKind::Path), None);
        assert_eq!(
            s.moving(Way::Wheeled).ground_pace(Cover::Woods, false),
            None
        );
        assert_eq!(foot.ground_pace(Cover::Open, true), Some(2.4));
        assert_eq!(
            s.moving(Way::Wheeled).barrier_seconds(BarrierKind::Hedge),
            None
        );
        assert_eq!(foot.barrier_seconds(BarrierKind::Hedge), Some(30.0));
        assert_eq!(s.top_kmh(&s.types["tank"]), 40.0);
        assert_eq!(s.top_kmh(&s.types["patrol-boat"]), 20.0);
        // Infantry and its carriers hold ground; tanks and trucks don't.
        assert!(s.types["infantry"].holds_ground);
        assert!(s.types["tracked-carrier"].holds_ground);
        assert!(!s.types["tank"].holds_ground);
        assert!(!s.types["truck"].holds_ground);
    }

    #[test]
    fn slope_slows_and_stops() {
        let s = stats();
        let foot = s.moving(Way::Foot);
        assert_eq!(foot.slope_factor(0.0), Some(1.0));
        assert!((foot.slope_factor(10.0).unwrap() - 1.4).abs() < 1e-9);
        assert_eq!(foot.slope_factor(-10.0), Some(1.0), "an easy descent");
        assert!((foot.slope_factor(-20.0).unwrap() - 1.2).abs() < 1e-9);
        assert_eq!(s.moving(Way::Wheeled).slope_factor(45.0), None);
    }

    #[test]
    fn only_the_worst_weather_counts() {
        let s = stats();
        assert_eq!(s.weather_of([]), Weather::CLEAR);
        let both = s.weather_of([ConditionKind::HeavyRain, ConditionKind::PoorVisibility]);
        assert_eq!(both, s.weather[&ConditionKind::PoorVisibility]);
    }

    #[test]
    fn the_dark_slows_units_and_shortens_sight() {
        let s = stats();
        assert_eq!(s.light_weather(Light::Day), Weather::CLEAR);
        let (twilight, night) = (
            s.light_weather(Light::Twilight),
            s.light_weather(Light::Night),
        );
        assert!(night.sight < twilight.sight && twilight.sight < 1.0);
        assert!(night.off_road > twilight.off_road && twilight.off_road >= 1.0);
        assert!(night.roads >= twilight.roads);
        // At night in the rain, the worse of each counts.
        let rain = s.weather[&ConditionKind::HeavyRain];
        let both = night.worst(rain);
        assert_eq!(both.sight, night.sight.min(rain.sight));
        assert_eq!(both.off_road, night.off_road.max(rain.off_road));
    }

    #[test]
    fn mistakes_in_the_file_say_where() {
        let text = std::fs::read_to_string(data_dir().join("rules/stats.toml"))
            .unwrap()
            .replace("\r\n", "\n");
        let bad = text.replace(
            "roads = { trunk = 60, main = 50,",
            "roads = { path = 5, trunk = 60, main = 50,",
        );
        let e = Stats::parse(&bad).unwrap_err().to_string();
        assert!(
            e.contains("[moving.wheeled]") && e.contains("on foot only"),
            "{e}"
        );
        let bad = text.replace("blocked_by = [\"wall\"]", "blocked_by = []");
        let e = Stats::parse(&bad).unwrap_err().to_string();
        assert!(e.contains("wall is in neither"), "{e}");
        let bad = text.replace(
            "moves = \"boat\"\nwater_kmh = 20.0",
            "moves = \"boat\"\nwater = \"rivers\"\nwater_kmh = 20.0",
        );
        let e = Stats::parse(&bad).unwrap_err().to_string();
        assert!(e.contains("[types.patrol-boat]"), "{e}");
        let bad = text.replace(
            "off_road = 1.3\nsight = 0.5\n",
            "off_road = 0.8\nsight = 0.5\n",
        );
        let e = Stats::parse(&bad).unwrap_err().to_string();
        assert!(e.contains("only slow"), "{e}");
        let bad = text.replace("sight = 0.5\n", "sight = 1.5\n");
        let e = Stats::parse(&bad).unwrap_err().to_string();
        assert!(
            e.contains("[weather.heavy_rain]") && e.contains("only shorten sight"),
            "{e}"
        );
        let bad = text.replace("[light.night]", "[light.day]");
        let e = Stats::parse(&bad).unwrap_err().to_string();
        assert!(e.contains("[light.day]: daylight is clear weather"), "{e}");
        let bad = text.replace("[light.night]\nroads = 1.2", "[light.night]\nroads = 0.9");
        let e = Stats::parse(&bad).unwrap_err().to_string();
        assert!(
            e.contains("[light.night]: the dark can only slow units"),
            "{e}"
        );
        let bad = text.replace("[light.twilight]", "[light.dusk]");
        let e = Stats::parse(&bad).unwrap_err().to_string();
        assert!(e.contains("dusk"), "{e}");
        let bad = text.replace("still = 0.5", "still = 0");
        let e = Stats::parse(&bad).unwrap_err().to_string();
        assert!(e.contains("still must be above 0"), "{e}");
        let bad = text.replace("fall_back_m = 500", "fall_back_m = 0");
        let e = Stats::parse(&bad).unwrap_err().to_string();
        assert!(e.contains("fall_back_m must be above 0"), "{e}");
        let bad = text.replace("ends_after_s = 60", "ends_after_s = -1");
        let e = Stats::parse(&bad).unwrap_err().to_string();
        assert!(e.contains("ends_after_s must be 0 or more"), "{e}");
        let bad = text.replace("hold_m = 100", "hold_m = -1");
        let e = Stats::parse(&bad).unwrap_err().to_string();
        assert!(e.contains("[control]: hold_m must be above 0"), "{e}");
        let bad = text.replace("observing = 1.5", "observing = 0.9");
        let e = Stats::parse(&bad).unwrap_err().to_string();
        assert!(e.contains("[watch]: observing must be at least 1"), "{e}");
        let bad = text.replace("reorganizing = 0.5", "reorganizing = 0");
        let e = Stats::parse(&bad).unwrap_err().to_string();
        assert!(e.contains("[watch]: reorganizing must be above 0"), "{e}");
        let bad = text.replace("strength_minutes = 120", "strength_minutes = 0");
        let e = Stats::parse(&bad).unwrap_err().to_string();
        assert!(
            e.contains("[recovery]: strength_minutes must be above 0"),
            "{e}"
        );
        let bad = text.replace("holding_minutes = 60", "holding_minutes = 1.5");
        let e = Stats::parse(&bad).unwrap_err().to_string();
        assert!(e.contains("holding_minutes"), "{e}");
    }

    #[test]
    fn watching_and_recovery_are_read() {
        let s = stats();
        assert_eq!(s.watch.factor(Posture::Observing), 1.5);
        assert_eq!(s.watch.factor(Posture::Reorganizing), 0.5);
        assert_eq!(s.watch.factor(Posture::Holding), 1.0);
        assert_eq!(s.watch.factor(Posture::Attacking), 1.0);
        assert_eq!(s.recovery.holding_minutes, 60);
        assert_eq!(s.recovery.reorganizing_minutes, 30);
        assert_eq!(s.recovery.strength_minutes, 120);
    }
}
