// SPDX-License-Identifier: AGPL-3.0-or-later
//! The replay viewer: plays a run back on the map, in the replay page.
//!
//! The command line writes a run's replay as one web page holding the map,
//! the run's data and this viewer, built for WebAssembly by the command
//! line's `build.rs`. A small loader in the page, `replay.html`, starts the
//! viewer with the data and the map's size on screen, passes it every
//! click, key, drag and animation frame, and applies the changes it sends
//! back (see [`ops`]). Everything the page shows is worked out here.
//!
//! The viewer has no dependencies, so the build script can compile it with
//! rustc alone. Natively it is an ordinary library: the tests drive it
//! through [`App`] and read the changes it sends.

mod app;
mod data;
mod draw;
pub mod json;
pub mod ops;
mod page;
mod text;
#[cfg(target_arch = "wasm32")]
mod web;

pub use app::App;
