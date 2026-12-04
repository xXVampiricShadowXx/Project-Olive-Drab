// SPDX-License-Identifier: AGPL-3.0-or-later
//! Questions about the ground: what is at a point ([`Terrain::here`]),
//! what lies on the straight line between two points
//! ([`Terrain::between`]), and whether one point can see the other
//! ([`Terrain::sight`]).
//!
//! The answers are facts read off the map, with no rules in them. How long
//! a unit takes to cross 300 m of woods, or whether a glimpse through a
//! hedge counts as seeing, is for the rules to decide from these facts.
//!
//! The rasters hold one value for each 5 m cell. A point's cover, and the
//! height of what stands on it, are its cell's; the ground's height at an
//! end of a question is interpolated between the nearest cells' middles.
//! Directions are grid bearings: degrees clockwise from grid north, the
//! direction of the map's north-south grid lines. Around Sejny grid north
//! lies about 2 degrees east of true north.

use crate::{
    Barrier, BarrierKind, Building, Cover, Crossing, DM_PER_M, Frame, HeightFrom, Landmark, Place,
    Point, PowerLine, Road, Site, Surface, Terrain, Tier, WET, Water, Watercourse,
};

/// The earth's mean radius, in metres.
pub const EARTH_RADIUS_M: f64 = 6_371_000.0;

/// How strongly the air bends a line of sight back toward the ground: the
/// coefficient surveyors use over land by day. It makes the earth look
/// flatter than it is.
pub const REFRACTION: f64 = 0.13;

/// The radius of the earth as a line of sight sees it, bent by the air.
const SIGHT_RADIUS_M: f64 = EARTH_RADIUS_M / (1.0 - REFRACTION);

/// A standing person's eye height above the ground, in metres: the usual
/// height for both ends of a line of sight.
pub const EYE_M: f64 = 1.7;

/// How far [`Terrain::here`] looks for roads, water, barriers and other
/// features around a point, in metres.
pub const NEAR_M: f64 = 25.0;

/// How far [`Terrain::here`] looks for objectives and protected sites, in
/// metres.
pub const SITES_NEAR_M: f64 = 250.0;

/// At most this many features and sites in an answer of
/// [`Terrain::here`].
const MAX_NEAR: usize = 10;
const MAX_SITES: usize = 5;

/// Ground that slopes less than this, in percent, counts as flat.
const FLAT_PCT: f64 = 0.5;

/// A crossing drawn as a single point counts as on a line that passes
/// this close to it, in metres.
const POINT_CROSSING_M: f64 = 10.0;

/// Straight-line distance between two points, in metres.
pub fn distance_m(a: Point, b: Point) -> f64 {
    dist(metres(a), metres(b))
}

/// The grid bearing from one point to another, in degrees from 0 up to
/// 360.
pub fn bearing_deg(from: Point, to: Point) -> f64 {
    bearing_between(metres(from), metres(to))
}

/// A bearing in NATO mils, 6400 to the circle.
pub fn mils(degrees: f64) -> u32 {
    ((degrees.rem_euclid(360.0) / 360.0 * 6400.0).round() as u32) % 6400
}

/// The nearest of the eight compass points to a bearing, such as `NE`.
pub fn compass(degrees: f64) -> &'static str {
    const POINTS: [&str; 8] = ["N", "NE", "E", "SE", "S", "SW", "W", "NW"];
    POINTS[((degrees.rem_euclid(360.0) / 45.0).round() as usize) % 8]
}

