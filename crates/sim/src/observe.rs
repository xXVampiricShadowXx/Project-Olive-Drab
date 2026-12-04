// SPDX-License-Identifier: AGPL-3.0-or-later
//! What each side knows: its picture of the enemy, built from sightings.
//!
//! From "Information and report flow" in
//! `docs/reference/prototype/contact-and-combat.md` and the report rules in
//! `docs/reference/prototype/operating-procedure.md`:
//!
//! - Reports use the confidence labels confirmed, reported and suspected.
//! - A side learns about the enemy only through its own units'
//!   observation and reports. The opposing marker is not revealed merely
//!   because an engagement exists.
//! - A report says when it may be stale.
//!
//! After every moment the engine checks, for every enemy unit, the best
//! sighting any of the side's units has of it (formula J2 in
//! [`crate::judgment`]). The side keeps its last report of an enemy it can
//! no longer see, and that report grows less certain with age.

use std::collections::BTreeMap;

use crate::clock::{self, Time};
use crate::events::{Event, Visibility};
use crate::judgment::{Look, Sight};
use crate::map::SectorId;
use crate::rules::ConditionKind;
use crate::units::{Side, UnitId};
use crate::world::World;

/// A side's latest report of one enemy unit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sighting {
    /// The side's own name for the enemy unit, such as "enemy 1".
    pub label: String,
    pub sector: SectorId,
    pub sight: Sight,
    /// When the enemy was seen at this confidence.
    pub at: Time,
    pub moving: bool,
    /// Whether any of the side's units can see the enemy now.
    pub in_view: bool,
}

/// Everything a side knows about the enemy.
///
/// The engine keys the picture by the enemy's true unit id. That id must
/// never reach the side: reports use [`Sighting::label`].
#[derive(Clone, Debug, Default)]
pub struct Picture {
    labels: BTreeMap<UnitId, String>,
    entries: BTreeMap<UnitId, Sighting>,
}

impl Picture {
    /// The side's label for an enemy unit, made on first use.
    pub fn label(&mut self, enemy: &str) -> String {
        let next = format!("enemy {}", self.labels.len() + 1);
        self.labels.entry(enemy.to_string()).or_insert(next).clone()
    }

    /// The side's latest report of each enemy unit it has seen, in label
    /// order.
    pub fn sightings(&self) -> Vec<&Sighting> {
        let mut list: Vec<&Sighting> = self.entries.values().collect();
        list.sort_by_key(|s| label_order(&s.label));
        list
    }

    pub(crate) fn entry(&self, enemy: &str) -> Option<&Sighting> {
        self.entries.get(enemy)
    }

    pub(crate) fn entries(&self) -> impl Iterator<Item = (&UnitId, &Sighting)> {
        self.entries.iter()
    }
}

fn label_order(label: &str) -> (usize, String) {
    let n = label
        .rsplit(' ')
        .next()
        .and_then(|n| n.parse().ok())
        .unwrap_or(usize::MAX);
    (n, label.to_string())
}

impl World {
    /// Recomputes what each side can see now. Returns true if any side's
    /// picture changed.
    pub(crate) fn observe(&mut self) -> bool {
        let mut changed = false;
        for side in Side::BOTH {
            let enemies: Vec<UnitId> = self
                .units
                .values()
                .filter(|u| u.side != side && u.is_present())
                .map(|u| u.id.clone())
                .collect();
            for enemy in enemies {
                let (sight, source) = self.best_sight(side, &enemy);
                changed |= self.note_sighting(side, &enemy, sight, &source, true);
            }
        }
        changed
    }

    /// The best passive sighting any of the side's units has of an enemy
    /// unit, and which unit has it.
    pub(crate) fn best_sight(&self, side: Side, enemy: &str) -> (Sight, String) {
        let target = &self.units[enemy];
        let mut best = (Sight::Nothing, String::new());
        for watcher in self
            .units
            .values()
            .filter(|u| u.side == side && u.is_present())
        {
            let look = Look {
                same_sector: watcher.sector == target.sector,
                adjacent: self.map.are_neighbors(&watcher.sector, &target.sector),
                watcher_terrain: self.map.terrain(&watcher.sector),
                target_terrain: self.map.terrain(&target.sector),
                deliberate: false,
                target_moving: self.is_moving(enemy),
                poor_visibility: self.condition_active(ConditionKind::PoorVisibility),
            };
            let sight = self.judgment.sighting(&look);
            if sight > best.0 {
                best = (sight, watcher.id.clone());
            }
        }
        best
    }

    /// Whether a unit is on its way into another sector right now.
    pub(crate) fn is_moving(&self, unit: &str) -> bool {
        self.units[unit]
            .order
            .as_ref()
            .is_some_and(|o| o.is_moving())
    }

