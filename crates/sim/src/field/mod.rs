// SPDX-License-Identifier: AGPL-3.0-or-later
//! # Free movement on a terrain map
//!
//! The engine on a real map instead of sectors: units stand anywhere,
//! located by grid reference, and move continuously over the ground. How
//! fast a unit moves comes from its own stats, the ground under it, the
//! slope and the weather; where it can go comes from the rule owner's
//! crossing rules. Routes are found the way a navigation app finds them.
//!
//! The sector engine in the rest of this crate is untouched. Sight and
//! contact on a terrain map come in the next step of the plan, so units
//! here move but do not yet see or fight each other.
//!
//! ## How a run works
//!
//! 1. A [`Scenario`] file names the terrain map, the stats file, the
//!    sides, the units with their types and grid references, the weather
//!    and a script of timed orders.
//! 2. [`World::from_scenario`] places the units and schedules the script.
//! 3. [`World::run`] jumps from one scheduled moment to the next, to the
//!    second: an order arrives, a unit reaches a river crossing, a unit
//!    arrives. In between, each unit's position is worked out from its
//!    route, so it can be asked for at any moment.
//!
//! ## Where each rule lives
//!
//! | Rule | Module |
//! |---|---|
//! | Unit and terrain stats, S1 to S6 | [`stats`], numbers in `data/rules/stats.toml` |
//! | Crossing rules: bridges, footbridges, fords, rivers and lakes | [`costmap`] |
//! | Routes, slope and the time a move takes | [`route`] |
//! | Scenario files on a terrain map | [`scenario`] |
//! | Orders, moving units and the event log | [`world`] |

pub mod costmap;
pub mod route;
pub mod scenario;
pub mod stats;
pub mod world;

#[cfg(test)]
mod testmap;

pub use scenario::Scenario;
pub use world::World;