/// Something drawn on the map.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Thing<'t> {
    Building(&'t Building),
    Road(&'t Road),
    Watercourse(&'t Watercourse),
    Crossing(&'t Crossing),
    Barrier(&'t Barrier),
    PowerLine(&'t PowerLine),
    Landmark(&'t Landmark),
    Place(&'t Place),
    Water(&'t Water),
    Site(&'t Site),
}

impl Thing<'_> {
    /// A short description for reports, such as
    /// `local road "Łąkowa", paved` or `Sejny (town)`.
    pub fn describe(&self) -> String {
        match *self {
            Thing::Building(b) => {
                let mut notes = Vec::new();
                if let Some(n) = b.storeys {
                    notes.push(format!("{n} storey{}", if n == 1 { "" } else { "s" }));
                }
                let how = match b.height_from {
                    HeightFrom::Surface => "measured",
                    HeightFrom::Storeys => "from its storeys",
                };
                notes.push(format!("{} high ({how})", metres_dm(b.height_dm)));
                phrase(b.usage.label(), b.name.as_deref(), &notes)
            }
            Thing::Road(r) => {
                let kind = match &r.number {
                    Some(n) => format!("{} {}", r.kind.label(), n.replace(';', "/")),
                    None => r.kind.label().to_string(),
                };
                let mut notes = Vec::new();
                if r.surface != Surface::Unknown {
                    notes.push(r.surface.label().to_string());
                }
                if let Some(w) = r.width_dm {
                    notes.push(format!("{} wide", metres_dm(w)));
                }
                if r.bridge {
                    notes.push("on a bridge".into());
                }
                phrase(&kind, r.name.as_deref(), &notes)
            }
            Thing::Watercourse(w) => {
                let mut notes = Vec::new();
                if let Some(width) = w.width_dm {
                    notes.push(format!("{} wide", metres_dm(width)));
                }
                if w.underground {
                    notes.push("underground".into());
                }
                phrase(w.kind.label(), w.name.as_deref(), &notes)
            }
            Thing::Crossing(c) => {
                let mut notes = Vec::new();
                if let Some(t) = c.capacity_t {
                    notes.push(format!("carries {t} t"));
                }
                if let Some(w) = c.width_dm {
                    notes.push(format!("{} wide", metres_dm(w)));
                }
                phrase(c.kind.label(), c.name.as_deref(), &notes)
            }
            Thing::Barrier(b) => {
                let notes: Vec<String> = b
                    .height_dm
                    .map(|h| {
                        let way = if b.kind == BarrierKind::Cutting {
                            "deep"
                        } else {
                            "high"
                        };
                        format!("{} {way}", metres_dm(h))
                    })
                    .into_iter()
                    .collect();
                phrase(b.kind.label(), None, &notes)
            }
            Thing::PowerLine(l) => l.voltage.label().to_string(),
            Thing::Landmark(l) => {
                let notes: Vec<String> = l
                    .height_dm
                    .map(|h| format!("{} high", metres_dm(h)))
                    .into_iter()
                    .collect();
                phrase(l.kind.label(), l.name.as_deref(), &notes)
            }
            Thing::Place(p) => format!("{} ({})", p.name, p.kind.label()),
            Thing::Water(w) => format!("{} ({})", w.name, w.kind.label()),
            Thing::Site(s) => {
                let tier = match s.tier {
                    Tier::Protected => "protected site".to_string(),
                    tier => format!("{} objective", tier.label()),
                };
                format!("{} ({}), {tier}", s.name, s.kind)
            }
        }
    }
}

/// `kind "name", note, note`.
fn phrase(kind: &str, name: Option<&str>, notes: &[String]) -> String {
    let mut text = kind.to_string();
    if let Some(name) = name {
        text.push_str(&format!(" \"{name}\""));
    }
    for note in notes {
        text.push_str(", ");
        text.push_str(note);
    }
    text
}

/// Decimetres as metres for reports: `8.4 m`.
fn metres_dm(dm: u16) -> String {
    format!("{:.1} m", f64::from(dm) / f64::from(DM_PER_M))
}

/// A thing near a point: how far away its nearest part is, and in which
/// direction.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Near<'t> {
    pub thing: Thing<'t>,
    pub distance_m: f64,
    /// The grid bearing from the point to the thing's nearest part.
    pub bearing_deg: f64,
}

/// What is at one point of the map: the answer of [`Terrain::here`].
#[derive(Clone, Debug, PartialEq)]
pub struct Here<'t> {
    pub point: Point,
    /// The ground's height above sea level, in metres, interpolated
    /// between cells.
    pub ground_m: f64,
    /// How high trees, a roof or anything else stands above the ground in
    /// the point's cell, in metres: 0 where nothing does.
    pub surface_m: f64,
    pub cover: Cover,
    /// True on marshy ground or in reeds.
    pub wet: bool,
    /// How steeply the ground slopes, in percent: metres of climb for
    /// every 100 m across.
    pub slope_pct: f64,
    /// The grid bearing the ground falls toward, or `None` where it is
    /// flat.
    pub downhill_deg: Option<f64>,
    /// The building the point is in.
    pub building: Option<&'t Building>,
    /// The named lake or river the point is in.
    pub water: Option<&'t Water>,
    /// Roads, watercourses, crossings, barriers, power lines and landmarks
    /// within [`NEAR_M`], and the nearest building that close when the
    /// point is in none: nearest first.
    pub near: Vec<Near<'t>>,
    /// Objectives and protected sites within [`SITES_NEAR_M`], nearest
    /// first, or the nearest one when none is that close.
    pub sites: Vec<Near<'t>>,
    /// The nearest named town, village or part of one.
    pub place: Option<Near<'t>>,
}

/// The ground under a straight line between two points: the answer of
/// [`Terrain::profile`].
#[derive(Clone, Debug, PartialEq)]
pub struct Profile {
    pub from: Point,
    pub to: Point,
    pub length_m: f64,
    /// One sample for each raster cell the line passes through, in order
    /// from `from`.
    pub samples: Vec<Sample>,
    /// The ground's height at each end, in metres, interpolated between
    /// cells.
    pub from_ground_m: f64,
    pub to_ground_m: f64,
    /// How far from each end nothing blocks a line of sight, in metres:
    /// see [`Profile::sight`].
    clear_start_m: f64,
    clear_end_m: f64,
}

/// The line's piece in one raster cell.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sample {
    /// The cell, as (column, row) of the rasters.
    pub column: usize,
    pub row: usize,
    /// Where the line enters and leaves the cell, and the middle of its
    /// piece there, in metres from the start.
    pub enter_m: f64,
    pub leave_m: f64,
    pub along_m: f64,
    /// The middle of the piece.
    pub point: Point,
    pub ground_m: f64,
    pub surface_m: f64,
    pub cover: Cover,
    pub wet: bool,
}

/// A run of the same cover along a line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stretch {
    pub from_m: f64,
    pub to_m: f64,
    pub cover: Cover,
    pub wet: bool,
}

/// Something a line crosses or enters, and where.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Crossed<'t> {
    /// Metres from the start of the line.
    pub along_m: f64,
    pub point: Point,
    pub thing: Thing<'t>,
}

/// What lies on the straight line between two points: the answer of
/// [`Terrain::between`].
#[derive(Clone, Debug, PartialEq)]
pub struct Between<'t> {
    pub profile: Profile,
    /// The grid bearing from the first point to the second.
    pub bearing_deg: f64,
    /// Runs of the same cover along the line, in order.
    pub stretches: Vec<Stretch>,
    /// The roads, watercourses, crossings, barriers and power lines the
    /// line crosses, and the buildings and named waters it enters, in
    /// order along it.
    pub crossed: Vec<Crossed<'t>>,
}

/// What stands in a line of sight.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Obstacle {
    /// The ground itself: a hill, a ridge or the earth's curve.
    Ground,
    /// Woods, an orchard or scrub.
    Trees,
    Building,
    /// Something standing on other ground: a lone tree, a hedge, a shed
    /// or a tall crop.
    Other,
}

impl Obstacle {
    /// What stands on ground of this cover, where anything does.
    pub fn of(cover: Cover) -> Obstacle {
        match cover {
            Cover::Woods | Cover::Orchard | Cover::Scrub => Obstacle::Trees,
            Cover::Building => Obstacle::Building,
            _ => Obstacle::Other,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Obstacle::Ground => "the ground",
            Obstacle::Trees => "trees",
            Obstacle::Building => "a building",
            Obstacle::Other => "trees or structures",
        }
    }
}

/// A run of the line where one kind of obstacle rises into it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Obstruction {
    pub what: Obstacle,
    /// Where the run starts and ends, in metres from the eye.
    pub from_m: f64,
    pub to_m: f64,
    /// Where the obstacle rises highest above the line, and by how many
    /// metres.
    pub top: Point,
    pub top_m: f64,
    pub above_m: f64,
}

/// What limits how low the eye sees at the far end: the crest, roof or
/// treetop that the lowest line of sight just grazes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mask {
    pub what: Obstacle,
    pub point: Point,
    /// Metres from the eye.
    pub along_m: f64,
}

/// Whether the first point of a line can see the second: the answer of
/// [`Terrain::sight`].
#[derive(Clone, Debug, PartialEq)]
pub struct Sight {
    /// The eye's height above the ground at the first point, in metres.
    pub eye_m: f64,
    /// The height above the ground the eye looks at, at the second point.
    pub target_m: f64,
    /// Every run where the ground or something on it rises into the line,
    /// in order from the eye. Empty when the view is clear.
    pub blocked: Vec<Obstruction>,
    /// The lowest height above the ground at the far end that the eye
    /// sees, in metres, and what limits it. Below zero, the eye sees the
    /// ground there with that much to spare. The view is clear when this
    /// is no higher than the target. `None` when nothing lies between the
    /// two ends' cells.
    pub lowest_seen_m: Option<f64>,
    pub mask: Option<Mask>,
}

