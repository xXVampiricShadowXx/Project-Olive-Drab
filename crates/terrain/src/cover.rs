// SPDX-License-Identifier: AGPL-3.0-or-later
//! Ground cover: what covers the ground in each raster cell.
//!
//! The cover raster stores one byte per cell. The low bits hold a
//! [`Cover`] code; [`WET`] is set on top of it where the ground is marshy
//! or under reeds, which can happen under any land cover.

use serde::{Deserialize, Serialize};

/// Set on a cell's code where the ground is wet: marsh, bog or reeds.
pub const WET: u8 = 0x80;

/// The colour that marks wet ground on a map: a cell's colour is the
/// mean of its cover's colour and this. See [`colour_of`].
pub const WET_TINT: [u8; 3] = [150, 200, 190];

/// The colour of a cell's code on a map: its cover's colour, tinted where
/// the ground is wet. A code no cover has gets [`Cover::None`]'s.
pub fn colour_of(code: u8) -> [u8; 3] {
    let mut rgb = Cover::from_code(code).unwrap_or(Cover::None).colour();
    if code & WET != 0 {
        for (v, tint) in rgb.iter_mut().zip(WET_TINT) {
            *v = ((u16::from(*v) + u16::from(tint)) / 2) as u8;
        }
    }
    rgb
}

/// What covers the ground in a cell, from the land cover of the 1:10,000
/// topographic database (BDOT10k), which divides all land into such
/// areas, with buildings and water drawn on top.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[repr(u8)]
pub enum Cover {
    /// No data: outside the mapped land.
    None = 0,
    /// Fields, meadows and pasture.
    Open = 1,
    /// Orchards, plantations and allotment gardens.
    Orchard = 2,
    /// Scrub and bushes.
    Scrub = 3,
    /// Forest, copses and stands of trees.
    Woods = 4,
    /// Built-up land: yards and gardens between buildings.
    Built = 5,
    /// Squares, yards with a hard surface and ground under technical
    /// installations.
    Paved = 6,
    /// A building's footprint.
    Building = 7,
    /// Flowing water: a river wide enough to be mapped as an area.
    River = 8,
    /// Standing water: lakes and ponds.
    Lake = 9,
    /// Pits and spoil heaps.
    Pit = 10,
}

impl Cover {
    /// Every cover, in code order.
    pub const ALL: [Cover; 11] = [
        Cover::None,
        Cover::Open,
        Cover::Orchard,
        Cover::Scrub,
        Cover::Woods,
        Cover::Built,
        Cover::Paved,
        Cover::Building,
        Cover::River,
        Cover::Lake,
        Cover::Pit,
    ];

    /// The cover a cell's byte holds, ignoring [`WET`]. `None` for a code
    /// no cover has.
    pub fn from_code(code: u8) -> Option<Cover> {
        Cover::ALL.get(usize::from(code & !WET)).copied()
    }

    /// The code stored in the raster.
    pub fn code(self) -> u8 {
        self as u8
    }

    /// True for rivers and lakes.
    pub fn is_water(self) -> bool {
        matches!(self, Cover::River | Cover::Lake)
    }

    /// The cover's colour on a map: the map builder's preview and the
    /// desktop client draw the ground in these colours, so the two
    /// always look alike.
    pub fn colour(self) -> [u8; 3] {
        match self {
            Cover::None => [255, 255, 255],
            Cover::Open => [240, 240, 212],
            Cover::Orchard => [214, 230, 168],
            Cover::Scrub => [196, 220, 158],
            Cover::Woods => [146, 192, 126],
            Cover::Built => [234, 222, 208],
            Cover::Paved => [214, 210, 204],
            Cover::Building => [104, 92, 86],
            Cover::River => [116, 172, 222],
            Cover::Lake => [148, 196, 236],
            Cover::Pit => [222, 204, 168],
        }
    }

    /// A short name for reports, such as `woods`.
    pub fn label(self) -> &'static str {
        match self {
            Cover::None => "no data",
            Cover::Open => "open",
            Cover::Orchard => "orchard",
            Cover::Scrub => "scrub",
            Cover::Woods => "woods",
            Cover::Built => "built-up",
            Cover::Paved => "paved",
            Cover::Building => "building",
            Cover::River => "river",
            Cover::Lake => "lake",
            Cover::Pit => "pit",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_round_trip_and_ignore_the_wet_flag() {
        for cover in Cover::ALL {
            assert_eq!(Cover::from_code(cover.code()), Some(cover));
            assert_eq!(Cover::from_code(cover.code() | WET), Some(cover));
        }
        assert_eq!(Cover::from_code(11), None);
    }

    #[test]
    fn wet_ground_is_tinted() {
        assert_eq!(colour_of(Cover::Open.code()), [240, 240, 212]);
        assert_eq!(colour_of(Cover::Open.code() | WET), [195, 220, 201]);
        assert_eq!(colour_of(11), Cover::None.colour());
    }
}
