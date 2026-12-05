// SPDX-License-Identifier: AGPL-3.0-or-later
//! PLACEHOLDER formulas for the calls the prototype rules leave to the game
//! master's judgment.
//!
//! **None of these formulas is a decided rule.** The prototype is run by a
//! human GM who makes these calls by judgment. A server has no GM, so each
//! call needs a written formula. Every formula here was proposed with the
//! first rules-engine pull request, for the rule owner to accept, change or
//! replace. The numbers they use live in `data/rules/judgment.toml`.
//!
//! | Label | The call | Where the rules leave it to the GM |
//! |---|---|---|
//! | J1 | When a sighting becomes a contact | "Contact triggers" (code in [`crate::contact`]) |
//! | J2 | How sure a sighting is, and when it goes stale | "Information and report flow" |
//! | J3 | The uncertainty band | Steps 3 and 4 of the resolution sequence |
//! | J4 | Which consequences follow an exchange | Step 7 and the outcome guide |
//! | J5 | The response when a deadline passes with no instruction | "Flexible attention and response deadlines" |
//! | J6 | The safest sector to fall back to | Withdrawals and giving ground |
//!
//! The rule references are to `docs/reference/prototype/contact-and-combat.md`.

use std::cmp::Ordering;
use std::collections::BTreeSet;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::Result;
use crate::dice::{Band, SideOutcome};
use crate::error::{parse_toml, read_file};
use crate::map::{Map, SectorId, Terrain};
use crate::movement::travel_minutes;
use crate::orders::Response;
use crate::rules::MovementTimes;
use crate::units::{Preparation, Readiness, Side, Strength};

/// The placeholder values, loaded from `data/rules/judgment.toml`.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Judgment {
    pub observation: ObservationRules,
    pub band: BandRules,
    pub consequences: ConsequenceRules,
}

impl Judgment {
    pub fn load(path: &Path) -> Result<Judgment> {
        parse_toml(&read_file(path)?, path)
    }
}

// ---------------------------------------------------------------------
// J2: sightings
// ---------------------------------------------------------------------

/// How sure a side is of an enemy: the report confidence labels, plus
/// "nothing seen".
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Sight {
    #[serde(rename = "none")]
    Nothing,
    Suspected,
    Reported,
    Confirmed,
}

impl Sight {
    fn from_level(level: i32) -> Sight {
        match level {
            i32::MIN..=0 => Sight::Nothing,
            1 => Sight::Suspected,
            2 => Sight::Reported,
            _ => Sight::Confirmed,
        }
    }

    /// More certain by `steps`, up to confirmed.
    pub fn up(self, steps: u8) -> Sight {
        Sight::from_level(self as i32 + i32::from(steps))
    }

    /// Less certain by `steps`, down to nothing.
    pub fn down(self, steps: u32) -> Sight {
        Sight::from_level(self as i32 - steps.min(8) as i32)
    }

    pub fn label(self) -> &'static str {
        match self {
            Sight::Nothing => "none",
            Sight::Suspected => "suspected",
            Sight::Reported => "reported",
            Sight::Confirmed => "confirmed",
        }
    }
}

/// One sight level per terrain category.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TerrainSight {
    pub open: Sight,
    pub road: Sight,
    pub broken: Sight,
    pub woods: Sight,
    pub built: Sight,
}