impl Sight {
    pub fn is_clear(&self) -> bool {
        self.blocked.is_empty()
    }
}

impl Terrain {
    /// What is at a point. `None` if the point is off the map.
    pub fn here(&self, p: Point) -> Option<Here<'_>> {
        let f = self.frame();
        let (column, row) = f.cell(p)?;
        let code = self.cover.get(column, row);
        let cover = Cover::from_code(code)?;
        let (slope_pct, downhill_deg) = self.slope(column, row);
        let at = metres(p);
        let building = self.building_at(p);
        let water = if cover.is_water() {
            self.water_at(p)
        } else {
            None
        };

        let features = &self.features;
        let landmarks = features
            .landmarks
            .iter()
            .map(|l| (Thing::Landmark(l), std::slice::from_ref(&l.at)));
        let mut near: Vec<Near<'_>> = self
            .lines()
            .chain(landmarks)
            .filter_map(|(thing, line)| {
                let (q, d) = nearest_on_line(at, line.iter().copied())?;
                (d <= NEAR_M).then(|| Near {
                    thing,
                    distance_m: d,
                    bearing_deg: bearing_between(at, q),
                })
            })
            .collect();
        if building.is_none()
            && let Some((b, q, d)) = self.nearest_building(at, NEAR_M)
        {
            near.push(Near {
                thing: Thing::Building(b),
                distance_m: d,
                bearing_deg: bearing_between(at, q),
            });
        }
        by_distance(&mut near);
        near.truncate(MAX_NEAR);

        let mut sites: Vec<Near<'_>> = self
            .sites
            .iter()
            .filter_map(|s| {
                let q = metres(f.point_of(&s.grid_ref).ok()?);
                Some(Near {
                    thing: Thing::Site(s),
                    distance_m: dist(at, q),
                    bearing_deg: bearing_between(at, q),
                })
            })
            .collect();
        by_distance(&mut sites);
        let close = sites
            .iter()
            .take_while(|n| n.distance_m <= SITES_NEAR_M)
            .count();
        sites.truncate(close.clamp(1, MAX_SITES));

        let place = features
            .places
            .iter()
            .map(|p| {
                let q = metres(p.at);
                Near {
                    thing: Thing::Place(p),
                    distance_m: dist(at, q),
                    bearing_deg: bearing_between(at, q),
                }
            })
            .min_by(|a, b| a.distance_m.total_cmp(&b.distance_m));

