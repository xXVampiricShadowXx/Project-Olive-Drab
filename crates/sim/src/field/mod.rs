// SPDX-License-Identifier: AGPL-3.0-or-later
//! # Free movement on a terrain map
//!
//! The engine on a real map instead of sectors: units stand anywhere,
//! located by grid reference, and move continuously over the ground. How
//! fast a unit moves comes from its own stats, the ground under it, the
//! slope and the weather; where it can go comes from the rule owner's
//! crossing rules. Routes are found the way a navigation app finds them.
//!
//! Units see each other from a distance, over the real ground, and fight
//! by the sector rules' contact procedure: its response windows, band,
//! dice, consequences and default responses are kept, and read their
//! inputs off the map. Only when a contact starts (J1), who sees whom
//! (J2) and where a unit falls back to (J6) are rebuilt for the map. A
//! scenario can turn sight and contact off (`contact = false`), to test
//! movement alone. The sector engine in the rest of this crate is
//! untouched.
//!
//! Where units fight, they fight for the map's tiered objectives, which
//! NATO holds at the start, and the day ends with a result on them. Each
//! side has ways on and off the map, on its edge: units come onto the map
//! by them during the day, and leave it by them in a formal withdrawal.
//! Out of contact, units hold, observe or reorganize, and get back their
//! readiness and strength.
//!
//! ## How a run works
//!
//! 1. A [`Scenario`] file names the terrain map, the stats file, the
//!    sides with their ways on and off the map, the units with their
//!    types, grid references and when they come onto the map, the
//!    weather, the date of Day 1 for day and night, and a script of
//!    timed orders, with standing instructions for contact.
//! 2. [`World::from_scenario`] places the units and schedules the script.
//! 3. [`World::run`] jumps from one scheduled moment to the next, to the
//!    second: an order arrives, a unit reaches a river crossing, a unit
//!    arrives, a unit comes onto the map, a response window closes, an
//!    exchange is due, a resting unit recovers a step. While a unit
//!    moves, an enemy is in view or a contact is open, units look about
//!    them every [`world::LOOK_EVERY_S`] seconds. In between, each unit's
//!    position is worked out from its route, so it can be asked for at
//!    any moment. After each moment, the engine works out who holds each
//!    objective. Orders can also come while the world runs, at any
//!    second: [`World::give`] checks one and carries it out that second.
//! 4. At the end, or earlier when a side can no longer field a force, it
//!    gives the day's result on the objectives.
//!
//! A world can run for days. Between moments, [`World::stuck`] lists
//! anything in it that nothing due would ever move on, such as a move
//! with no end or a contact with no next exchange: a check on the
//! engine, which the tests run through a whole week.
//!
//! ## Where each rule lives
//!
//! | Rule | Module |
//! |---|---|
//! | Unit and terrain stats, S1 to S13 | [`stats`], numbers in `data/rules/stats.toml` |
//! | Day and night from the real sun (L1) | [`light`] |
//! | Crossing rules: bridges, footbridges, fords, rivers and lakes | [`costmap`] |
//! | Routes, slope and the time a move takes | [`route`] |
//! | Who sees whom (J2) | [`sight`] |
//! | Each side's reports and picture of the enemy | [`picture`] |
//! | When a contact starts (J1), and its exchanges | [`contact`] |
//! | Where a unit falls back to (J6) | [`retreat`] |
//! | What becomes of a move that a contact held up | [`resume`] |
//! | Objectives, who holds them, the day's result, fire on protected sites (C1 to C5) | [`control`] |
//! | Recovery out of contact: readiness and strength (S13) | [`recovery`] |
//! | Scenario files on a terrain map, and each side's ways on and off it | [`scenario`] |
//! | A side's open contacts, and what its units wait to do, as its commander may know them | [`situation`] |
//! | What an order would do, before it is given | [`preview`] |
//! | Orders, moving units, coming onto the map and leaving it, looking about, how closely units watch (S12) | [`world`] |
//! | The event log, and who may see each entry | [`log`] |
//! | The log in plain words, for a side's commander | [`plain`] |
//! | How a world that has ended went for a side | [`summary`] |
//! | Saving a world as its orders, and playing it again | [`journal`] |
//! | Whether anything in a world is stuck: a check on the engine, not a rule | [`stuck`] |

pub mod contact;
pub mod control;
pub mod costmap;
pub mod journal;
pub mod light;
pub mod log;
pub mod picture;
pub mod plain;
pub mod preview;
pub mod recovery;
pub mod resume;
pub mod retreat;
pub mod route;
pub mod scenario;
pub mod sight;
pub mod situation;
pub mod stats;
pub mod stuck;
pub mod summary;
pub mod world;

#[cfg(test)]
mod testmap;

pub use scenario::Scenario;
pub use world::World;
