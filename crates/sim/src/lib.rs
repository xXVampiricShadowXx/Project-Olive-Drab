// SPDX-License-Identifier: AGPL-3.0-or-later
//! # Olive Drab rules engine
//!
//! Today's prototype rules, from `docs/reference/prototype/`, as a
//! deterministic simulation. The engine plays the game master: it keeps the
//! true state of the world, runs every timer, opens and resolves contacts,
//! sends each side only the reports it could know, and writes everything to
//! one event log.
//!
//! ## How a run works
//!
//! 1. A [`Scenario`] file names the map, the rule tables, the sides, the
//!    units and a script of timed orders.
//! 2. [`World::from_scenario`] places the units and schedules the script.
//! 3. [`World::run`] jumps from one scheduled moment to the next, to the
//!    second: an order arrives, a unit enters a sector, a response window
//!    closes. It never ticks through the time in between.
//! 4. Once everything due at a moment has happened, the engine checks for
//!    contact, updates what each side can see, and recomputes control.
//! 5. At the scenario's end time it makes the final control check.
//!
//! The same scenario and seed always produce the same event log, roll for
//! roll, so any run can be replayed and audited.
//!
//! ## Where each rule lives
//!
//! | Rule | Module |
//! |---|---|
//! | Scenario clock | [`clock`] |
//! | Map, terrain and adjacency | [`map`] |
//! | Movement aid and routes | [`movement`] |
//! | Orders, steps and standing contact instructions | [`orders`] |
//! | Unit states | [`units`] |
//! | Contact triggers, response windows and the resolution sequence | [`contact`] |
//! | Observation and reports | [`observe`] |
//! | Control pairs and town control | [`control`] |
//! | Dice | [`dice`] |
//! | Every GM judgment call, as a placeholder formula | [`judgment`] |
//! | The event log | [`events`] |
//!
//! Free movement, sight and contact on a real terrain map, located by
//! grid reference instead of sectors, live in [`field`].

pub mod clock;
pub mod contact;
pub mod control;
pub mod dice;
pub mod events;
pub mod field;
pub mod judgment;
pub mod map;
pub mod movement;
pub mod observe;
pub mod orders;
pub mod rules;
pub mod scenario;
pub mod units;
pub mod world;

mod error;
#[cfg(test)]
mod testutil;

pub use error::{Error, Result};
pub use scenario::Scenario;
pub use world::{GameResult, Outcome, World};