        Some(Here {
            point: p,
            ground_m: self.interpolated_ground_m(p)?,
            surface_m: metres_of(self.surface.get(column, row)),
            cover,
            wet: code & WET != 0,
            slope_pct,
            downhill_deg,
            building,
            water,
            near,
            sites,
            place,
        })
    }

    /// The building a point is in. The cover raster draws a cell as a
    /// building when the cell's middle lies in one, so a point in such a
    /// cell but just outside the footprint counts as in it too.
    pub fn building_at(&self, p: Point) -> Option<&Building> {
        let inside = self
            .features
            .buildings
            .iter()
            .find(|b| inside_rings(&b.rings, p));
        inside.or_else(|| {
            let (c, r) = self.frame().cell(p)?;
            if Cover::from_code(self.cover.get(c, r)) != Some(Cover::Building) {
                return None;
            }
            let cell = f64::from(self.frame().cell_m);
            self.nearest_building(metres(p), cell).map(|(b, _, _)| b)
        })
    }

    /// The named lake or river whose water a point is in: the one whose
    /// label point lies in the same body of water.
    pub fn water_at(&self, p: Point) -> Option<&Water> {
        let f = self.frame();
        let (column, row) = f.cell(p)?;
        let cover = Cover::from_code(self.cover.get(column, row))?;
        if !cover.is_water() {
            return None;
        }
        let (columns, rows) = (f.columns(), f.rows());
        let labels: Vec<(usize, &Water)> = self
            .features
            .waters
            .iter()
            .filter_map(|w| f.cell(w.at).map(|(c, r)| (r * columns + c, w)))
            .collect();
        let same = |c: usize, r: usize| Cover::from_code(self.cover.get(c, r)) == Some(cover);
        let mut seen = vec![false; columns * rows];
        let mut stack = vec![(column, row)];
        seen[row * columns + column] = true;
        while let Some((c, r)) = stack.pop() {
            let i = r * columns + c;
            if let Some((_, w)) = labels.iter().find(|(cell, _)| *cell == i) {
                return Some(w);
            }
            for (dc, dr) in [
                (-1, -1),
                (0, -1),
                (1, -1),
                (-1, 0),
                (1, 0),
                (-1, 1),
                (0, 1),
                (1, 1),
            ] {
                let (Some(nc), Some(nr)) = (c.checked_add_signed(dc), r.checked_add_signed(dr))
                else {
                    continue;
                };
                if nc < columns && nr < rows && !seen[nr * columns + nc] && same(nc, nr) {
                    seen[nr * columns + nc] = true;
                    stack.push((nc, nr));
                }
            }
        }
        None
    }

    /// The ground under the straight line between two points. `None` if
    /// either point is off the map.
    pub fn profile(&self, from: Point, to: Point) -> Option<Profile> {
        let f = self.frame();
        let from_ground_m = self.interpolated_ground_m(from)?;
        let to_ground_m = self.interpolated_ground_m(to)?;
        let length_m = distance_m(from, to);
        let samples = cells_along(f, from, to)
            .into_iter()
            .map(|(column, row, enter, leave)| {
                let code = self.cover.get(column, row);
                let middle = (enter + leave) / 2.0;
                Sample {
                    column,
                    row,
                    enter_m: enter * length_m,
                    leave_m: leave * length_m,
                    along_m: middle * length_m,
                    point: lerp(from, to, middle),
                    ground_m: metres_of(self.ground.get(column, row)),
                    surface_m: metres_of(self.surface.get(column, row)),
                    cover: Cover::from_code(code).unwrap_or(Cover::None),
                    wet: code & WET != 0,
                }
            })
            .collect();
        Some(Profile {
            from,
            to,
            length_m,
            samples,
            from_ground_m,
            to_ground_m,
            clear_start_m: self.clear_of(from, to),
            clear_end_m: self.clear_of(to, from),
        })
    }

    /// What lies on the straight line between two points: the ground,
    /// its cover, and what the line crosses. `None` if either point is
    /// off the map.
    pub fn between(&self, from: Point, to: Point) -> Option<Between<'_>> {
        let profile = self.profile(from, to)?;
        let stretches = profile.stretches();
        let length = profile.length_m;
        let fraction = |m: f64| if length > 0.0 { m / length } else { 0.0 };
        let at = |t: f64, thing| Crossed {
            along_m: t * length,
            point: lerp(from, to, t),
            thing,
        };
        let mut crossed: Vec<Crossed<'_>> = Vec::new();
        for (thing, line) in self.lines() {
            crossings_of(from, to, line, |t| crossed.push(at(t, thing)));
        }
        // A crossing drawn as one point is on the line when the line
        // passes close by.
        for c in &self.features.crossings {
            if let [only] = c.points.as_slice() {
                let (a, b, q) = (metres(from), metres(to), metres(*only));
                let t = fraction_along(a, b, q);
                if dist(lerp_m(a, b, t), q) <= POINT_CROSSING_M {
                    crossed.push(at(t, Thing::Crossing(c)));
                }
            }
        }
        // Buildings and named waters, where the line enters them.
        let mut last: Option<Thing<'_>> = None;
        for s in &stretches {
            let middle = lerp(from, to, fraction((s.from_m + s.to_m) / 2.0));
            let thing = match s.cover {
                Cover::Building => self.building_at(middle).map(Thing::Building),
                c if c.is_water() => self.water_at(middle).map(Thing::Water),
                _ => None,
            };
            if let Some(thing) = thing
                && last.is_none_or(|l| !same_thing(l, thing))
            {
                crossed.push(at(fraction(s.from_m), thing));
            }
            last = thing;
        }
        crossed.sort_by(|a, b| a.along_m.total_cmp(&b.along_m));
        Some(Between {
            bearing_deg: bearing_deg(from, to),
            profile,
            stretches,
            crossed,
        })
    }

    /// Whether an eye `eye_m` above the ground at `from` can see a point
    /// `target_m` above the ground at `to`. `None` if either point is off
    /// the map.
    pub fn sight(&self, from: Point, to: Point, eye_m: f64, target_m: f64) -> Option<Sight> {
        Some(self.profile(from, to)?.sight(eye_m, target_m))
    }

    /// The features drawn as lines: roads, watercourses, crossings,
    /// barriers and power lines, each with its points.
    fn lines(&self) -> impl Iterator<Item = (Thing<'_>, &[Point])> {
        let f = &self.features;
        let roads = f.roads.iter().map(|r| (Thing::Road(r), &r.points));
        let water = f
            .watercourses
            .iter()
            .map(|w| (Thing::Watercourse(w), &w.points));
        let crossings = f.crossings.iter().map(|c| (Thing::Crossing(c), &c.points));
        let barriers = f.barriers.iter().map(|b| (Thing::Barrier(b), &b.points));
        let power = f
            .power_lines
            .iter()
            .map(|l| (Thing::PowerLine(l), &l.points));
        roads
            .chain(water)
            .chain(crossings)
            .chain(barriers)
            .chain(power)
            .map(|(thing, points)| (thing, points.as_slice()))
    }

    /// How far from `end`, along the line to `other`, nothing blocks a
    /// line of sight: one cell, or, when `end` is in a building, one cell
    /// past the wall where the line leaves the building.
    fn clear_of(&self, end: Point, other: Point) -> f64 {
        let cell = f64::from(self.frame().cell_m);
        let Some(building) = self.building_at(end) else {
            return cell;
        };
        let mut walls: Vec<f64> = Vec::new();
        for ring in &building.rings {
            let mut closed = ring.clone();
            if closed.first() != closed.last()
                && let Some(&first) = closed.first()
            {
                closed.push(first);
            }
            crossings_of(end, other, &closed, |t| walls.push(t));
        }
        walls.sort_by(f64::total_cmp);
        // From inside, the line leaves at the first wall it crosses. From
        // just outside, at the building's edge (see `building_at`), it
        // crosses into the building and out again, unless it heads away.
        let leaves = match (inside_rings(&building.rings, end), walls.as_slice()) {
            (true, [first, ..]) | (false, [_, first, ..]) => Some(*first),
            (false, []) => return cell,
            // The other end is in the same building.
            (true, []) | (false, [_]) => None,
        };
        let length = distance_m(end, other);
        match leaves {
            Some(t) => t * length + cell,
            None => length,
        }
    }

    /// The ground's slope at a cell, in percent, and the bearing it falls
    /// toward, from its neighbours' heights.
    fn slope(&self, column: usize, row: usize) -> (f64, Option<f64>) {
        let g = |c: usize, r: usize| metres_of(self.ground.get(c, r));
        let (columns, rows) = (self.ground.columns, self.ground.rows);
        let cell = f64::from(self.frame().cell_m);
        let (west, east) = (column.saturating_sub(1), (column + 1).min(columns - 1));
        let (north, south) = (row.saturating_sub(1), (row + 1).min(rows - 1));
        let rise_east = if east > west {
            (g(east, row) - g(west, row)) / ((east - west) as f64 * cell)
        } else {
            0.0
        };
        let rise_north = if south > north {
            (g(column, north) - g(column, south)) / ((south - north) as f64 * cell)
        } else {
            0.0
        };
        let pct = rise_east.hypot(rise_north) * 100.0;
        let downhill = (pct >= FLAT_PCT).then(|| {
            (-rise_east)
                .atan2(-rise_north)
                .to_degrees()
                .rem_euclid(360.0)
        });
        (pct, downhill)
    }

    /// The building nearest a point outside it, within `within_m`: the
    /// building, the nearest point of its outline, and the distance.
    fn nearest_building(
        &self,
        at: (f64, f64),
        within_m: f64,
    ) -> Option<(&Building, (f64, f64), f64)> {
        self.features
            .buildings
            .iter()
            .filter_map(|b| {
                b.rings
                    .iter()
                    .filter_map(|ring| {
                        let closing = ring.last().into_iter().chain(ring.first()).copied();
                        nearest_on_line(at, ring.iter().copied().chain(closing))
                    })
                    .min_by(|x, y| x.1.total_cmp(&y.1))
                    .map(|(q, d)| (b, q, d))
            })
            .filter(|(_, _, d)| *d <= within_m)
            .min_by(|x, y| x.2.total_cmp(&y.2))
    }
}

