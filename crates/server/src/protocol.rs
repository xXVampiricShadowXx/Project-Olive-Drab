// SPDX-License-Identifier: AGPL-3.0-or-later
//! The protocol between a world's server and its players' clients.
//!
//! Every message is one JSON object with a `type`, such as
//! `{"type":"hello","protocol":1,"client":"olive-drab 0.1.0"}`. A client
//! sends [`ToServer`] messages and receives [`ToClient`] ones.
//! [docs/reference/protocol.md](../../../docs/reference/protocol.md)
//! describes the protocol for people writing a client.
//!
//! The protocol has a version, [`PROTOCOL`]. A client says which version
//! it speaks in its first message, and the server refuses one it does
//! not speak. A change that an older client would misread gets a new
//! version; adding a field that clients may pass over does not.
//!
//! Everything a seat receives comes from its side's view of the world
//! ([`crate::view`]): what that side may know, and nothing else.

use olive_drab_sim::field::scenario::OrderText;
use olive_drab_sim::judgment::Sight;
use olive_drab_sim::orders::Response;
use olive_drab_sim::rules::ConditionKind;
use olive_drab_sim::units::{Posture, Preparation, Readiness, Side, Strength};
use olive_drab_terrain::Tier;
use serde::{Deserialize, Serialize};

/// The protocol's version.
pub const PROTOCOL: u32 = 1;

/// A message from a client to the server.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum ToServer {
    /// The client's first message: the protocol version it speaks, and
    /// what it is, such as `olive-drab 0.1.0`.
    Hello { protocol: u32, client: String },
    /// Takes a seat: with an invite code the first time, then with the
    /// token the server gave in return. `log_after` is the number of the
    /// last log entry the client already has, so that the snapshot's log
    /// starts after it; 0 for the whole log.
    Join {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        invite: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        token: Option<String>,
        /// The player's name, for the host's list of seats.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        player: Option<String>,
        #[serde(default)]
        log_after: u64,
    },
    /// An order for one of the seat's units. `ref` is any number the
    /// client picks; the answer repeats it. The server names orders
    /// itself, so `order` may not carry an `id`.
    Order {
        #[serde(rename = "ref")]
        reference: u64,
        order: OrderText,
    },
}

/// A message from the server to a client.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ToClient {
    /// The answer to `hello`: the server speaks the client's version.
    Welcome {
        protocol: u32,
        /// The server program, such as `olive-drab 0.1.0`.
        server: String,
        /// The world's name.
        world: String,
    },
    /// The server goes no further with this connection, and says why.
    /// It closes the connection after this.
    Refused { reason: String },
    /// The client has a seat. `token` comes only when an invite code
    /// claimed the seat: the client keeps it, to take the seat again
    /// later. The snapshot follows.
    Seated {
        seat: SeatInfo,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        token: Option<String>,
    },
    /// Everything the seat's side knows now.
    Snapshot(Box<Snapshot>),
    /// What changed for the seat's side since the last snapshot or
    /// update.
    Update(Box<Update>),
    /// The order with this `ref` was taken, under this name.
    OrderTaken {
        #[serde(rename = "ref")]
        reference: u64,
        order: String,
    },
    /// The order with this `ref` was refused, and nothing changed.
    OrderRefused {
        #[serde(rename = "ref")]
        reference: u64,
        reason: String,
    },
}

/// A seat: one player's place in the world, on one side for good.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SeatInfo {
    pub name: String,
    pub side: Side,
    /// The units the seat commands; empty for every unit of its side.
    #[serde(default)]
    pub units: Vec<String>,
}

/// Everything a side knows at a moment, and its log.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    pub world: WorldInfo,
    pub side: SideInfo,
    /// The map's objectives, in a fixed order: [`View::holds`] and
    /// [`HoldChange::objective`] refer to them by their place in it.
    pub objectives: Vec<Site>,
    /// The map's protected sites, such as churches and schools.
    pub protected: Vec<Site>,
    pub view: View,
    /// The side's log entries after the client's `log_after`.
    pub log: Vec<LogEntry>,
}

