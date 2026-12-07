// SPDX-License-Identifier: AGPL-3.0-or-later
//! **J2 on the map (placeholder): who sees whom.**
//!
//! The sector rules leave how sure a sighting is to the game master, and
//! the sector engine reads it off a table by terrain (J2 in
//! [`crate::judgment`]). On a terrain map the engine works it out from
//! where the two units really are, with the numbers in S7 of
//! `data/rules/stats.toml`:
//!
//! 1. **Distance.** A watcher sees a target no farther than its type's
//!    `sight_m`, times the target type's `size`, times the share the
//!    target's ground allows (open ground, trees or buildings), times
//!    `still` if the target is not moving, times the weather's `sight`,
//!    times how closely the watcher watches: more when it observes, less
//!    when it reorganizes (S12).
//! 2. **Line of sight.** Nothing may block the line from the watcher's
//!    eyes (`eye_m` above the ground) to the top of the target
//!    (`height_m` above the ground): no hill, building or treetop on the
//!    terrain map, over the curved earth ([`Terrain::sight`]).
//! 3. **Confidence.** Within the share `confirmed` of that distance the
//!    sighting is confirmed, within `reported` reported, and beyond that
//!    only suspected.
//!
//! Every answer keeps its reasons, so the log and the replay can say why
//! a unit saw an enemy or did not.

use olive_drab_terrain::query::{Obstacle, distance_m};
use olive_drab_terrain::{Point, Terrain};
use serde::Serialize;

use super::route::distance;
use super::stats::{Hiding, SightRules, UnitType, Weather};
use crate::judgment::Sight;

/// Whether a target gives itself away by moving.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Motion {
    Moving,
    Still,
    /// Still, but fighting the watcher's unit in a contact: it gives
    /// itself away as a moving target does.
    Fighting,
}

impl Motion {
    pub fn label(self) -> &'static str {
        match self {
            Motion::Moving => "moving",
            Motion::Still => "still",
            Motion::Fighting => "fighting",
        }
    }

    /// Whether it is seen as far as a moving target.
    pub fn gives_away(self) -> bool {
        self != Motion::Still
    }
}

/// One unit looking at another: what it sees, and why.
#[derive(Clone, Debug, PartialEq)]
pub struct Glance {
    pub sight: Sight,
    pub distance_m: f64,
    /// How far away the target could be seen, as it stands now.
    pub reach_m: f64,
    /// What the target stands in.
    pub hiding: Hiding,
    pub motion: Motion,
    /// Within these distances the sighting is confirmed or reported.
    pub confirmed_m: f64,
    pub reported_m: f64,
    /// What blocks the line of sight, and where, when something does.
    pub blocked: Option<(Obstacle, Point)>,
}

impl Glance {
    /// Whether the watcher sees the target at all.
    pub fn sees(&self) -> bool {
        self.sight > Sight::Nothing
    }

    /// Whether the target is near enough to be seen, if nothing blocks
    /// the view.
    pub fn in_reach(&self) -> bool {
        self.distance_m <= self.reach_m
    }

    /// Adds what the line of sight meets: what first blocks it and
    /// where, or `None` for a clear view. Steps 2 and 3.
    pub fn see(&mut self, blocked: Option<(Obstacle, Point)>) {
        if !self.in_reach() {
            return;
        }
        self.blocked = blocked;
        self.sight = if blocked.is_some() {
            Sight::Nothing
        } else if self.distance_m <= self.confirmed_m {
            Sight::Confirmed
        } else if self.distance_m <= self.reported_m {
            Sight::Reported
        } else {
            Sight::Suspected
        };
    }

    /// The reasons in words, such as `640 m away, moving in the open;
    /// seen to 750 m, reported within 500 m`. `grid` writes a point's
    /// grid reference.
    pub fn why(&self, grid: impl Fn(Point) -> String) -> String {
        let how = format!(
            "{} away, {} {}",
            distance(self.distance_m),
            self.motion.label(),
            self.hiding.label()
        );
        if let Some((what, at)) = self.blocked {
            return format!("{how}; {} at {} is in the way", what.label(), grid(at));
        }
        if !self.sees() {
            return format!("{how}; seen only within {}", distance(self.reach_m));
        }
        let within = match self.sight {
            Sight::Confirmed => format!("confirmed within {}", distance(self.confirmed_m)),
            Sight::Reported => format!("reported within {}", distance(self.reported_m)),
            _ => format!("reported only within {}", distance(self.reported_m)),
        };
        format!("{how}; seen to {}, {within}", distance(self.reach_m))
    }
}