impl Profile {
    /// Runs of the same cover, in order.
    pub fn stretches(&self) -> Vec<Stretch> {
        let mut out: Vec<Stretch> = Vec::new();
        for s in &self.samples {
            match out.last_mut() {
                Some(last) if last.cover == s.cover && last.wet == s.wet => last.to_m = s.leave_m,
                _ => out.push(Stretch {
                    from_m: s.enter_m,
                    to_m: s.leave_m,
                    cover: s.cover,
                    wet: s.wet,
                }),
            }
        }
        out
    }

    /// Metres of climb and of descent along the ground, from the start.
    pub fn climb_and_descent_m(&self) -> (f64, f64) {
        self.samples
            .windows(2)
            .map(|w| w[1].ground_m - w[0].ground_m)
            .fold((0.0, 0.0), |(up, down), d| {
                if d > 0.0 {
                    (up + d, down)
                } else {
                    (up, down - d)
                }
            })
    }

    /// The samples where the ground is highest and lowest; the first of
    /// each where several tie.
    pub fn highest_and_lowest(&self) -> Option<(&Sample, &Sample)> {
        let highest = self
            .samples
            .iter()
            .reduce(|a, b| if b.ground_m > a.ground_m { b } else { a })?;
        let lowest = self
            .samples
            .iter()
            .reduce(|a, b| if b.ground_m < a.ground_m { b } else { a })?;
        Some((highest, lowest))
    }

    /// Whether an eye `eye_m` above the ground at the start can see a
    /// point `target_m` above the ground at the end.
    ///
    /// The line runs straight from eye to target over the curved earth,
    /// bent by the air. Nothing within one cell of either end blocks it,
    /// nor does the building either end is in, up to one cell past its
    /// wall: a unit in a building looks out of its windows.
    pub fn sight(&self, eye_m: f64, target_m: f64) -> Sight {
        let d = self.length_m;
        let start = self.from_ground_m + eye_m;
        let end = self.to_ground_m + target_m;
        let samples = &self.samples;
        let first = samples
            .iter()
            .take_while(|s| s.along_m < self.clear_start_m)
            .count();
        let stop = samples.len()
            - samples
                .iter()
                .rev()
                .take_while(|s| s.along_m > d - self.clear_end_m)
                .count();

        let mut blocked: Vec<Obstruction> = Vec::new();
        // The lowest height at the far end, above sea level, that the eye
        // sees over everything so far, and what sets it.
        let mut lowest: Option<(f64, Mask)> = None;
        for s in self.samples.get(first..stop).unwrap_or_default() {
            let x = s.along_m;
            if x <= 0.0 || x >= d {
                continue;
            }
            let line = start + (end - start) * x / d;
            let ground = s.ground_m + bulge_m(x, d);
            let top = ground + s.surface_m;
            // The line from the eye over this cell's top reaches this
            // height at the far end.
            let over = start + (top - start) * d / x;
            if lowest.is_none_or(|(h, _)| over > h) {
                let what = if s.surface_m > 0.0 {
                    Obstacle::of(s.cover)
                } else {
                    Obstacle::Ground
                };
                let mask = Mask {
                    what,
                    point: s.point,
                    along_m: x,
                };
                lowest = Some((over, mask));
            }
            let (what, above) = if ground > line {
                (Obstacle::Ground, ground - line)
            } else if top > line {
                (Obstacle::of(s.cover), top - line)
            } else {
                continue;
            };
            match blocked.last_mut() {
                Some(run) if run.what == what && s.enter_m - run.to_m < 1e-6 => {
                    run.to_m = s.leave_m;
                    if above > run.above_m {
                        (run.top, run.top_m, run.above_m) = (s.point, x, above);
                    }
                }
                _ => blocked.push(Obstruction {
                    what,
                    from_m: s.enter_m,
                    to_m: s.leave_m,
                    top: s.point,
                    top_m: x,
                    above_m: above,
                }),
            }
        }
        Sight {
            eye_m,
            target_m,
            blocked,
            lowest_seen_m: lowest.map(|(h, _)| h - self.to_ground_m),
            mask: lowest.map(|(_, mask)| mask),
        }
    }
}

/// How far the earth's curve, as the bent line of sight sees it, raises
/// the ground at `x` metres along a line `d` metres long above the
/// straight line between its ends.
fn bulge_m(x: f64, d: f64) -> f64 {
    x * (d - x) / (2.0 * SIGHT_RADIUS_M)
}

/// The raster cells a straight line passes through, in order, as
/// (column, row) with the fractions of the way along the line where it
/// enters and leaves each. A line that runs exactly through a corner
/// passes from one cell to the diagonal one.
fn cells_along(frame: &Frame, a: Point, b: Point) -> Vec<(usize, usize, f64, f64)> {
    let side = frame.cell_m as i32 * DM_PER_M;
    let (columns, rows) = (frame.columns() as i32, frame.rows() as i32);
    let cell_of = |p: Point| (p[0].div_euclid(side), p[1].div_euclid(side));
    let (mut cx, mut cy) = cell_of(a);
    let end = cell_of(b);
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let (sx, sy) = (dx.signum(), dy.signum());
    // How far along the line it meets the cell's next edge across one
    // axis, worked out afresh from whole decimetres each time, so that a
    // line through a corner meets both edges at exactly the same place.
    let next_edge = |cell: i32, step: i32, from: i32, delta: i32| {
        if step == 0 {
            f64::INFINITY
        } else {
            let edge = if step > 0 {
                (cell + 1) * side
            } else {
                cell * side
            };
            f64::from(edge - from) / f64::from(delta)
        }
    };
    let mut out = Vec::new();
    let mut enter = 0.0;
    for _ in 0..(columns + rows) * 2 + 4 {
        let tx = next_edge(cx, sx, a[0], dx);
        let ty = next_edge(cy, sy, a[1], dy);
        let done = (cx, cy) == end || tx.min(ty) >= 1.0;
        let leave = if done { 1.0 } else { tx.min(ty) };
        if leave - enter > 1e-9 && (0..columns).contains(&cx) && (0..rows).contains(&cy) {
            out.push((cx as usize, (rows - 1 - cy) as usize, enter, leave));
        }
        if done {
            break;
        }
        if tx <= ty {
            cx += sx;
        }
        if ty <= tx {
            cy += sy;
        }
        enter = leave;
    }
    out
}

