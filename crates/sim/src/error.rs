// SPDX-License-Identifier: AGPL-3.0-or-later
//! One simple error type: a message a person can read.

use std::fmt;
use std::path::Path;

/// An error with a plain-language message, such as a bad scenario file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    message: String,
    changed_history: bool,
}

impl Error {
    pub fn new(message: impl Into<String>) -> Self {
        Error {
            message: message.into(),
            changed_history: false,
        }
    }

    /// The error for a world whose journal no longer plays out as it did.
    pub fn changed_history(message: impl Into<String>) -> Self {
        Error {
            message: message.into(),
            changed_history: true,
        }
    }

    /// Whether a world's history changed since it ran, which whoever opens
    /// the world can accept: see [`crate::field::journal::replay`].
    pub fn is_changed_history(&self) -> bool {
        self.changed_history
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Error {}

impl From<olive_drab_terrain::Error> for Error {
    fn from(e: olive_drab_terrain::Error) -> Self {
        Error::new(e.to_string())
    }
}

pub type Result<T> = std::result::Result<T, Error>;

/// Reads a whole text file, naming the file if it fails.
pub(crate) fn read_file(path: &Path) -> Result<String> {
    std::fs::read_to_string(path)
        .map_err(|e| Error::new(format!("could not read {}: {e}", path.display())))
}

/// Parses TOML into `T`, naming the file if it fails.
pub(crate) fn parse_toml<T: serde::de::DeserializeOwned>(text: &str, path: &Path) -> Result<T> {
    toml::from_str(text).map_err(|e| Error::new(format!("{}: {e}", path.display())))
}