/// The world, as everyone may know it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WorldInfo {
    pub name: String,
    /// The terrain map's name.
    pub map: String,
    /// The scenario's start and end, in seconds since 00:00 on Day 1.
    pub start: u32,
    pub end: u32,
    /// World seconds to each real second: 1 for a live world.
    pub speed: u32,
    pub frame: Frame,
}

/// Where the map lies on the UTM grid, for drawing it and for reading a
/// grid reference off it. Places in the protocol are given in metres
/// east (`x`) and north (`y`) of the map's south-west corner.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Frame {
    pub width_m: u32,
    pub height_m: u32,
    /// The map's south-west corner, as a UTM easting and northing.
    pub west_m: i32,
    pub south_m: i32,
    /// The grid zone and band, such as `34U`.
    pub zone_band: String,
    /// Each 100 km square the map touches: its two letters, and its
    /// south-west corner's easting and northing.
    pub squares: Vec<Square>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Square {
    pub letters: String,
    pub e0: i32,
    pub n0: i32,
}

/// The seat's own side.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SideInfo {
    pub side: Side,
    /// Its name in the scenario, such as `NATO battle group`.
    pub name: String,
    /// Its ways on and off the map.
    pub ways: Vec<Way>,
}

/// A way on or off the map: one place, or a stretch of the edge.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Way {
    pub name: String,
    pub from: Spot,
    pub to: Spot,
}

/// A place on the map: metres east and north of its south-west corner,
/// to the decimetre, and its grid reference to 10 m.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Spot {
    pub x: f64,
    pub y: f64,
    pub grid: String,
}

/// An objective or a protected site.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Site {
    pub name: String,
    /// What it is, such as `police` or `church`.
    pub kind: String,
    pub tier: Tier,
    pub at: Spot,
}

/// What a side knows that changes as the world runs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct View {
    pub clock: Clock,
    pub light: Light,
    /// The weather in force: heavy rain, poor visibility, or neither.
    pub conditions: Vec<ConditionKind>,
    /// The side's own units, in the scenario's order.
    pub units: Vec<Unit>,
    /// The side's latest report of each enemy unit it has seen, by label.
    pub enemies: Vec<Enemy>,
    /// Who holds each objective, in the order of [`Snapshot::objectives`].
    pub holds: Vec<Hold>,
}

pub use olive_drab_sim::field::light::Light;

/// The world's clock.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Clock {
    /// Seconds since 00:00 on Day 1.
    pub now: u32,
    /// The same, as people read it: `D1 08:30`, or `D1 08:30:15`.
    pub time: String,
    /// The world has ended: nothing more will happen in it.
    pub ended: bool,
}

/// One of the side's own units.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Unit {
    pub id: String,
    pub name: String,
    /// Its unit type, such as `infantry` or `tank`.
    pub kind: String,
    pub status: Status,
    /// Where it stands. While it moves, where it set off from: `route`
    /// says where it is at each moment.
    pub at: Spot,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub route: Option<Route>,
    pub strength: Strength,
    pub readiness: Readiness,
    pub preparation: Preparation,
    pub posture: Posture,
    /// What it does while it stands still out of contact.
    pub stance: Stance,
    /// The contact it is in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contact: Option<u32>,
    /// Its standing instruction for contact.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on_contact: Option<Instruction>,
    /// When it comes onto the map, while it has not yet: seconds since
    /// 00:00 on Day 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arrives: Option<u32>,
    /// When and by which way it left the map, once it has.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub left: Option<Left>,
}

/// Whether a unit is on the map.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    OnMap,
    /// It has not come onto the map yet.
    Coming,
    /// It left the map: a formal withdrawal, after which it takes no
    /// further part.
    Left,
}

/// What a unit does while it stands still out of contact.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stance {
    Hold,
    Observe,
    Reorganize,
}

