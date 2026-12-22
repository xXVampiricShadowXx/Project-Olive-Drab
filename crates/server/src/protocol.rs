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
//! version; adding a field that clients may pass over does not. The
//! server passes over nothing: it refuses a message or a field it does
//! not know. So `welcome` lists what it takes beyond what version 1 began
//! with, [`TAKES`], and a client keeps the rest to itself.
//!
//! Everything a seat receives comes from its side's view of the world
//! ([`crate::view`]): what that side may know, and nothing else.

use olive_drab_sim::field::control::CannotTake;
use olive_drab_sim::field::recovery::HeldUp;
use olive_drab_sim::field::resume::Cause;
use olive_drab_sim::field::scenario::{ActionKind, AfterContact, OrderText};
use olive_drab_sim::field::situation::Apart;
use olive_drab_sim::field::stats::{Moves, Water};
use olive_drab_sim::field::summary::Finish;
use olive_drab_sim::judgment::Sight;
use olive_drab_sim::orders::Response;
use olive_drab_sim::rules::ConditionKind;
use olive_drab_sim::units::{Posture, Preparation, Readiness, Side, Strength};
use olive_drab_terrain::Tier;
use serde::{Deserialize, Serialize};

/// The protocol's version.
pub const PROTOCOL: u32 = 1;

/// What the server takes beyond what version 1 began with: the
/// `after_contact` of an order, orders to `instruct`, and the message
/// `preview`.
pub const TAKES: [&str; 3] = ["after_contact", "instruct", "preview"];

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
    /// Asks what an order would do, without giving it. The order and its
    /// `ref` are as in `order`.
    Preview {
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
        /// What it takes beyond what the version began with: [`TAKES`].
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        takes: Vec<String>,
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
    /// What the order asked about under this `ref` would do.
    Preview {
        #[serde(rename = "ref")]
        reference: u64,
        preview: Box<Preview>,
    },
    /// There is no preview under this `ref`: the order would be refused
    /// for this reason, or a newer question took this one's place.
    PreviewRefused {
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
    /// The types of the side's own units, and what each can do:
    /// [`Unit::kind`] names one.
    #[serde(default)]
    pub kinds: Vec<Kind>,
    /// The rules' numbers a player plans by.
    #[serde(default)]
    pub rules: Rules,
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
    /// What it is there to do, in words, if the scenario says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mission: Option<String>,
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

/// A type of unit, and what it can do.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Kind {
    /// Its key, such as `infantry`.
    pub id: String,
    /// What it is, such as `infantry platoon on foot`.
    pub name: String,
    pub moves: Moves,
    /// The water it crosses away from bridges and fords.
    pub water: Water,
    /// How far it sees a vehicle platoon that moves in the open by day,
    /// in clear weather, in metres.
    pub sight_m: f64,
    /// How far its weapons reach, in metres: 0 for a unit with none.
    pub weapon_m: f64,
    /// The width of ground it covers, in metres.
    pub footprint_m: f64,
    /// Whether it can take and hold an objective.
    pub holds_ground: bool,
}

/// The rules' numbers a player plans by. Every one is a placeholder in
/// the rules files, so a client should say what these say, not what it
/// remembers.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Rules {
    /// How near an objective a unit takes or holds it, in metres.
    pub hold_m: f64,
    /// How far a unit falls back when it gives ground or withdraws, in
    /// metres. A move that a contact paused doesn't go on either when the
    /// rest of its route passes this near an enemy unit.
    pub fall_back_m: f64,
    /// Minutes from one exchange of a contact to the next, and the same
    /// once units in it have come to close quarters.
    pub exchange_minutes: u32,
    pub close_exchange_minutes: u32,
    /// How long a contact goes on with nobody in it engaged, in seconds.
    pub lull_s: f64,
    /// A report loses a step of confidence each time it gets this much
    /// older, in minutes.
    pub stale_after_minutes: u32,
    /// A unit that observes sees this many times as far as one that
    /// holds, and one that reorganizes this share of it.
    pub observing: f64,
    pub reorganizing: f64,
    /// Minutes to a step of readiness for a unit that holds, and for one
    /// that reorganizes; and to a step of strength for one that is steady
    /// and reorganizes.
    pub holding_minutes: u32,
    pub reorganizing_minutes: u32,
    pub strength_minutes: u32,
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
    /// The open contacts the side's units are in, by number.
    #[serde(default)]
    pub contacts: Vec<Contact>,
    /// How the world went for the side, once it has ended.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<Summary>,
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
    /// Whether the world has begun. Until then its clock stands at its
    /// start, and the orders it takes count from there.
    #[serde(default = "yes")]
    pub begun: bool,
    /// Real seconds until it begins by itself. Absent once it has begun,
    /// and for a world that waits for its host to begin it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub begins_in_s: Option<u32>,
}

