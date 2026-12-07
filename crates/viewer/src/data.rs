// SPDX-License-Identifier: AGPL-3.0-or-later
//! The replay's data, as the command line writes it into the page (see
//! `data` in crates/cli/src/replay.rs). Times are seconds since 00:00 on
//! Day 1, and places metres east and north of the map's south-west
//! corner.

use crate::json::Value;
use crate::text::pad;

pub struct Data {
    pub name: String,
    /// The terrain map's name.
    pub map: String,
    /// Whose replay it is: `master`, `nato` or `russia`.
    pub view: String,
    pub start: f64,
    pub end: f64,
    pub frame: Frame,
    /// Each side's force, by side.
    pub sides: Vec<(String, String)>,
    pub units: Vec<Unit>,
    pub events: Vec<Event>,
    /// The objectives, then the protected sites.
    pub sites: Vec<Site>,
    pub control: Option<Control>,
    pub ways: Vec<Way>,
    pub places: Vec<Place>,
    pub conditions: Vec<Condition>,
    /// Twilight and night: the dark, each from when it falls.
    pub light: Vec<Condition>,
    pub credits: Vec<String>,
    /// Whether units see and fight each other in this run.
    pub contact: bool,
    pub seed: Option<String>,
    pub sight: Vec<SightSpan>,
    pub contacts: Vec<Contact>,
    /// Each side's reports of the enemy, by side.
    pub pictures: Vec<(String, Vec<Report>)>,
    pub states: Vec<State>,
}

/// The map's frame, and the 100 km grid squares it touches.
pub struct Frame {
    pub west_m: f64,
    pub south_m: f64,
    pub width_m: f64,
    pub height_m: f64,
    /// Metres to a pixel of the map picture.
    pub m_per_px: f64,
    pub zone_band: String,
    pub squares: Vec<Square>,
}

pub struct Square {
    pub letters: String,
    pub e0: f64,
    pub n0: f64,
}

pub struct Unit {
    pub id: String,
    pub name: String,
    pub side: String,
    pub arrives: Option<Arrival>,
    pub left: Option<Departure>,
    /// How it moves: `on foot`, `tracked`, `wheeled` or `boat`.
    pub moves: Option<String>,
    /// Whether it can cross water.
    pub water: bool,
    pub footprint_m: f64,
    pub start: (f64, f64),
    pub legs: Vec<Leg>,
}

pub struct Arrival {
    pub t: f64,
    pub way: Option<String>,
}

pub struct Departure {
    pub t: f64,
    pub way: String,
}

/// One move: when it starts, and the way it went as time and place.
pub struct Leg {
    pub start: f64,
    pub points: Vec<[f64; 3]>,
    /// The way it was to go, when it stopped short.
    pub planned: Option<Vec<[f64; 3]>>,
}

impl Leg {
    /// The way the order meant it to go.
    pub fn plan(&self) -> &[[f64; 3]] {
        self.planned.as_deref().unwrap_or(&self.points)
    }
}

pub struct Event {
    pub t: f64,
    pub time: String,
    /// Who may see it: `master`, `nato`, `russia` or `public`.
    pub to: String,
    pub text: String,
    pub unit: Option<String>,
}

pub struct Site {
    pub name: String,
    pub kind: String,
    /// `primary`, `secondary`, `tertiary` or `protected`.
    pub tier: String,
    pub grid: String,
    pub x: f64,
    pub y: f64,
    /// An objective's place in the control record.
    pub obj: Option<usize>,
}

pub struct Control {
    /// The side that holds every objective at the start.
    pub start: String,
    pub changes: Vec<Change>,
    pub result: Option<String>,
    pub secondary: Option<String>,
}

pub struct Change {
    pub t: f64,
    /// The objective.
    pub i: usize,
    pub holder: String,
    pub contested: bool,
}

pub struct Way {
    pub side: String,
    pub name: String,
    pub from: (f64, f64),
    pub to: (f64, f64),
}

pub struct Place {
    pub name: String,
    pub kind: String,
    pub x: f64,
    pub y: f64,
}

pub struct Condition {
    pub kind: String,
    pub from: f64,
    pub until: f64,
}

/// A span of time when one unit saw an enemy unit.
pub struct SightSpan {
    pub watcher: String,
    pub target: String,
    pub sight: String,
    pub from: f64,
    pub until: Option<f64>,
}

pub struct Contact {
    pub id: f64,
    pub from: f64,
    pub until: Option<f64>,
    pub units: Vec<String>,
    pub x: f64,
    pub y: f64,
}

/// One entry of a side's picture of the enemy.
pub struct Report {
    pub t: f64,
    /// The side's own name for the enemy unit.
    pub label: String,
    pub x: f64,
    pub y: f64,
    /// The reported square's side, in metres.
    pub sq: f64,
    pub grid: String,
    pub sight: String,
    pub reported: f64,
    pub moving: bool,
    pub in_view: bool,
    /// How sure the report is as it ages, by the engine's rule: from each
    /// time, a level from 0 (too old to trust) to 3 (confirmed).
    pub aged: Vec<(f64, usize)>,
}

