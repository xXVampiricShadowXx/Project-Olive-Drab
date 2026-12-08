// SPDX-License-Identifier: AGPL-3.0-or-later
//! The resolution aid: one six-sided die per side, read through that side's
//! uncertainty band, then compared.
//!
//! From steps 4 to 6 of "Transparent GM resolution sequence" in
//! `docs/reference/prototype/contact-and-combat.md`:
//!
//! - 1-2 is a poor result, 3-4 mixed, 5-6 strong.
//! - A favorable band reads one step better and an unfavorable band one
//!   step worse, capped at poor and strong. No number is ever added to the
//!   die itself.
//! - Strong against poor is a clear edge. Strong against mixed, or mixed
//!   against poor, is a narrow edge. Matching results are an equal exchange.
//!
//! Rolls are reproducible. Each roll is a hash of the scenario's seed, the
//! contact, the exchange number and the side, so the same scenario and seed
//! always roll the same numbers, and a change somewhere else in the day
//! does not shift the rolls of an unrelated contact.

use std::cmp::Ordering;

use serde::Serialize;

use crate::rules::DiceBands;
use crate::units::Side;

/// The scenario's dice.
#[derive(Clone, Copy, Debug)]
pub struct Dice {
    seed: u64,
}

impl Dice {
    pub fn new(seed: u64) -> Dice {
        Dice { seed }
    }

    /// One six-sided die for `side` in exchange `exchange` of contact
    /// `contact`.
    pub fn d6(&self, contact: u32, exchange: u32, side: Side) -> u8 {
        let side_bits: u64 = match side {
            Side::Nato => 1,
            Side::Russia => 2,
        };
        let moment = (u64::from(contact) << 32) | u64::from(exchange);
        let key = mix(mix(mix(self.seed) ^ moment) ^ side_bits);
        // 2^64 is not a multiple of 6, but the bias is about one in 10^18.
        (key % 6) as u8 + 1
    }
}

/// SplitMix64's mixing function: a fast, well-spread hash of a 64-bit
/// number.
pub(crate) fn mix(x: u64) -> u64 {
    let mut z = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// A side's result category.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Category {
    Poor,
    Mixed,
    Strong,
}

impl Category {
    pub fn from_roll(roll: u8, bands: &DiceBands) -> Category {
        if roll <= bands.poor_max {
            Category::Poor
        } else if roll <= bands.mixed_max {
            Category::Mixed
        } else {
            Category::Strong
        }
    }

    /// Reads the category through a band, capped at poor and strong.
    pub fn shifted(self, band: Band) -> Category {
        match (band, self) {
            (Band::Favorable, Category::Poor) => Category::Mixed,
            (Band::Favorable, _) => Category::Strong,
            (Band::Unfavorable, Category::Strong) => Category::Mixed,
            (Band::Unfavorable, _) => Category::Poor,
            (Band::Even, c) => c,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Category::Poor => "poor",
            Category::Mixed => "mixed",
            Category::Strong => "strong",
        }
    }
}

/// A side's uncertainty band for one exchange.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Band {
    Unfavorable,
    Even,
    Favorable,
}

impl Band {
    pub fn label(self) -> &'static str {
        match self {
            Band::Unfavorable => "unfavorable",
            Band::Even => "even",
            Band::Favorable => "favorable",
        }
    }
}

/// The outcome relationship between the two sides' results.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "side", rename_all = "snake_case")]
pub enum Relationship {
    ClearEdge(Side),
    NarrowEdge(Side),
    Equal,
}

impl Relationship {
    pub fn compare(nato: Category, russia: Category) -> Relationship {
        let (winner, high, low) = match nato.cmp(&russia) {
            Ordering::Equal => return Relationship::Equal,
            Ordering::Greater => (Side::Nato, nato, russia),
            Ordering::Less => (Side::Russia, russia, nato),
        };
        if high == Category::Strong && low == Category::Poor {
            Relationship::ClearEdge(winner)
        } else {
            Relationship::NarrowEdge(winner)
        }
    }

    /// How the exchange went for one side.
    pub fn for_side(self, side: Side) -> SideOutcome {
        match self {
            Relationship::Equal => SideOutcome::Equal,
            Relationship::ClearEdge(s) if s == side => SideOutcome::WonClear,
            Relationship::ClearEdge(_) => SideOutcome::LostClear,
            Relationship::NarrowEdge(s) if s == side => SideOutcome::WonNarrow,
            Relationship::NarrowEdge(_) => SideOutcome::LostNarrow,
        }
    }

    pub fn label(self) -> String {
        match self {
            Relationship::ClearEdge(s) => format!("clear edge for {s}"),
            Relationship::NarrowEdge(s) => format!("narrow edge for {s}"),
            Relationship::Equal => "equal exchange".to_string(),
        }
    }
}

/// One side's view of an exchange's relationship.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SideOutcome {
    WonClear,
    WonNarrow,
    Equal,
    LostNarrow,
    LostClear,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bands() -> DiceBands {
        DiceBands {
            poor_max: 2,
            mixed_max: 4,
        }
    }

    #[test]
    fn rolls_are_fair_and_reproducible() {
        let dice = Dice::new(7);
        let mut counts = [0u32; 6];
        for contact in 0..100 {
            for exchange in 0..60 {
                for side in Side::BOTH {
                    let roll = dice.d6(contact, exchange, side);
                    assert!((1..=6).contains(&roll));
                    counts[usize::from(roll - 1)] += 1;
                }
            }
        }
        // 12,000 rolls: each face should land near 2,000.
        for c in counts {
            assert!((1_800..2_200).contains(&c), "{counts:?}");
        }
        assert_eq!(dice.d6(3, 1, Side::Nato), Dice::new(7).d6(3, 1, Side::Nato));
    }

    #[test]
    fn categories_follow_the_die_bands() {
        let b = bands();
        let read: Vec<Category> = (1..=6).map(|r| Category::from_roll(r, &b)).collect();
        use Category::*;
        assert_eq!(read, [Poor, Poor, Mixed, Mixed, Strong, Strong]);
        assert_eq!(Strong.shifted(Band::Favorable), Strong, "capped at strong");
        assert_eq!(Poor.shifted(Band::Unfavorable), Poor, "capped at poor");
        assert_eq!(Mixed.shifted(Band::Favorable), Strong);
        assert_eq!(Mixed.shifted(Band::Unfavorable), Poor);
    }

    #[test]
    fn relationships_match_the_mapping() {
        use Category::*;
        assert_eq!(
            Relationship::compare(Strong, Poor),
            Relationship::ClearEdge(Side::Nato)
        );
        assert_eq!(
            Relationship::compare(Mixed, Strong),
            Relationship::NarrowEdge(Side::Russia)
        );
        assert_eq!(
            Relationship::compare(Mixed, Poor),
            Relationship::NarrowEdge(Side::Nato)
        );
        assert_eq!(Relationship::compare(Poor, Poor), Relationship::Equal);
        assert_eq!(
            Relationship::ClearEdge(Side::Nato).for_side(Side::Russia),
            SideOutcome::LostClear
        );
    }
}