fn yes() -> bool {
    true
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
    /// What becomes of a move of its that a contact pauses. Absent when
    /// its order leaves that to the engine.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after_contact: Option<AfterContact>,
    /// When it comes onto the map, while it has not yet: seconds since
    /// 00:00 on Day 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arrives: Option<u32>,
    /// When and by which way it left the map, once it has.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub left: Option<Left>,
    /// Its order that waits to start: for its contact to end, for it to
    /// get where it is falling back to, or for the time the contact cost
    /// it to pass.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub waiting: Option<Waiting>,
    /// What became of its last order that a contact held up: until its next
    /// order or, for a move that went on, until the unit is there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interrupted: Option<Interrupted>,
    /// What it can count on to recover, while it has something to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recovery: Option<Recovery>,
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

/// A unit's order that waits to start.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Waiting {
    /// The order's name.
    pub order: String,
    pub action: ActionKind,
    /// Where a move goes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<Spot>,
    /// The way off the map an order to leave takes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
    /// Whether it is a move the contact paused, rather than an order
    /// given during the contact.
    #[serde(default)]
    pub paused: bool,
    /// Seconds it starts late once nothing else holds it up: the time the
    /// contact cost the unit so far.
    #[serde(default)]
    pub owes_s: u32,
    /// When it starts, once only that time holds it up: seconds since
    /// 00:00 on Day 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub starts: Option<u32>,
    /// What would become of it if the contact ended now, as far as the side
    /// knows; or, once it is certain, why it goes on. Absent when it simply
    /// starts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outlook: Option<Outlook>,
}

/// What becomes of an order that a contact held up.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Outlook {
    /// Whether it goes on, rather than close.
    pub goes_on: bool,
    pub cause: Cause,
    /// The cause in words, such as `its order says to wait`.
    pub why: String,
}

/// An order that a contact held up, once it was settled.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Interrupted {
    /// The order's name.
    pub order: String,
    pub action: ActionKind,
    /// Where a move goes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<Spot>,
    /// The way off the map an order to leave takes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
    /// When it was settled, in seconds since 00:00 on Day 1.
    pub at: u32,
    /// Whether it went on, rather than close, and why.
    #[serde(flatten)]
    pub outcome: Outlook,
}

/// What a unit that is worn down can count on to recover.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Recovery {
    /// Each step to come while nothing disturbs its rest, in order.
    #[serde(default)]
    pub steps: Vec<RecoveryStep>,
    /// What keeps it from recovering or, after these steps, from
    /// recovering the rest.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub held_up: Option<HeldUp>,
    /// Whether the world ends before the next step it would take.
    #[serde(default)]
    pub ends_first: bool,
}

/// A step of recovery: how the unit stands from then on.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct RecoveryStep {
    /// Seconds since 00:00 on Day 1.
    pub at: u32,
    pub readiness: Readiness,
    pub strength: Strength,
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
    /// Who saw it and how, such as `N1, 640 m to the south-east`, or
    /// `contact 3` for a report from the fighting.
    #[serde(default)]
    pub source: String,
    /// When the report was made, in seconds since 00:00 on Day 1.
    pub reported: u32,
    pub moving: bool,
    /// Whether any of the side's units has seen it within the last
    /// minute.
    pub in_view: bool,
}

