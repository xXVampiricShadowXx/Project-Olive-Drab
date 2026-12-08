// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Olive Drab world server: it runs one world for its players, each
//! in a seat on one side, and tells each seat only what its side may
//! know.
//!
//! | Module | What it holds |
//! |---|---|
//! | [`protocol`] | The messages between the server and its clients, and the protocol's version |
//! | [`view`] | What each side may know of the world, and the feed that tells a seat of it |

pub mod protocol;
pub mod view;