impl Report {
    /// How sure the report is at `t`.
    pub fn level_at(&self, t: f64) -> usize {
        let n = self.aged.partition_point(|(at, _)| *at <= t);
        match n.checked_sub(1) {
            Some(i) => self.aged[i].1,
            None => level(&self.sight),
        }
    }
}

/// A sighting's level: 0 for none, then suspected, reported and confirmed.
pub fn level(sight: &str) -> usize {
    match sight {
        "suspected" => 1,
        "reported" => 2,
        "confirmed" => 3,
        _ => 0,
    }
}

/// A unit's state from a moment on.
pub struct State {
    pub t: f64,
    pub unit: String,
    pub strength: String,
    pub readiness: String,
    pub preparation: String,
    pub posture: String,
    pub contact: Option<f64>,
}

impl Frame {
    /// The grid reference of a place on the map, such as `FE 5374 9773`.
    pub fn grid(&self, x: f64, y: f64) -> String {
        let (e, n) = (self.west_m + x, self.south_m + y);
        self.squares
            .iter()
            .find(|q| e >= q.e0 && e < q.e0 + 100_000.0 && n >= q.n0 && n < q.n0 + 100_000.0)
            .map_or_else(
                || "off the grid".to_string(),
                |q| {
                    format!(
                        "{} {} {}",
                        q.letters,
                        pad((e - q.e0) / 10.0, 4),
                        pad((n - q.n0) / 10.0, 4)
                    )
                },
            )
    }
}

impl Data {
    /// The force a side fields, if the replay names it.
    pub fn force(&self, side: &str) -> Option<&str> {
        self.sides
            .iter()
            .find(|(s, _)| s == side)
            .map(|(_, force)| force.as_str())
    }

    pub fn read(v: &Value) -> Result<Data, String> {
        let frame = v.get("frame");
        Ok(Data {
            name: text(v, "name")?,
            map: text(v, "map")?,
            view: text(v, "view")?,
            start: number(v, "start")?,
            end: number(v, "end")?,
            frame: Frame {
                west_m: number(frame, "west_m")?,
                south_m: number(frame, "south_m")?,
                width_m: number(frame, "width_m")?,
                height_m: number(frame, "height_m")?,
                m_per_px: number(frame, "m_per_px")?,
                zone_band: text(frame, "zone_band")?,
                squares: list(frame, "squares", |q| {
                    Ok(Square {
                        letters: text(q, "letters")?,
                        e0: number(q, "e0")?,
                        n0: number(q, "n0")?,
                    })
                })?,
            },
            sides: v
                .get("sides")
                .entries()
                .iter()
                .filter_map(|(side, force)| force.str().map(|f| (side.clone(), f.to_string())))
                .collect(),
            units: list(v, "units", unit)?,
            events: list(v, "events", |e| {
                Ok(Event {
                    t: number(e, "t")?,
                    time: text(e, "time")?,
                    to: text(e, "to")?,
                    text: text(e, "text")?,
                    unit: maybe_text(e, "unit"),
                })
            })?,
            sites: list(v, "sites", |s| {
                Ok(Site {
                    name: text(s, "name")?,
                    kind: text(s, "kind")?,
                    tier: text(s, "tier")?,
                    grid: text(s, "ref")?,
                    x: number(s, "x")?,
                    y: number(s, "y")?,
                    obj: index(s, "obj"),
                })
            })?,
            control: match v.get("control") {
                Value::Null => None,
                c => Some(Control {
                    start: text(c, "start")?,
                    changes: list(c, "changes", |ch| {
                        Ok(Change {
                            t: number(ch, "t")?,
                            i: index(ch, "i").ok_or("a change with no objective")?,
                            holder: text(ch, "holder")?,
                            contested: flag(ch, "contested"),
                        })
                    })?,
                    result: maybe_text(c, "result"),
                    secondary: maybe_text(c, "secondary"),
                }),
            },
            ways: list(v, "ways", |w| {
                Ok(Way {
                    side: text(w, "side")?,
                    name: text(w, "name")?,
                    from: pair(w.get("from"))?,
                    to: pair(w.get("to"))?,
                })
            })?,
            places: list(v, "places", |p| {
                Ok(Place {
                    name: text(p, "name")?,
                    kind: text(p, "kind")?,
                    x: number(p, "x")?,
                    y: number(p, "y")?,
                })
            })?,
            conditions: list(v, "conditions", condition)?,
            light: list(v, "light", condition)?,
            credits: v
                .get("credits")
                .items()
                .iter()
                .filter_map(|c| c.str().map(str::to_string))
                .collect(),
            contact: flag(v, "contact"),
            seed: v.get("seed").raw().map(str::to_string),
            sight: list(v, "sight", |s| {
                Ok(SightSpan {
                    watcher: text(s, "w")?,
                    target: text(s, "u")?,
                    sight: text(s, "sight")?,
                    from: number(s, "from")?,
                    until: s.get("until").num(),
                })
            })?,
            contacts: list(v, "contacts", |c| {
                Ok(Contact {
                    id: number(c, "id")?,
                    from: number(c, "from")?,
                    until: c.get("until").num(),
                    units: c
                        .get("units")
                        .items()
                        .iter()
                        .filter_map(|u| u.str().map(str::to_string))
                        .collect(),
                    x: number(c, "x")?,
                    y: number(c, "y")?,
                })
            })?,
            pictures: v
                .get("pictures")
                .entries()
                .iter()
                .map(|(side, list)| {
                    let reports = list.items().iter().map(report).collect::<Result<_, _>>();
                    reports
                        .map(|r| (side.clone(), r))
                        .map_err(|e| format!("pictures: {e}"))
                })
                .collect::<Result<_, _>>()?,
            states: list(v, "states", |s| {
                Ok(State {
                    t: number(s, "t")?,
                    unit: text(s, "unit")?,
                    strength: text(s, "strength")?,
                    readiness: text(s, "readiness")?,
                    preparation: text(s, "preparation")?,
                    posture: text(s, "posture")?,
                    contact: s.get("contact").num(),
                })
            })?,
        })
    }
}