/// Calls `found` with the fraction of the way from `a` to `b` at which
/// the segment crosses the line, once for each place it does. A crossing
/// exactly at a corner of the line counts once.
fn crossings_of(a: Point, b: Point, line: &[Point], mut found: impl FnMut(f64)) {
    let mut last: Option<f64> = None;
    for w in line.windows(2) {
        if let Some(t) = segment_crossing(a, b, w[0], w[1]) {
            if last.is_none_or(|l| (t - l).abs() > 1e-9) {
                found(t);
            }
            last = Some(t);
        }
    }
}

/// Where segment `a`–`b` crosses segment `c`–`d`, as the fraction of the
/// way from `a` to `b`. In decimetres the products are exact.
fn segment_crossing(a: Point, b: Point, c: Point, d: Point) -> Option<f64> {
    let r = (f64::from(b[0] - a[0]), f64::from(b[1] - a[1]));
    let s = (f64::from(d[0] - c[0]), f64::from(d[1] - c[1]));
    let denom = r.0 * s.1 - r.1 * s.0;
    if denom == 0.0 {
        return None;
    }
    let q = (f64::from(c[0] - a[0]), f64::from(c[1] - a[1]));
    let t = (q.0 * s.1 - q.1 * s.0) / denom;
    let u = (q.0 * r.1 - q.1 * r.0) / denom;
    ((0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u)).then_some(t)
}

/// True for the same building or the same water.
fn same_thing(a: Thing<'_>, b: Thing<'_>) -> bool {
    match (a, b) {
        (Thing::Building(x), Thing::Building(y)) => std::ptr::eq(x, y),
        (Thing::Water(x), Thing::Water(y)) => std::ptr::eq(x, y),
        _ => false,
    }
}

/// The even-odd rule: true when `p` lies inside the rings.
fn inside_rings(rings: &[Vec<Point>], p: Point) -> bool {
    let (x, y) = (f64::from(p[0]), f64::from(p[1]));
    let mut inside = false;
    for ring in rings {
        let n = ring.len();
        for i in 0..n {
            let (a, b) = (ring[i], ring[(i + 1) % n]);
            if (a[1] > p[1]) != (b[1] > p[1]) {
                let (ax, ay) = (f64::from(a[0]), f64::from(a[1]));
                let (bx, by) = (f64::from(b[0]), f64::from(b[1]));
                if x < ax + (y - ay) * (bx - ax) / (by - ay) {
                    inside = !inside;
                }
            }
        }
    }
    inside
}

/// The point of a line nearest `at`, and its distance, in metres.
fn nearest_on_line(at: (f64, f64), line: impl Iterator<Item = Point>) -> Option<((f64, f64), f64)> {
    let mut best: Option<((f64, f64), f64)> = None;
    let mut previous: Option<(f64, f64)> = None;
    for p in line {
        let p = metres(p);
        let q = match previous {
            Some(a) => lerp_m(a, p, fraction_along(a, p, at)),
            None => p,
        };
        let d = dist(at, q);
        if best.is_none_or(|(_, bd)| d < bd) {
            best = Some((q, d));
        }
        previous = Some(p);
    }
    best
}

/// How far along segment `a`–`b` the point nearest `p` lies, from 0 at
/// `a` to 1 at `b`.
fn fraction_along(a: (f64, f64), b: (f64, f64), p: (f64, f64)) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let length2 = dx * dx + dy * dy;
    if length2 == 0.0 {
        0.0
    } else {
        (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / length2).clamp(0.0, 1.0)
    }
}