/// Who holds an objective, and which of the side's units stand on it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hold {
    pub holder: Side,
    /// Units of both sides stand on it.
    pub contested: bool,
    /// The side's own units standing on it: near enough, and not moving.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub units: Vec<Standing>,
}

/// One of the side's units standing on an objective.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Standing {
    pub unit: String,
    /// Why it can't take the objective as it is, if it can't.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cannot_take: Option<CannotTake>,
}

/// An open contact that units of the side's are in: those whose
/// [`Unit::contact`] is its number.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Contact {
    pub id: u32,
    /// When it opened, in seconds since 00:00 on Day 1.
    pub opened: u32,
    /// When its next exchange resolves. Absent while an exchange that is
    /// due waits for units in the contact to be within reach again, and
    /// once the world has ended.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_exchange: Option<u32>,
    /// The enemy units the side takes to be in it, by its own labels.
    pub enemies: Vec<String>,
    /// The last exchange, once there was one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last: Option<Exchange>,
    /// The side's units near it that are not in it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub near: Vec<Near>,
}

/// An exchange of a contact, as the side knows it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Exchange {
    /// Its number in the contact, from 1.
    pub number: u32,
    /// Seconds since 00:00 on Day 1.
    pub at: u32,
    pub nato_roll: u8,
    pub russia_roll: u8,
    /// The side that had the edge. Absent when neither did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edge: Option<Edge>,
    /// The side's units that were in it.
    pub units: Vec<Fought>,
}

/// The edge a side had in an exchange: a clear one, or a narrow one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Edge {
    pub side: Side,
    pub clear: bool,
}

/// What one of the side's units did in an exchange.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Fought {
    pub unit: String,
    pub response: Response,
    /// What came of it for the unit, in words.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub effects: Vec<String>,
    /// What it did and what came of it, in plain words that follow its
    /// name, such as `withdrew under pressure: now shaken`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub plain: String,
    /// Why it found nowhere to fall back to, as far as the side knows, if
    /// it was to and stayed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub no_way_out: Option<String>,
}

/// One of the side's units near a contact it is not in.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Near {
    pub unit: String,
    /// The enemy unit in the contact that the side's reports put nearest
    /// it, by its label.
    pub enemy: String,
    /// Why it isn't fighting that enemy.
    pub apart: Apart,
}

/// How a world that has ended went for the side.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Summary {
    /// The result on the objectives. Absent where none are in play.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<DayResult>,
    /// What the side kept of its strength. Absent where units don't fight.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kept: Option<Kept>,
    /// What the enemy kept of its strength. Only told when one side won.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enemy_kept: Option<Kept>,
    /// What each of the side's units went through, in the order of
    /// [`View::units`].
    pub units: Vec<UnitDay>,
}

/// The result on the objectives, for the side.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DayResult {
    pub finish: Finish,
    /// The result in a few words, such as `Your side won`.
    pub title: String,
    /// Why, in a sentence or two.
    pub why: String,
    /// The secondary conditions, a sentence each.
    pub conditions: Vec<String>,
    /// Who holds how many objectives, primary first.
    pub tiers: Vec<TierHeld>,
    /// The objectives that changed hands, by tier, then in the order they
    /// first did.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub changed: Vec<ChangedHands>,
}

/// Strength points: a fresh unit has the most, and a broken one none.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Kept {
    pub points: u32,
    /// What all of the side's units have when fresh.
    pub of: u32,
}

/// Who holds how many objectives of a tier.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TierHeld {
    pub tier: Tier,
    pub total: u32,
    /// The side itself.
    pub held: u32,
    pub enemy: u32,
    /// How many of them, whoever holds them, are contested.
    pub contested: u32,
}

/// An objective that changed hands.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChangedHands {
    /// Its place in [`Snapshot::objectives`].
    pub objective: usize,
    /// When it did, such as `lost at 12:06, taken back at 17:07`.
    pub how: String,
}

/// What one of the side's units went through.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnitDay {
    pub unit: String,
    /// The contacts it fought in, and the exchanges it was in.
    pub contacts: usize,
    pub exchanges: usize,
    /// Steps of strength it lost, and those it got back.
    pub lost: u32,
    pub regained: u32,
    /// How far it moved on the map, in metres.
    pub moved_m: u32,
}