/// How far away a target can be seen, before line of sight: step 1.
/// `watch` is how closely the watcher watches (S12): 1 for a unit that
/// holds.
pub fn reach_m(
    rules: &SightRules,
    weather: Weather,
    watcher: &UnitType,
    watch: f64,
    target: &UnitType,
    hiding: Hiding,
    motion: Motion,
) -> f64 {
    let still = if motion.gives_away() {
        1.0
    } else {
        rules.still
    };
    watcher.sight_m * target.size * rules.cover(hiding) * still * weather.sight * watch
}

/// What hides a target standing at `p`.
pub fn hiding_at(terrain: &Terrain, p: Point) -> Hiding {
    terrain
        .cover_at(p)
        .map_or(Hiding::Open, |(cover, _)| Hiding::of(cover))
}

/// Sizes up a unit of type `target` at `to` from a unit of type
/// `watcher` at `from`, watching as closely as `watch` says (S12), before
/// looking: how far away it is, what hides it and how far away it could
/// be seen. It sees nothing until [`Glance::see`] adds what the line of
/// sight meets.
#[allow(clippy::too_many_arguments)]
pub fn size_up(
    terrain: &Terrain,
    rules: &SightRules,
    weather: Weather,
    watcher: &UnitType,
    watch: f64,
    from: Point,
    target: &UnitType,
    to: Point,
    motion: Motion,
) -> Glance {
    let hiding = hiding_at(terrain, to);
    let reach = reach_m(rules, weather, watcher, watch, target, hiding, motion);
    Glance {
        sight: Sight::Nothing,
        distance_m: distance_m(from, to),
        reach_m: reach,
        hiding,
        motion,
        confirmed_m: reach * rules.confirmed,
        reported_m: reach * rules.reported,
        blocked: None,
    }
}

/// What first blocks the line from an eye `eye_m` above the ground at
/// `from` to a point `target_m` above the ground at `to`, and where:
/// `None` when the view is clear, or when either point is off the map.
pub fn line_of_sight(
    terrain: &Terrain,
    from: Point,
    to: Point,
    eye_m: f64,
    target_m: f64,
) -> Option<(Obstacle, Point)> {
    let line = terrain.sight(from, to, eye_m, target_m)?;
    line.blocked.first().map(|b| (b.what, b.top))
}