    /// Records one sighting in a side's picture. `Sight::Nothing` means the
    /// enemy is out of view: the last report stays and ages. With
    /// `announce`, news goes to the side as a report. Returns true if the
    /// picture changed.
    pub(crate) fn note_sighting(
        &mut self,
        side: Side,
        enemy: &str,
        sight: Sight,
        source: &str,
        announce: bool,
    ) -> bool {
        let now = self.now;
        let sector = self.units[enemy].sector.clone();
        let moving = self.is_moving(enemy);
        let stale_after = self.judgment.observation.stale_after_minutes;
        let existing = self.sides[&side].picture.entries.get(enemy).cloned();
        let aged = existing
            .as_ref()
            .map(|e| self.judgment.aged(e.sight, now.minutes_since(e.at)));
        let picture = &mut self.sides.get_mut(&side).expect("both sides exist").picture;

        if sight == Sight::Nothing {
            return match picture.entries.get_mut(enemy) {
                Some(entry) if entry.in_view => {
                    entry.in_view = false;
                    true
                }
                _ => false,
            };
        }

        // Nothing new: the enemy is where the side's report says, and the
        // report is still at least this certain.
        if let (Some(e), Some(aged)) = (&existing, aged)
            && e.sector == sector
            && aged >= sight
        {
            let entry = picture.entries.get_mut(enemy).expect("exists");
            let back_in_view = !entry.in_view;
            let changed = back_in_view || entry.moving != moving;
            entry.in_view = true;
            entry.moving = moving;
            if back_in_view && announce {
                let report = Event::Report {
                    label: entry.label.clone(),
                    sector,
                    confidence: aged,
                    moving,
                    source: source.to_string(),
                    stale_after: clock::format(now.plus_minutes(stale_after)),
                };
                self.log(Visibility::Side(side), report);
            }
            return changed;
        }

        let label = picture.label(enemy);
        let news = match &existing {
            None => true,
            Some(e) => !e.in_view || e.sector != sector || Some(sight) > aged,
        };
        picture.entries.insert(
            enemy.to_string(),
            Sighting {
                label: label.clone(),
                sector: sector.clone(),
                sight,
                at: now,
                moving,
                in_view: true,
            },
        );
        if news && announce {
            let report = Event::Report {
                label,
                sector,
                confidence: sight,
                moving,
                source: source.to_string(),
                stale_after: clock::format(now.plus_minutes(stale_after)),
            };
            self.log(Visibility::Side(side), report);
        }
        true
    }

    /// A deliberate Observe order on one adjacent sector has finished.
    pub(crate) fn deliberate_observe(&mut self, unit: &str, sector: &str) {
        let watcher = &self.units[unit];
        let side = watcher.side;
        let watcher_terrain = self.map.terrain(&watcher.sector);
        let targets: Vec<UnitId> = self
            .units
            .values()
            .filter(|u| u.side != side && u.is_present() && u.sector == sector)
            .map(|u| u.id.clone())
            .collect();
        let mut seen = Vec::new();
        for target in targets {
            let look = Look {
                same_sector: false,
                adjacent: true,
                watcher_terrain,
                target_terrain: self.map.terrain(sector),
                deliberate: true,
                target_moving: self.is_moving(&target),
                poor_visibility: self.condition_active(ConditionKind::PoorVisibility),
            };
            let sight = self.judgment.sighting(&look);
            if sight > Sight::Nothing {
                self.note_sighting(side, &target, sight, unit, false);
                let label = self
                    .sides
                    .get_mut(&side)
                    .expect("side")
                    .picture
                    .label(&target);
                seen.push(format!("{label}, {}", sight.label()));
            }
        }
        self.log(
            Visibility::Side(side),
            Event::Observed {
                unit: unit.to_string(),
                sector: sector.to_string(),
                seen,
            },
        );
    }

    /// The side learns every listed enemy unit as confirmed, such as after
    /// winning an exchange.
    pub(crate) fn reveal(&mut self, side: Side, enemies: &[UnitId], source: &str) {
        for enemy in enemies {
            if self.units[enemy].is_present() {
                self.note_sighting(side, enemy, Sight::Confirmed, source, true);
            }
        }
    }

    /// Whether the side's current picture, allowing for age, puts an enemy
    /// in `sector` at `at_least` confidence.
    pub(crate) fn side_knows_enemy_in(&self, side: Side, sector: &str, at_least: Sight) -> bool {
        self.sides[&side].picture.entries().any(|(_, s)| {
            s.sector == sector
                && self.judgment.aged(s.sight, self.now.minutes_since(s.at)) >= at_least
        })
    }

    /// Whether the side's picture shows this enemy unit, at suspected or
    /// better, in its true sector or next to it. A side that does not know
    /// any of the enemy's units in a new contact is caught by surprise.
    pub(crate) fn side_knows_unit(&self, side: Side, enemy: &str) -> bool {
        let truth = &self.units[enemy].sector;
        self.sides[&side].picture.entry(enemy).is_some_and(|s| {
            (s.sector == *truth || self.map.are_neighbors(&s.sector, truth))
                && self.judgment.aged(s.sight, self.now.minutes_since(s.at)) >= Sight::Suspected
        })
    }
}