fn unit(u: &Value) -> Result<Unit, String> {
    let id = text(u, "id")?;
    let legs = list(u, "legs", |l| {
        Ok(Leg {
            start: number(l, "start")?,
            points: points(l.get("points"))?,
            planned: match l.get("planned") {
                Value::Null => None,
                p => Some(points(p)?),
            },
        })
    })
    .map_err(|e| format!("{id}: {e}"))?;
    Ok(Unit {
        name: text(u, "name")?,
        side: text(u, "side")?,
        arrives: match u.get("arrives") {
            Value::Null => None,
            a => Some(Arrival {
                t: number(a, "t")?,
                way: maybe_text(a, "way"),
            }),
        },
        left: match u.get("left") {
            Value::Null => None,
            l => Some(Departure {
                t: number(l, "t")?,
                way: maybe_text(l, "way").unwrap_or_default(),
            }),
        },
        moves: maybe_text(u, "moves"),
        water: flag(u, "water"),
        footprint_m: u.get("footprint_m").num().unwrap_or(0.0),
        start: pair(u.get("start"))?,
        legs,
        id,
    })
}

fn report(r: &Value) -> Result<Report, String> {
    Ok(Report {
        t: number(r, "t")?,
        label: text(r, "label")?,
        x: number(r, "x")?,
        y: number(r, "y")?,
        sq: number(r, "sq")?,
        grid: text(r, "grid")?,
        sight: text(r, "sight")?,
        reported: number(r, "reported")?,
        moving: flag(r, "moving"),
        in_view: flag(r, "in_view"),
        aged: r
            .get("aged")
            .items()
            .iter()
            .map(|step| match step.items() {
                [t, sight] => match (t.num(), sight.str()) {
                    (Some(t), Some(sight)) => Ok((t, level(sight))),
                    _ => Err("an aging step that is not a time and a level".to_string()),
                },
                _ => Err("an aging step that is not a time and a level".to_string()),
            })
            .collect::<Result<_, _>>()?,
    })
}

/// A span of weather, or of the dark.
fn condition(c: &Value) -> Result<Condition, String> {
    Ok(Condition {
        kind: text(c, "kind")?,
        from: number(c, "from")?,
        until: number(c, "until")?,
    })
}

fn number(v: &Value, key: &str) -> Result<f64, String> {
    v.get(key)
        .num()
        .ok_or_else(|| format!("no number for {key}"))
}

fn text(v: &Value, key: &str) -> Result<String, String> {
    v.get(key)
        .str()
        .map(str::to_string)
        .ok_or_else(|| format!("no text for {key}"))
}

fn maybe_text(v: &Value, key: &str) -> Option<String> {
    v.get(key).str().map(str::to_string)
}

fn flag(v: &Value, key: &str) -> bool {
    v.get(key).bool().unwrap_or(false)
}

/// A whole number that counts something, such as an objective's place.
fn index(v: &Value, key: &str) -> Option<usize> {
    v.get(key)
        .num()
        .filter(|n| *n >= 0.0 && n.fract() == 0.0)
        .map(|n| n as usize)
}

fn list<T>(
    v: &Value,
    key: &str,
    read: impl Fn(&Value) -> Result<T, String>,
) -> Result<Vec<T>, String> {
    v.get(key)
        .items()
        .iter()
        .map(read)
        .collect::<Result<_, _>>()
        .map_err(|e| format!("{key}: {e}"))
}

fn pair(v: &Value) -> Result<(f64, f64), String> {
    match v.items() {
        [x, y] => match (x.num(), y.num()) {
            (Some(x), Some(y)) => Ok((x, y)),
            _ => Err("expected two numbers".to_string()),
        },
        _ => Err("expected two numbers".to_string()),
    }
}

fn points(v: &Value) -> Result<Vec<[f64; 3]>, String> {
    v.items()
        .iter()
        .map(|p| match p.items() {
            [t, x, y] => match (t.num(), x.num(), y.num()) {
                (Some(t), Some(x), Some(y)) => Ok([t, x, y]),
                _ => Err("a point that is not a time and a place".to_string()),
            },
            _ => Err("a point that is not a time and a place".to_string()),
        })
        .collect()
}