/// What an order would do, as far as the unit's side knows. It holds for
/// the moment it was asked: the world runs on.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Preview {
    pub starts: Starts,
    /// For an order that starts [`Starts::OnceBack`], when the unit is
    /// there: seconds since 00:00 on Day 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub starts_at: Option<u32>,
    /// Where the unit sets off from, or stands.
    pub from: Spot,
    /// Why the order would come back, if it would.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub comes_back: Option<String>,
    /// The move it would make. Absent for an order to stand, or for new
    /// instructions alone, for one that would come back, and for a unit
    /// that is where the order sends it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub route: Option<PlannedRoute>,
    /// Whether it is a move, and the unit is there already.
    #[serde(default)]
    pub there: bool,
    /// How far from where the order sends it the unit ends, in metres, when
    /// it can get no nearer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub short_by_m: Option<f64>,
    /// The objectives it would stand on then, by their places in
    /// [`Snapshot::objectives`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub objectives: Vec<usize>,
    /// Why it couldn't take them, if it couldn't.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cannot_take: Option<CannotTake>,
    /// Where it would fall back to if it had to: from where it stands while
    /// it is in a contact, and otherwise from where the order takes it.
    /// Absent when the question doesn't arise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fall_back: Option<FallBack>,
    /// For an order to stand, what the unit could count on to recover by
    /// it. Absent when it has nothing to recover, and while it is in a
    /// contact that it isn't falling back from, since nobody knows when
    /// that ends.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recovery: Option<Recovery>,
}

/// When an order starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Starts {
    /// At once.
    Now,
    /// Once the unit's contact ends.
    AfterContact,
    /// Once the unit has got where it is falling back to.
    OnceBack,
}

/// The route a move would take.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlannedRoute {
    /// Where it ends.
    pub to: Spot,
    pub length_m: f64,
    /// How long it takes, in seconds.
    pub takes_s: u32,
    /// Each point where the route starts, bends or changes pace, as
    /// `[seconds since the unit set off, x, y]`.
    pub points: Vec<[f64; 3]>,
    /// The ground it mostly covers, such as `2.1 km on road 653`.
    pub ground: String,
    /// Each river or lake it crosses and how, in order, such as `crosses
    /// the Marycha by the bridge on road 653`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub crossings: Vec<String>,
    /// The enemy units it passes within [`Rules::fall_back_m`] of, where
    /// the side's reports put them, in the order it passes them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub passes: Vec<Passing>,
}

/// An enemy unit that a route passes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Passing {
    /// The side's own label for it.
    pub enemy: String,
    /// How near the route comes to where the side's report puts it, in
    /// metres.
    pub m: f64,
}

/// Where a unit would fall back to.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FallBack {
    pub from: Spot,
    /// Where it would go. Absent when nowhere is safe.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<Spot>,
    /// The way there, as in [`PlannedRoute::points`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub points: Vec<[f64; 3]>,
    /// Why there, or why nowhere is safe, in words.
    pub why: String,
}

/// What changed for a side since the last snapshot or update. Each list
/// holds only what changed: a unit or an enemy report replaces the one
/// with the same `id` or `label`, and a new one is added. `contacts`,
/// once anything in it changed, is the whole new list.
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contacts: Option<Vec<Contact>>,
    /// Once, when the world ends.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<Summary>,
    /// New log entries.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub log: Vec<LogEntry>,
}

/// An objective that changed hands, started or stopped being contested,
/// or has other units of the side's on it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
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
    /// The same in plain words for a player, from the side's own point of
    /// view. Empty when another entry of the same moment tells it, as an
    /// exchange's tells what came of it for each unit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plain: Option<String>,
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
                *hold = change.hold.clone();
            }
        }
        if let Some(contacts) = &update.contacts {
            self.contacts = contacts.clone();
        }
        if let Some(summary) = &update.summary {
            self.summary = Some(summary.clone());
        }
    }
}