fn by_distance(list: &mut [Near<'_>]) {
    list.sort_by(|a, b| a.distance_m.total_cmp(&b.distance_m));
}

/// A point in metres east and north of the map's south-west corner.
fn metres(p: Point) -> (f64, f64) {
    let dm = f64::from(DM_PER_M);
    (f64::from(p[0]) / dm, f64::from(p[1]) / dm)
}

/// A raster's decimetres as metres.
fn metres_of(dm: u16) -> f64 {
    f64::from(dm) / f64::from(DM_PER_M)
}

fn dist(a: (f64, f64), b: (f64, f64)) -> f64 {
    (b.0 - a.0).hypot(b.1 - a.1)
}

fn bearing_between(from: (f64, f64), to: (f64, f64)) -> f64 {
    (to.0 - from.0)
        .atan2(to.1 - from.1)
        .to_degrees()
        .rem_euclid(360.0)
}

fn lerp_m(a: (f64, f64), b: (f64, f64), t: f64) -> (f64, f64) {
    (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)
}

/// The point a fraction `t` of the way from `a` to `b`.
fn lerp(a: Point, b: Point, t: f64) -> Point {
    let along = |from: i32, to: i32| (f64::from(from) + f64::from(to - from) * t).round() as i32;
    [along(a[0], b[0]), along(a[1], b[1])]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        BuildingUse, FORMAT, Features, Grid, Manifest, PlaceKind, RoadKind, WaterKind,
        WatercourseKind,
    };

    /// An open field 200 m wide and 100 m from south to north, flat at
    /// 150 m above sea level.
    fn field() -> Terrain {
        let frame = Frame {
            utm_zone: 34,
            west_m: 648_000,
            south_m: 5_993_000,
            width_m: 200,
            height_m: 100,
            cell_m: 5,
        };
        Terrain {
            manifest: Manifest {
                format: FORMAT,
                name: "Field".into(),
                built_by: "a test".into(),
                frame,
                sources: vec![],
            },
            ground: Grid::filled(40, 20, 1_500),
            surface: Grid::filled(40, 20, 0),
            cover: Grid::filled(40, 20, Cover::Open.code()),
            features: Features::default(),
            sites: vec![],
        }
    }

    /// To a thousandth, for comparing sums of fractions.
    fn round(x: f64) -> f64 {
        (x * 1_000.0).round() / 1_000.0
    }

    /// A point `x` metres east and `y` metres north of the south-west
    /// corner.
    fn m(x: i32, y: i32) -> Point {
        [x * DM_PER_M, y * DM_PER_M]
    }

    /// Covers the cells between the west, south, east and north edges
    /// given in metres, and sets what stands on them.
    fn paint(t: &mut Terrain, [west, south, east, north]: [usize; 4], cover: Cover, top_dm: u16) {
        let rows = t.cover.rows;
        for column in west / 5..east / 5 {
            for from_south in south / 5..north / 5 {
                let row = rows - 1 - from_south;
                t.cover.set(column, row, cover.code());
                t.surface.set(column, row, top_dm);
            }
        }
    }

    /// Raises the ground of the cells between two edges, in metres from
    /// the west, to `height_dm` all the way from south to north.
    fn ridge(t: &mut Terrain, west: usize, east: usize, height_dm: u16) {
        for column in west / 5..east / 5 {
            for row in 0..t.ground.rows {
                t.ground.set(column, row, height_dm);
            }
        }
    }

    /// The field with a house, a road, a stream, a named lake and an
    /// unnamed pond, a site and a village.
    fn farm() -> Terrain {
        let mut t = field();
        // A house 20 m square, 8 m high, from 50 to 70 m east and north.
        paint(&mut t, [50, 50, 70, 70], Cover::Building, 80);
        t.features.buildings.push(Building {
            rings: vec![vec![m(50, 50), m(70, 50), m(70, 70), m(50, 70), m(50, 50)]],
            usage: BuildingUse::Residential,
            storeys: Some(2),
            height_dm: 80,
            height_from: HeightFrom::Surface,
            name: None,
        });
        // A road along the house's south side, 10 m away.
        t.features.roads.push(Road {
            kind: RoadKind::Local,
            surface: Surface::Paved,
            width_dm: Some(55),
            bridge: false,
            name: Some("Polna".into()),
            number: None,
            points: vec![m(0, 40), m(200, 40)],
        });
        // A stream from south to north at 100 m east.
        t.features.watercourses.push(Watercourse {
            kind: WatercourseKind::Stream,
            name: Some("Strumień".into()),
            width_dm: None,
            underground: false,
            points: vec![m(100, 0), m(100, 100)],
        });
        // A lake in the east, and a pond with no name.
        paint(&mut t, [150, 20, 190, 80], Cover::Lake, 0);
        t.features.waters.push(Water {
            name: "Testowe".into(),
            kind: WaterKind::Lake,
            at: m(172, 52),
            area_m2: 2_400,
        });
        paint(&mut t, [110, 80, 120, 90], Cover::Lake, 0);
        let site_ref = t.frame().grid_ref(m(60, 85), 4);
        t.sites.push(Site {
            name: "Posterunek".into(),
            kind: "police station".into(),
            tier: Tier::Primary,
            grid_ref: site_ref,
            sources: vec![],
        });
        t.features.places.push(Place {
            name: "Wieś".into(),
            kind: PlaceKind::Village,
            population: None,
            at: m(120, 50),
        });
        t.check().expect("the farm is a valid map");
        t
    }

    #[test]
    fn bearings_distances_and_mils() {
        assert_eq!(bearing_deg([0, 0], [0, 100]), 0.0);
        assert_eq!(bearing_deg([0, 0], [100, 0]), 90.0);
        assert_eq!(bearing_deg([0, 0], [0, -100]), 180.0);
        assert_eq!(bearing_deg([0, 0], [-100, 0]), 270.0);
        assert_eq!(distance_m([0, 0], [30, 40]), 5.0);
        assert_eq!(mils(90.0), 1_600);
        assert_eq!(mils(359.99), 0);
        assert_eq!(compass(44.0), "NE");
        assert_eq!(compass(350.0), "N");
        assert_eq!(compass(200.0), "S");
    }

    #[test]
    fn a_line_passes_through_every_cell_it_touches() {
        let t = field();
        let f = t.frame();
        // Along the south row, from the middle of one end cell to the
        // other.
        let row = cells_along(f, [25, 25], [1_975, 25]);
        assert_eq!(row.len(), 40);
        assert!(row.iter().enumerate().all(|(i, c)| c.0 == i && c.1 == 19));

        // Exactly through cell corners: from one cell to the diagonal one.
        let diagonal = cells_along(f, m(0, 0), m(50, 50));
        assert_eq!(diagonal.len(), 10);
        for (i, &(column, row, ..)) in diagonal.iter().enumerate() {
            assert_eq!((column, row), (i, 19 - i));
        }

        // Any other line: each cell touches the last along an edge, the
        // pieces join up, and they run from 0 to 1.
        let line = cells_along(f, [123, 456], [1_877, 789]);
        assert_eq!(line.first().map(|c| c.2), Some(0.0));
        assert_eq!(line.last().map(|c| c.3), Some(1.0));
        for w in line.windows(2) {
            let step = w[0].0.abs_diff(w[1].0) + w[0].1.abs_diff(w[1].1);
            assert_eq!(step, 1, "{w:?}");
            assert_eq!(w[0].3, w[1].2);
        }
    }

    #[test]
    fn here_reads_the_ground_and_what_is_near() {
        let mut t = farm();
        // Tilt the ground up toward the east: 1 m for every 5 m cell.
        for row in 0..t.ground.rows {
            for column in 0..t.ground.columns {
                t.ground.set(column, row, 1_500 + 10 * column as u16);
            }
        }

        let field = t.here(m(12, 12)).expect("on the map");
        assert_eq!((field.cover, field.wet), (Cover::Open, false));
        assert!((field.slope_pct - 20.0).abs() < 1e-9);
        assert_eq!(field.downhill_deg, Some(270.0));
        // 12 m east lies between the middles of the second and third
        // cells, at 151 and 152 m.
        assert!((field.ground_m - 151.9).abs() < 1e-9, "{}", field.ground_m);
        assert!(field.building.is_none() && field.water.is_none());

        let house = t.here(m(60, 60)).expect("on the map");
        assert_eq!(house.cover, Cover::Building);
        assert_eq!(house.surface_m, 8.0);
        let building = house.building.expect("in the house");
        assert_eq!(
            Thing::Building(building).describe(),
            "residential building, 2 storeys, 8.0 m high (measured)"
        );
        let road = house.near.first().expect("the road is near");
        assert_eq!(
            road.thing.describe(),
            "local road \"Polna\", paved, 5.5 m wide"
        );
        assert!((road.distance_m - 20.0).abs() < 1e-9);
        assert_eq!(road.bearing_deg, 180.0);
        let site = house.sites.first().expect("the site is near");
        assert_eq!(
            site.thing.describe(),
            "Posterunek (police station), primary objective"
        );
        assert!((site.distance_m - 25.0).abs() < 1.0, "{}", site.distance_m);
        assert_eq!(
            house.place.map(|p| p.thing.describe()),
            Some("Wieś (village)".to_string())
        );

        // Next to the house, it is the nearest building.
        let yard = t.here(m(75, 60)).expect("on the map");
        assert!(yard.building.is_none());
        assert!(yard.near.iter().any(|n| {
            matches!(n.thing, Thing::Building(_)) && (n.distance_m - 5.0).abs() < 1e-9
        }));
    }

    #[test]
    fn water_takes_the_name_of_the_lake_it_is_in() {
        let t = farm();
        let name = |x, y| t.water_at(m(x, y)).map(|w| w.name.as_str());
        assert_eq!(name(152, 22), Some("Testowe"));
        assert_eq!(name(188, 78), Some("Testowe"));
        assert_eq!(name(115, 85), None, "the pond has no name");
        assert_eq!(name(10, 10), None, "dry land");
        let lake = t.here(m(160, 30)).expect("on the map");
        assert_eq!(lake.cover, Cover::Lake);
        assert_eq!(lake.water.map(|w| w.name.as_str()), Some("Testowe"));
    }

    #[test]
    fn between_lists_cover_and_what_the_line_crosses() {
        let t = farm();
        let line = t.between(m(10, 60), m(190, 60)).expect("on the map");
        assert_eq!(line.bearing_deg, 90.0);
        assert_eq!(line.profile.length_m, 180.0);
        let stretches: Vec<(f64, f64, Cover)> = line
            .stretches
            .iter()
            .map(|s| (round(s.from_m), round(s.to_m), s.cover))
            .collect();
        assert_eq!(
            stretches,
            vec![
                (0.0, 40.0, Cover::Open),
                (40.0, 60.0, Cover::Building),
                (60.0, 140.0, Cover::Open),
                (140.0, 180.0, Cover::Lake),
            ]
        );
        let crossed: Vec<(f64, String)> = line
            .crossed
            .iter()
            .map(|c| (round(c.along_m), c.thing.describe()))
            .collect();
        assert_eq!(
            crossed,
            vec![
                (
                    40.0,
                    "residential building, 2 storeys, 8.0 m high (measured)".to_string()
                ),
                (90.0, "stream \"Strumień\"".to_string()),
                (140.0, "Testowe (lake)".to_string()),
            ]
        );
        assert_eq!(line.profile.climb_and_descent_m(), (0.0, 0.0));
    }

    #[test]
    fn the_ground_and_what_stands_on_it_block_the_view() {
        let mut t = field();
        let (west, east) = (m(10, 50), m(190, 50));
        let flat = t.sight(west, east, EYE_M, EYE_M).expect("on the map");
        assert!(flat.is_clear());
        assert!(
            flat.lowest_seen_m.is_some_and(|low| low < 0.0),
            "sees the ground"
        );

        // A ridge 5 m high halfway across hides a standing person, but
        // not from 10 m up.
        ridge(&mut t, 100, 105, 1_550);
        let hidden = t.sight(west, east, EYE_M, EYE_M).expect("on the map");
        assert!(!hidden.is_clear());
        let crest = hidden.blocked[0];
        assert_eq!(crest.what, Obstacle::Ground);
        assert_eq!((round(crest.from_m), round(crest.to_m)), (90.0, 95.0));
        assert!((crest.above_m - 3.3).abs() < 1e-3, "{}", crest.above_m);
        let mask = hidden.mask.expect("the crest masks the view");
        assert_eq!((mask.what, round(mask.along_m)), (Obstacle::Ground, 92.5));
        let above = t.sight(west, east, 10.0, 10.0).expect("on the map");
        assert!(above.is_clear());

        // A belt of woods 15 m high hides it from 10 m up too.
        paint(&mut t, [120, 0, 130, 100], Cover::Woods, 150);
        let woods = t.sight(west, east, 10.0, 10.0).expect("on the map");
        assert_eq!(woods.blocked.len(), 1);
        assert_eq!(woods.blocked[0].what, Obstacle::Trees);
        let belt = woods.blocked[0];
        assert_eq!((round(belt.from_m), round(belt.to_m)), (110.0, 120.0));
    }

    #[test]
    fn a_unit_in_a_building_sees_out_of_it() {
        let t = farm();
        // From inside the house, east across the field.
        let out = t
            .sight(m(60, 60), m(140, 60), EYE_M, EYE_M)
            .expect("on the map");
        assert!(out.is_clear(), "{:?}", out.blocked);
        // From the field to someone in the house.
        let back = t
            .sight(m(10, 60), m(55, 60), EYE_M, EYE_M)
            .expect("on the map");
        assert!(back.is_clear(), "{:?}", back.blocked);
        // Through the house, from one side to the other.
        let through = t
            .sight(m(10, 60), m(120, 60), EYE_M, EYE_M)
            .expect("on the map");
        assert_eq!(through.blocked.len(), 1);
        assert_eq!(through.blocked[0].what, Obstacle::Building);
        assert!((through.blocked[0].above_m - 6.3).abs() < 1e-3);

        // At the house's edge, just outside its walls but in a cell drawn
        // as house, facing away from it: what lies beyond still blocks.
        let mut edge = farm();
        edge.features.buildings[0].rings =
            vec![vec![m(50, 50), m(68, 50), m(68, 70), m(50, 70), m(50, 50)]];
        paint(&mut edge, [100, 0, 110, 100], Cover::Woods, 150);
        assert!(
            edge.building_at(m(69, 60)).is_some(),
            "the edge of the house"
        );
        let away = edge
            .sight(m(69, 60), m(190, 60), EYE_M, EYE_M)
            .expect("on the map");
        assert_eq!(away.blocked.first().map(|o| o.what), Some(Obstacle::Trees));
    }

    #[test]
    fn the_earth_curves_away() {
        // Halfway along 10 km, the ground stands 1.7 m above the straight
        // line between the ends, allowing for the air's bending.
        assert!((bulge_m(5_000.0, 10_000.0) - 1.707).abs() < 1e-3);
        assert_eq!(bulge_m(0.0, 10_000.0), 0.0);
        assert_eq!(bulge_m(10_000.0, 10_000.0), 0.0);
    }

    #[test]
    fn features_describe_themselves() {
        let road = Road {
            kind: RoadKind::Trunk,
            surface: Surface::Paved,
            width_dm: Some(70),
            bridge: true,
            name: Some("Wojska Polskiego".into()),
            number: Some("16;653".into()),
            points: vec![],
        };
        assert_eq!(
            Thing::Road(&road).describe(),
            "trunk road 16/653 \"Wojska Polskiego\", paved, 7.0 m wide, on a bridge"
        );
        let cutting = Barrier {
            kind: BarrierKind::Cutting,
            height_dm: Some(25),
            points: vec![],
        };
        assert_eq!(Thing::Barrier(&cutting).describe(), "cutting, 2.5 m deep");
        let church = Site {
            name: "Bazylika".into(),
            kind: "church".into(),
            tier: Tier::Protected,
            grid_ref: String::new(),
            sources: vec![],
        };
        assert_eq!(
            Thing::Site(&church).describe(),
            "Bazylika (church), protected site"
        );
    }
}