/// Looks from a unit of type `watcher` at `from`, watching as closely as
/// `watch` says (S12), to a unit of type `target` at `to`.
#[allow(clippy::too_many_arguments)]
pub fn glance(
    terrain: &Terrain,
    rules: &SightRules,
    weather: Weather,
    watcher: &UnitType,
    watch: f64,
    from: Point,
    target: &UnitType,
    to: Point,
    motion: Motion,
) -> Glance {
    let mut glance = size_up(
        terrain, rules, weather, watcher, watch, from, target, to, motion,
    );
    if glance.in_reach() {
        glance.see(line_of_sight(
            terrain,
            from,
            to,
            watcher.eye_m,
            target.height_m,
        ));
    }
    glance
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::field::testmap::{m, stats, valley};

    fn look(from: Point, watcher: &str, to: Point, target: &str, moving: bool) -> Glance {
        let s = stats();
        let motion = if moving {
            Motion::Moving
        } else {
            Motion::Still
        };
        glance(
            &valley(),
            &s.sight,
            Weather::CLEAR,
            &s.types[watcher],
            1.0,
            from,
            &s.types[target],
            to,
            motion,
        )
    }

    #[test]
    fn nearer_is_surer() {
        // An infantry platoon sees a moving tank platoon in the open to
        // 1500 m: confirmed within 495 m, reported within 1005 m.
        let g = look(m(20.0, 20.0), "infantry", m(20.0, 300.0), "tank", true);
        assert_eq!(g.sight, Sight::Confirmed);
        assert!((g.reach_m - 1500.0).abs() < 1e-9);
        let g = look(m(20.0, 20.0), "infantry", m(20.0, 580.0), "tank", true);
        assert_eq!(g.sight, Sight::Reported, "{g:?}");
        // Standing still, it is seen only half as far.
        let g = look(m(20.0, 20.0), "infantry", m(20.0, 580.0), "tank", false);
        assert!((g.reach_m - 750.0).abs() < 1e-9);
        assert_eq!(g.sight, Sight::Suspected, "{g:?}");
        // Infantry is a smaller target than tanks.
        let g = look(m(20.0, 20.0), "tank", m(20.0, 420.0), "infantry", false);
        assert!((g.reach_m - 750.0).abs() < 1e-9);
        assert_eq!(g.sight, Sight::Reported);
        assert_eq!(
            g.why(|p| valley().frame().grid_ref(p, 4)),
            "400 m away, still in the open; seen to 750 m, reported within 500 m"
        );
    }

    #[test]
    fn trees_hide_and_block() {
        // Inside the woods, the trees between block the view.
        let g = look(m(20.0, 150.0), "infantry", m(80.0, 150.0), "infantry", true);
        assert_eq!(g.sight, Sight::Nothing);
        let (what, _) = g.blocked.expect("blocked");
        assert_eq!(what, Obstacle::Trees);
        // At the edge of the woods, nothing blocks the view, but the
        // trees hide a platoon beyond 75 m when it moves.
        let g = look(m(20.0, 150.0), "infantry", m(42.0, 150.0), "infantry", true);
        assert_eq!(g.hiding, Hiding::Trees);
        assert!((g.reach_m - 150.0).abs() < 1e-9);
        assert_eq!(g.sight, Sight::Confirmed);
        let g = look(
            m(20.0, 210.0),
            "infantry",
            m(42.0, 105.0),
            "infantry",
            false,
        );
        assert_eq!(g.sight, Sight::Nothing);
        assert!(g.blocked.is_none(), "too far, not blocked");
        assert!(
            g.why(|p| valley().frame().grid_ref(p, 4))
                .ends_with("still among trees; seen only within 80 m"),
        );
    }

    #[test]
    fn the_ground_blocks_the_view() {
        // The ridge between 120 and 160 m east rises 11.6 m.
        let g = look(
            m(100.0, 450.0),
            "infantry",
            m(180.0, 450.0),
            "infantry",
            true,
        );
        assert_eq!(g.sight, Sight::Nothing);
        assert_eq!(g.blocked.map(|b| b.0), Some(Obstacle::Ground));
        // A tank's crew sees no better over it.
        let g = look(m(100.0, 450.0), "tank", m(180.0, 450.0), "tank", true);
        assert_eq!(g.blocked.map(|b| b.0), Some(Obstacle::Ground));
    }

    #[test]
    fn poor_visibility_shortens_sight() {
        let s = stats();
        let fog = s.weather_of([crate::rules::ConditionKind::PoorVisibility]);
        let g = glance(
            &valley(),
            &s.sight,
            fog,
            &s.types["tank"],
            1.0,
            m(20.0, 20.0),
            &s.types["tank"],
            m(20.0, 580.0),
            Motion::Moving,
        );
        assert!((g.reach_m - 450.0).abs() < 1e-9);
        assert_eq!(g.sight, Sight::Nothing);
    }

    #[test]
    fn a_unit_that_observes_sees_farther() {
        // An infantry platoon sees a still infantry platoon in the open to
        // 375 m; observing, to half as far again.
        let s = stats();
        let see = |watch: f64| {
            glance(
                &valley(),
                &s.sight,
                Weather::CLEAR,
                &s.types["infantry"],
                watch,
                m(20.0, 20.0),
                &s.types["infantry"],
                m(20.0, 470.0),
                Motion::Still,
            )
        };
        let holding = see(s.watch.factor(crate::units::Posture::Holding));
        assert!((holding.reach_m - 375.0).abs() < 1e-9);
        assert_eq!(holding.sight, Sight::Nothing);
        let observing = see(s.watch.factor(crate::units::Posture::Observing));
        assert!((observing.reach_m - 562.5).abs() < 1e-9);
        assert_eq!(observing.sight, Sight::Suspected);
        let reorganizing = see(s.watch.factor(crate::units::Posture::Reorganizing));
        assert!((reorganizing.reach_m - 187.5).abs() < 1e-9);
    }
}