impl TerrainSight {
    pub fn get(&self, terrain: Terrain) -> Sight {
        match terrain {
            Terrain::Open => self.open,
            Terrain::Road => self.road,
            Terrain::Broken => self.broken,
            Terrain::Woods => self.woods,
            Terrain::Built => self.built,
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ObservationRules {
    pub passive: TerrainSight,
    pub deliberate: TerrainSight,
    pub built_watchers_see_out: bool,
    pub moving_target_bonus: u8,
    pub poor_visibility_penalty: u8,
    pub stale_after_minutes: u32,
}

/// One unit looking at one enemy unit.
#[derive(Clone, Copy, Debug)]
pub struct Look {
    pub same_sector: bool,
    /// The two sectors share an edge (across the river too).
    pub adjacent: bool,
    pub watcher_terrain: Terrain,
    pub target_terrain: Terrain,
    /// The watcher was ordered to observe the target's sector.
    pub deliberate: bool,
    pub target_moving: bool,
    pub poor_visibility: bool,
}

impl Judgment {
    /// **J2 (placeholder).** How sure a watcher is of an enemy unit.
    ///
    /// - In the same sector: confirmed.
    /// - Next door: the passive table by the enemy's terrain, or the
    ///   deliberate table when the watcher was ordered to observe that
    ///   sector. Woods and broken ground hide more; built-up ground hides
    ///   most.
    /// - A watcher in built-up ground sees only its own sector unless
    ///   ordered to observe ("observation is sector-limited").
    /// - A moving enemy is easier to see; poor visibility makes every
    ///   sighting less certain.
    /// - Farther away: nothing. The first slice has no long-range
    ///   observation.
    pub fn sighting(&self, look: &Look) -> Sight {
        let o = &self.observation;
        if look.same_sector {
            return Sight::Confirmed;
        }
        if !look.adjacent {
            return Sight::Nothing;
        }
        if look.watcher_terrain == Terrain::Built && !o.built_watchers_see_out && !look.deliberate {
            return Sight::Nothing;
        }
        let table = if look.deliberate {
            &o.deliberate
        } else {
            &o.passive
        };
        let mut sight = table.get(look.target_terrain);
        if look.target_moving {
            sight = sight.up(o.moving_target_bonus);
        }
        if look.poor_visibility {
            sight = sight.down(u32::from(o.poor_visibility_penalty));
        }
        sight
    }

    /// **J2 (placeholder).** A report loses one step of confidence for
    /// every `stale_after_minutes` since it was made.
    pub fn aged(&self, sight: Sight, age_minutes: u32) -> Sight {
        sight.down(age_minutes / self.observation.stale_after_minutes.max(1))
    }
}

// ---------------------------------------------------------------------
// J3: the uncertainty band
// ---------------------------------------------------------------------

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BandRules {
    pub strength_points: StrengthPoints,
    pub numbers_clear_percent: u32,
    pub numbers_decisive_percent: u32,
    pub weights: Weights,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StrengthPoints {
    pub fresh: u32,
    pub pressured: u32,
    pub depleted: u32,
    pub broken: u32,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Weights {
    pub decisive_numbers: u8,
    pub clear_numbers: u8,
    pub fortified_position: u8,
    pub ready_position: u8,
    pub surprise: u8,
    pub cover: u8,
    pub steadier: u8,
}

/// A factor that can give one side the clearer advantage.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Factor {
    DecisiveNumbers,
    FortifiedPosition,
    Surprise,
    ClearNumbers,
    ReadyPosition,
    Cover,
    Steadier,
}

impl Factor {
    pub fn label(self) -> &'static str {
        match self {
            Factor::DecisiveNumbers => "decisive numbers",
            Factor::FortifiedPosition => "a fortified position",
            Factor::Surprise => "surprise",
            Factor::ClearNumbers => "clearly more numbers",
            Factor::ReadyPosition => "a ready position",
            Factor::Cover => "cover",
            Factor::Steadier => "steadier troops",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Advantage {
    pub factor: Factor,
    pub weight: u8,
}

/// What the band formula reads from one side of the frozen snapshot.
#[derive(Clone, Debug)]
pub struct BandSide {
    /// Strength points of the units that count toward numbers: every
    /// involved unit except those held in reserve or withdrawing.
    pub points: u32,
    /// Any counted unit presses: Attack, Commit or Probe.
    pub presses: bool,
    /// The best preparation among the side's counted units.
    pub preparation: Preparation,
    /// A counted unit holds built-up ground or woods.
    pub in_cover: bool,
    /// The pressing enemy has to come across a river crossing.
    pub behind_crossing: bool,
    /// Caught by surprise. Counts in a contact's first exchange only.
    pub surprised: bool,
    /// Any counted unit is shaken.
    pub shaken: bool,
}

/// The band decision for one exchange, with its reasons.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct BandCall {
    pub favored: Option<Side>,
    pub nato: Option<Advantage>,
    pub russia: Option<Advantage>,
}

impl BandCall {
    pub fn band_for(&self, side: Side) -> Band {
        match self.favored {
            None => Band::Even,
            Some(s) if s == side => Band::Favorable,
            Some(_) => Band::Unfavorable,
        }
    }

    /// The comparison in words, for the master log.
    pub fn explain(&self) -> String {
        let say = |side: Side, a: Option<Advantage>| match a {
            Some(a) => format!("{side}: {} (weight {})", a.factor.label(), a.weight),
            None => format!("{side}: no clear advantage"),
        };
        let verdict = match self.favored {
            Some(s) => format!("{s} favorable"),
            None => "both even".to_string(),
        };
        format!(
            "{}; {}; {verdict}",
            say(Side::Nato, self.nato),
            say(Side::Russia, self.russia)
        )
    }
}

impl Judgment {
    pub fn strength_points(&self, strength: Strength) -> u32 {
        let p = &self.band.strength_points;
        match strength {
            Strength::Fresh => p.fresh,
            Strength::Pressured => p.pressured,
            Strength::Depleted => p.depleted,
            Strength::Broken => p.broken,
        }
    }

    /// **J3 (placeholder).** Chooses the uncertainty band.
    ///
    /// Each side's single clearest advantage is its factor with the highest
    /// weight in `judgment.toml`. The side whose clearest advantage
    /// outweighs the other side's gets the favorable band and the other
    /// side the unfavorable one. Equal weights, or no advantage at all,
    /// keep both sides even. Advantages never add up, as the rules say not
    /// to stack them.
    pub fn band(&self, nato: &BandSide, russia: &BandSide) -> BandCall {
        let n = self.clearest_advantage(nato, russia);
        let r = self.clearest_advantage(russia, nato);
        let weight = |a: Option<Advantage>| a.map_or(0, |a| a.weight);
        let favored = match weight(n).cmp(&weight(r)) {
            Ordering::Greater => Some(Side::Nato),
            Ordering::Less => Some(Side::Russia),
            Ordering::Equal => None,
        };
        BandCall {
            favored,
            nato: n,
            russia: r,
        }
    }

    fn clearest_advantage(&self, own: &BandSide, other: &BandSide) -> Option<Advantage> {
        let w = &self.band.weights;
        let mut found = Vec::new();
        let ratio_at_least =
            |percent: u32| other.points > 0 && own.points * 100 >= other.points * percent;
        if (other.points == 0 && own.points > 0)
            || ratio_at_least(self.band.numbers_decisive_percent)
        {
            found.push(Advantage {
                factor: Factor::DecisiveNumbers,
                weight: w.decisive_numbers,
            });
        } else if ratio_at_least(self.band.numbers_clear_percent) {
            found.push(Advantage {
                factor: Factor::ClearNumbers,
                weight: w.clear_numbers,
            });
        }
        if !own.presses && other.presses {
            match own.preparation {
                Preparation::Fortified => found.push(Advantage {
                    factor: Factor::FortifiedPosition,
                    weight: w.fortified_position,
                }),
                Preparation::Ready => found.push(Advantage {
                    factor: Factor::ReadyPosition,
                    weight: w.ready_position,
                }),
                Preparation::Unprepared => {}
            }
            if own.in_cover || own.behind_crossing {
                found.push(Advantage {
                    factor: Factor::Cover,
                    weight: w.cover,
                });
            }
        }
        if other.surprised && !own.surprised {
            found.push(Advantage {
                factor: Factor::Surprise,
                weight: w.surprise,
            });
        }
        if !own.shaken && other.shaken {
            found.push(Advantage {
                factor: Factor::Steadier,
                weight: w.steadier,
            });
        }
        // The highest weight wins. On a tie the first factor found names it.
        found
            .into_iter()
            .filter(|a| a.weight > 0)
            .fold(None, |best, a| match best {
                Some(b) if b.weight >= a.weight => Some(b),
                _ => Some(a),
            })
    }
}

// ---------------------------------------------------------------------
// J4: consequences
// ---------------------------------------------------------------------

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConsequenceRules {
    pub time_cost_minutes: u32,
}

/// The four kinds of response, for the consequence table.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Class {
    /// Withdraw.
    Leave,
    /// Hold, Prepare, or Reserve.
    Stand,
    /// Probe.
    Probe,
    /// Attack or Commit.
    Press,
}

impl Class {
    pub fn of(response: Response) -> Class {
        match response {
            Response::Attack | Response::Commit => Class::Press,
            Response::Probe => Class::Probe,
            Response::Hold | Response::Prepare | Response::Reserve => Class::Stand,
            Response::Withdraw => Class::Leave,
        }
    }

    pub fn presses(self) -> bool {
        matches!(self, Class::Press | Class::Probe)
    }
}

/// One consequence for one unit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "effect", content = "minutes", rename_all = "snake_case")]
pub enum Effect {
    /// Fall back one sector to the safest sector (J6). With nowhere safe
    /// to go, the unit loses one strength step instead.
    GiveGround,
    StrengthDown,
    /// Steady to shaken. A unit already shaken pays the time cost instead.
    ReadinessDown,
    /// Minutes added to the unit's paused order.
    TimeCost(u32),
    /// A Prepare response improves the position one step.
    PreparationUp,
    /// A clean withdrawal.
    Withdraw,
    /// A pressured withdrawal: the withdrawal goes ahead, and the unit's
    /// readiness drops one step, or it pays the existing 15-minute minimum
    /// if it is already shaken.
    PressuredWithdraw,
    /// A failed withdrawal: the unit stays engaged and loses one strength
    /// step.
    WithdrawFails,
    /// The attack is beaten off: the unit's paused order is closed and it
    /// holds where it is.
    CloseOrder,
    /// The side learns the enemy's involved units as confirmed.
    Reveal,
}

impl Effect {
    pub fn label(self) -> String {
        match self {
            Effect::GiveGround => "gives ground one sector".into(),
            Effect::StrengthDown => "loses one strength step".into(),
            Effect::ReadinessDown => "loses readiness".into(),
            Effect::TimeCost(m) => format!("loses {m} minutes"),
            Effect::PreparationUp => "improves its position".into(),
            Effect::Withdraw => "withdraws cleanly".into(),
            Effect::PressuredWithdraw => "withdraws under pressure".into(),
            Effect::WithdrawFails => "fails to withdraw and stays engaged".into(),
            Effect::CloseOrder => "is beaten off".into(),
            Effect::Reveal => "learns the enemy's strength and position".into(),
        }
    }
}

/// One unit's situation after an exchange, for the consequence table.
#[derive(Clone, Copy, Debug)]
pub struct ConsequenceCase {
    pub response: Response,
    /// A Reserve unit while other units of its side are committed: it
    /// stays out of the exchange.
    pub held_in_reserve: bool,
    pub outcome: SideOutcome,
    /// The strongest response class among the enemy's involved units.
    pub enemy: Option<Class>,
    /// The unit shares a sector with an involved enemy.
    pub same_sector: bool,
}

impl Judgment {
    /// **J4 (placeholder).** The consequences one unit takes from an
    /// exchange: one primary consequence and at most two linked ones.
    ///
    /// | The unit | Wins | Equal | Loses narrowly | Loses clearly |
    /// |---|---|---|---|---|
    /// | Attacks or commits | learns the enemy | time cost | readiness | strength and readiness; gives ground if it shares the enemy's sector, else its attack is beaten off |
    /// | Probes | learns the enemy | time cost | time cost | readiness; gives ground if it shares the enemy's sector, else time cost |
    /// | Holds against an attack | learns the enemy | time cost | readiness | gives ground and strength |
    /// | Holds against a probe | learns the enemy | nothing | nothing | readiness |
    /// | Holds against a holding enemy | nothing | time cost if sharing a sector | readiness if sharing a sector | readiness; also gives ground if sharing a sector |
    /// | Withdraws | clean | clean | pressured | fails |
    ///
    /// A withdrawal is always clean when no enemy presses. A Prepare
    /// response also improves the position unless the unit gives ground.
    pub fn consequences(&self, case: &ConsequenceCase) -> Vec<Effect> {
        use SideOutcome::{Equal, LostClear, LostNarrow, WonClear, WonNarrow};
        if case.held_in_reserve {
            return Vec::new();
        }
        let time = Effect::TimeCost(self.consequences.time_cost_minutes);
        let enemy = case.enemy.unwrap_or(Class::Stand);
        let mut effects = match Class::of(case.response) {
            Class::Leave => match case.outcome {
                _ if !enemy.presses() => vec![Effect::Withdraw],
                LostClear => vec![Effect::WithdrawFails],
                LostNarrow => vec![Effect::PressuredWithdraw],
                WonClear | WonNarrow | Equal => vec![Effect::Withdraw],
            },
            Class::Press => match case.outcome {
                WonClear | WonNarrow => vec![Effect::Reveal],
                Equal => vec![time],
                LostNarrow => vec![Effect::ReadinessDown],
                LostClear => vec![
                    Effect::StrengthDown,
                    Effect::ReadinessDown,
                    if case.same_sector {
                        Effect::GiveGround
                    } else {
                        Effect::CloseOrder
                    },
                ],
            },
            Class::Probe => match case.outcome {
                WonClear | WonNarrow => vec![Effect::Reveal],
                Equal | LostNarrow => vec![time],
                LostClear => {
                    vec![
                        Effect::ReadinessDown,
                        if case.same_sector {
                            Effect::GiveGround
                        } else {
                            time
                        },
                    ]
                }
            },
            Class::Stand => match (enemy, case.outcome) {
                (Class::Press | Class::Probe, WonClear | WonNarrow) => vec![Effect::Reveal],
                (_, WonClear | WonNarrow) => vec![],
                (Class::Press, LostClear) => vec![Effect::GiveGround, Effect::StrengthDown],
                (Class::Press, LostNarrow) => vec![Effect::ReadinessDown],
                (Class::Press, Equal) => vec![time],
                (Class::Probe, LostClear) => vec![Effect::ReadinessDown],
                (Class::Probe, _) | (Class::Leave, _) => vec![],
                (Class::Stand, LostClear) if case.same_sector => {
                    vec![Effect::GiveGround, Effect::ReadinessDown]
                }
                (Class::Stand, LostClear) => vec![Effect::ReadinessDown],
                (Class::Stand, LostNarrow) if case.same_sector => vec![Effect::ReadinessDown],
                (Class::Stand, Equal) if case.same_sector => vec![time],
                (Class::Stand, _) => vec![],
            },
        };
        if case.response == Response::Prepare && !effects.contains(&Effect::GiveGround) {
            effects.push(Effect::PreparationUp);
        }
        effects
    }
}

// ---------------------------------------------------------------------
// J5: no instruction by the deadline
// ---------------------------------------------------------------------

impl Judgment {
    /// **J5 (placeholder).** The response for a unit with no standing
    /// instruction when the deadline passes. The rules say: Hold in a
    /// defensible position, Withdraw along the safest route from an
    /// untenable one, and never treat silence as an attack order.
    ///
    /// Untenable means depleted or broken, or shaken while the enemy's
    /// involved strength points outnumber the side's own.
    pub fn default_response(
        &self,
        strength: Strength,
        readiness: Readiness,
        own_points: u32,
        enemy_points: u32,
    ) -> (Response, &'static str) {
        if strength >= Strength::Depleted {
            return (Response::Withdraw, "untenable position: depleted or worse");
        }
        if readiness == Readiness::Shaken && enemy_points > own_points {
            return (
                Response::Withdraw,
                "untenable position: shaken and outnumbered",
            );
        }
        (Response::Hold, "defensible position")
    }
}

// ---------------------------------------------------------------------
// J6: the safest sector
// ---------------------------------------------------------------------

/// **J6 (placeholder).** The safest sector to fall back to from `from`: a
/// sector the unit can move into, not in `avoid` (the contact's sectors
/// and every sector where the side knows of an enemy), and nearest the
/// side's starting zone by movement time. Ties go to the alphabetically
/// first sector. `None` when no sector qualifies.
pub fn safest_sector(
    map: &Map,
    times: &MovementTimes,
    from: &str,
    avoid: &BTreeSet<SectorId>,
    zone: &[SectorId],
) -> Option<SectorId> {
    map.links(from)
        .iter()
        .filter(|link| !avoid.contains(&link.to))
        .map(|link| {
            let distance = zone
                .iter()
                .filter_map(|z| {
                    if *z == link.to {
                        Some(0)
                    } else {
                        travel_minutes(map, times, &link.to, z)
                    }
                })
                .min()
                .unwrap_or(u32::MAX);
            (distance, link.to.clone())
        })
        .min()
        .map(|(_, sector)| sector)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{base_map, judgment, timing};

    fn look(target: Terrain) -> Look {
        Look {
            same_sector: false,
            adjacent: true,
            watcher_terrain: Terrain::Open,
            target_terrain: target,
            deliberate: false,
            target_moving: false,
            poor_visibility: false,
        }
    }

    #[test]
    fn sightings_follow_terrain_and_conditions() {
        let j = judgment();
        assert_eq!(j.sighting(&look(Terrain::Open)), Sight::Confirmed);
        assert_eq!(j.sighting(&look(Terrain::Woods)), Sight::Suspected);
        assert_eq!(j.sighting(&look(Terrain::Built)), Sight::Nothing);
        assert_eq!(
            j.sighting(&Look {
                target_moving: true,
                ..look(Terrain::Built)
            }),
            Sight::Suspected
        );
        assert_eq!(
            j.sighting(&Look {
                poor_visibility: true,
                ..look(Terrain::Open)
            }),
            Sight::Reported
        );
        assert_eq!(
            j.sighting(&Look {
                deliberate: true,
                ..look(Terrain::Built)
            }),
            Sight::Reported
        );
        let from_town = Look {
            watcher_terrain: Terrain::Built,
            ..look(Terrain::Open)
        };
        assert_eq!(
            j.sighting(&from_town),
            Sight::Nothing,
            "built-up watchers see only their own sector"
        );
        assert_eq!(
            j.sighting(&Look {
                adjacent: false,
                ..look(Terrain::Open)
            }),
            Sight::Nothing
        );
    }

    #[test]
    fn reports_go_stale() {
        let j = judgment();
        assert_eq!(j.aged(Sight::Confirmed, 29), Sight::Confirmed);
        assert_eq!(j.aged(Sight::Confirmed, 30), Sight::Reported);
        assert_eq!(j.aged(Sight::Confirmed, 60), Sight::Suspected);
        assert_eq!(j.aged(Sight::Confirmed, 90), Sight::Nothing);
    }

    fn side(points: u32) -> BandSide {
        BandSide {
            points,
            presses: false,
            preparation: Preparation::Unprepared,
            in_cover: false,
            behind_crossing: false,
            surprised: false,
            shaken: false,
        }
    }

    #[test]
    fn the_clearest_advantage_sets_the_band() {
        let j = judgment();
        // 3 against 3: even.
        assert_eq!(j.band(&side(3), &side(3)).favored, None);
        // 6 against 3 is 200%: decisive numbers.
        let call = j.band(&side(3), &side(6));
        assert_eq!(call.favored, Some(Side::Russia));
        assert_eq!(call.russia.unwrap().factor, Factor::DecisiveNumbers);
        // A fortified defender against decisive numbers: weights tie, even.
        let defender = BandSide {
            preparation: Preparation::Fortified,
            ..side(3)
        };
        let attacker = BandSide {
            presses: true,
            ..side(6)
        };
        assert_eq!(j.band(&defender, &attacker).favored, None);
        // Cover alone loses to clearly more numbers (5 against 3).
        let defender = BandSide {
            in_cover: true,
            ..side(3)
        };
        let attacker = BandSide {
            presses: true,
            ..side(5)
        };
        assert_eq!(j.band(&defender, &attacker).favored, Some(Side::Russia));
        // Advantages do not stack: cover and steadier troops still weigh 1.
        let defender = BandSide {
            in_cover: true,
            ..side(3)
        };
        let attacker = BandSide {
            presses: true,
            shaken: true,
            ..side(3)
        };
        assert_eq!(j.band(&defender, &attacker).nato.unwrap().weight, 1);
    }

    fn case(
        response: Response,
        outcome: SideOutcome,
        enemy: Class,
        same_sector: bool,
    ) -> ConsequenceCase {
        ConsequenceCase {
            response,
            held_in_reserve: false,
            outcome,
            enemy: Some(enemy),
            same_sector,
        }
    }

    #[test]
    fn consequences_follow_the_table() {
        use SideOutcome::*;
        let j = judgment();
        let hold_lost = j.consequences(&case(Response::Hold, LostClear, Class::Press, false));
        assert_eq!(hold_lost, [Effect::GiveGround, Effect::StrengthDown]);
        let attack_lost = j.consequences(&case(Response::Attack, LostClear, Class::Stand, false));
        assert_eq!(
            attack_lost,
            [
                Effect::StrengthDown,
                Effect::ReadinessDown,
                Effect::CloseOrder
            ]
        );
        let prepare = j.consequences(&case(Response::Prepare, Equal, Class::Press, false));
        assert_eq!(prepare, [Effect::TimeCost(15), Effect::PreparationUp]);
        let leave = j.consequences(&case(Response::Withdraw, LostClear, Class::Stand, true));
        assert_eq!(
            leave,
            [Effect::Withdraw],
            "nobody presses, so the withdrawal is clean"
        );
        let leave = j.consequences(&case(Response::Withdraw, LostNarrow, Class::Press, true));
        assert_eq!(leave, [Effect::PressuredWithdraw]);
        let reserve = ConsequenceCase {
            held_in_reserve: true,
            ..case(Response::Reserve, LostClear, Class::Press, true)
        };
        assert!(j.consequences(&reserve).is_empty());
    }

    #[test]
    fn silence_is_never_an_attack() {
        let j = judgment();
        assert_eq!(
            j.default_response(Strength::Fresh, Readiness::Steady, 3, 9)
                .0,
            Response::Hold
        );
        assert_eq!(
            j.default_response(Strength::Pressured, Readiness::Shaken, 2, 3)
                .0,
            Response::Withdraw
        );
        assert_eq!(
            j.default_response(Strength::Depleted, Readiness::Steady, 1, 0)
                .0,
            Response::Withdraw
        );
    }

    #[test]
    fn the_safest_sector_leads_home() {
        let map = base_map();
        let times = timing().movement;
        let nato_zone: Vec<SectorId> = ["A1", "A2", "B1", "B2", "A3"].map(String::from).to_vec();
        let avoid: BTreeSet<SectorId> = ["C3", "D3"].map(String::from).into();
        // From C3: B3 and C2 are both 30 minutes from the zone; B3 sorts first.
        assert_eq!(
            safest_sector(&map, &times, "C3", &avoid, &nato_zone).as_deref(),
            Some("B3")
        );
        let avoid: BTreeSet<SectorId> = ["B3", "C2", "C4", "D3"].map(String::from).into();
        assert_eq!(safest_sector(&map, &times, "C3", &avoid, &nato_zone), None);
    }
}
