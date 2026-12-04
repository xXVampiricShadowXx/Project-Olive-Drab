// SPDX-License-Identifier: AGPL-3.0-or-later
//! One simple error type: a message a person can read.

use std::fmt;
use std::path::Path;

/// An error with a plain-language message, such as a bad scenario file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error(String);

impl Error {
    pub fn new(message: impl Into<String>) -> Self {
        Error(message.into())
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

impl From<olive_drab_terrain::Error> for Error {
    fn from(e: olive_drab_terrain::Error) -> Self {
        Error(e.to_string())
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