/// The move a unit is making.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Route {
    /// The order it carries out.
    pub order: String,
    /// Where the move ends.
    pub to: Spot,
    /// When it gets there, in seconds since 00:00 on Day 1.
    pub arrives: u32,
    /// Each point where the route starts, bends or changes pace, as
    /// `[seconds since 00:00 on Day 1, x, y]`. Between two points the
    /// unit moves in a straight line at an even pace.
    pub points: Vec<[f64; 3]>,
}

/// A standing instruction for contact.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Instruction {
    pub response: Response,
    /// Withdraw instead once the unit's strength falls to this.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub withdraw_at: Option<Strength>,
    /// Where to withdraw to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub withdraw_to: Option<Spot>,
}

/// A unit's departure from the map.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Left {
    /// Seconds since 00:00 on Day 1.
    pub at: u32,
    pub way: String,
}

/// A side's latest report of one enemy unit. It never says which unit
/// that is: the side knows it only by its own label.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Enemy {
    /// The side's own name for it, such as `enemy 3`.
    pub label: String,
    /// The middle of the square the report puts it in, in metres east
    /// and north of the map's south-west corner.
    pub x: f64,
    pub y: f64,
    /// The square's side, in metres: 10 when confirmed, 100 when
    /// reported, 1,000 when suspected.
    pub square_m: u32,
    /// The report's grid reference, as precise as the square: such as
    /// `FE 537 952`.
    pub grid: String,
    /// How sure the report was when it was made.
    pub sight: Sight,
    /// How sure it is now, allowing for its age.
    pub now: Sight,
    /// When the report was made, in seconds since 00:00 on Day 1.
    pub reported: u32,
    pub moving: bool,
    /// Whether any of the side's units has seen it within the last
    /// minute.
    pub in_view: bool,
}

/// Who holds an objective.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hold {
    pub holder: Side,
    /// Units of both sides stand on it.
    pub contested: bool,
}

/// What changed for a side since the last snapshot or update. Each list
/// holds only what changed: a unit or an enemy report replaces the one
/// with the same `id` or `label`, and a new one is added.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Update {
    pub clock: Clock,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub light: Option<Light>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conditions: Option<Vec<ConditionKind>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub units: Vec<Unit>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub enemies: Vec<Enemy>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub holds: Vec<HoldChange>,
    /// New log entries.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub log: Vec<LogEntry>,
}

/// An objective that changed hands, or started or stopped being
/// contested.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HoldChange {
    /// Its place in [`Snapshot::objectives`].
    pub objective: usize,
    #[serde(flatten)]
    pub hold: Hold,
}

/// One entry of the side's log: something that happened that the side
/// may know of.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LogEntry {
    /// Its number in the side's own log, from 1.
    pub seq: u64,
    /// The moment, in seconds since 00:00 on Day 1.
    pub at: u32,
    /// The same moment as text, such as `D1 08:30`.
    pub time: String,
    /// `public`, for both sides, or the side's own: `nato` or `russia`.
    pub to: String,
    /// The entry in words.
    pub text: String,
    /// The same entry as data: an object whose `type` names what
    /// happened, such as `report` or `contact_report`, with that event's
    /// fields.
    pub event: serde_json::Value,
}

impl View {
    /// Takes in an update, as a client does: the clock, and each thing
    /// that changed in place of the old one. The update's log is left
    /// for the caller.
    pub fn apply(&mut self, update: &Update) {
        self.clock = update.clock.clone();
        if let Some(light) = update.light {
            self.light = light;
        }
        if let Some(conditions) = &update.conditions {
            self.conditions = conditions.clone();
        }
        for unit in &update.units {
            match self.units.iter_mut().find(|u| u.id == unit.id) {
                Some(old) => *old = unit.clone(),
                None => self.units.push(unit.clone()),
            }
        }
        for enemy in &update.enemies {
            match self.enemies.iter_mut().find(|e| e.label == enemy.label) {
                Some(old) => *old = enemy.clone(),
                None => self.enemies.push(enemy.clone()),
            }
        }
        for change in &update.holds {
            if let Some(hold) = self.holds.get_mut(change.objective) {
                *hold = change.hold;
            }
        }
    }
}
