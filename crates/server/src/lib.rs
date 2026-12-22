// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Olive Drab world server: it runs one world for its players, each
//! in a seat on one side, and tells each seat only what its side may
//! know.
//!
//! | Module | What it holds |
//! |---|---|
//! | [`protocol`] | The messages between the server and its clients, and the protocol's version |
//! | [`view`] | What each side may know of the world, and the feed that tells a seat of it |
//! | [`folder`] | A world's folder: its scenario, its journal and its lock, and resuming the world from them |
//! | [`seats`] | The seats, and the invite codes and tokens that take them |
//! | [`serve`] | The server itself: the world's thread and a thread for each connection |
//! | [`client`] | A connection to a server, as a client makes it |
//! | [`bot`] | A bot that plays a seat, for tests and for trying a world out |

use std::fmt;
use std::io;

pub mod bot;
pub mod client;
pub mod folder;
pub mod protocol;
pub mod seats;
pub mod serve;
pub mod view;

/// What went wrong, in words.
#[derive(Debug)]
pub struct Error {
    text: String,
    changed_history: bool,
}

impl Error {
    pub fn new(text: impl Into<String>) -> Error {
        Error {
            text: text.into(),
            changed_history: false,
        }
    }

    /// Whether a world's history changed since it ran, so that opening it
    /// takes someone's word that it may play out as it now does.
    pub fn is_changed_history(&self) -> bool {
        self.changed_history
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text)
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(e: io::Error) -> Error {
        Error::new(e.to_string())
    }
}

impl From<olive_drab_sim::Error> for Error {
    fn from(e: olive_drab_sim::Error) -> Error {
        Error {
            changed_history: e.is_changed_history(),
            ..Error::new(e.to_string())
        }
    }
}

pub type Result<T> = std::result::Result<T, Error>;

/// What this program calls itself to the other end of a connection, such
/// as `olive-drab 0.1.0`.
pub fn program() -> String {
    format!("olive-drab {}", env!("CARGO_PKG_VERSION"))
}
