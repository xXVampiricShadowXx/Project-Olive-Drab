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
//! ## How a run works
//!
//! 1. A [`Scenario`] file names the terrain map, the stats file, the
//!    sides, the units with their types and grid references, the weather
//!    and a script of timed orders, with standing instructions for
//!    contact.
//! 2. [`World::from_scenario`] places the units and schedules the script.
//! 3. [`World::run`] jumps from one scheduled moment to the next, to the
//!    second: an order arrives, a unit reaches a river crossing, a unit
//!    arrives, a response window closes, an exchange is due. While a unit
//!    moves or an enemy is in view, units look about them every
//!    [`world::LOOK_EVERY_S`] seconds. In between, each unit's position
//!    is worked out from its route, so it can be asked for at any moment.
//!
//! ## Where each rule lives
//!
//! | Rule | Module |
//! |---|---|
//! | Unit and terrain stats, S1 to S9 | [`stats`], numbers in `data/rules/stats.toml` |
//! | Crossing rules: bridges, footbridges, fords, rivers and lakes | [`costmap`] |
//! | Routes, slope and the time a move takes | [`route`] |
//! | Who sees whom (J2) | [`sight`] |
//! | Each side's reports and picture of the enemy | [`picture`] |
//! | When a contact starts (J1), its exchanges, falling back (J6) | [`contact`] |
//! | Scenario files on a terrain map | [`scenario`] |
//! | Orders, moving units and looking about | [`world`] |
//! | The event log, and who may see each entry | [`log`] |

pub mod contact;
pub mod costmap;
pub mod log;
pub mod picture;
pub mod route;
pub mod scenario;
pub mod sight;
pub mod stats;
pub mod world;

#[cfg(test)]
mod testmap;

pub use scenario::Scenario;
pub use world::World;
