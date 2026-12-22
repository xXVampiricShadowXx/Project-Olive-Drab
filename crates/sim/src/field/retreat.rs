// SPDX-License-Identifier: AGPL-3.0-or-later
//! **J6 on the map (placeholder): where a unit falls back to.** A unit
//! that gives ground or withdraws moves about `fall_back_m` (S9) away from
//! the enemy:
//!
//! 1. to the place its instruction names (`withdraw_to`), when its side
//!    knows of no enemy within `fall_back_m` of it;
//! 2. otherwise back the way it came, to the place `fall_back_m` back
//!    along the ground it has covered, if it has come at least half that
//!    far: it knows that ground, and the enemy most likely lies ahead;
//! 3. otherwise, or when the way back fails the tests below, to the best
//!    of 16 places `fall_back_m` away, one every 22.5 degrees, or as near
//!    as the map's edge allows. The best ends among trees or buildings,
//!    then nearest a unit of its own side that stands farther from the
//!    enemy than it does, then farthest from the enemy.
//!
//! Every place but the first must be reachable by a route at most twice
//! `fall_back_m` long that ends at least half that far from where the
//! unit starts, and farther than it is now from every enemy unit in its
//! contact, where those really are: as the sector engine keeps a unit
//! falling back out of its contact's sectors, the unit knows where its
//! own fight is, whatever its side's picture says of the units in it. On
//! the way, the route keeps at least `fall_back_m` from those units and
//! from every enemy unit its side knows of, where its picture puts it (a
//! suspected report puts it in the middle of a 1 km square); from one
//! already nearer than that, it comes no more than [`NEARER_SLACK_M`]
//! nearer. The place its instruction names must have none of them within
//! `fall_back_m`, and so must the end of the route there, which may be
//! longer; on the way, that route keeps away from them in the same way.
//!
//! **What a side is told of it.** A unit that finds nowhere to go stays
//! where it is, and its side is told why. The reason goes by the side's own
//! picture, never by where the enemy really is: [`World::retreat_as_known`]
//! asks the same question of what the side knows. When by its picture there
//! was a way, the side learns no more than that its picture is wrong, which
//! the unit's failure tells it already. A preview of an order
//! ([`super::preview`]) says in the same way where a unit would withdraw
//! to.

use std::collections::BTreeSet;

use olive_drab_terrain::query::distance_m;
use olive_drab_terrain::{Point, Terrain};

use super::picture::label_order;
use super::route::{Description, Mover, Route, distance};
use super::sight::hiding_at;
use super::stats::Hiding;
use super::world::{Unit, World};
use crate::judgment::Sight;
use crate::units::UnitId;

/// A route falling back may come this many metres nearer an enemy that
/// is already within `fall_back_m` than the unit was when it set off, at
/// most: room for a road's bends.
pub const NEARER_SLACK_M: f64 = 50.0;

/// An enemy unit: its side's label for it, and where it is.
pub(super) type Known = (String, Point);

/// What a unit that falls back goes by.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Retreat {
    /// Where it sets off from.
    pub(super) here: Point,
    /// The ground it has covered, ending where it sets off from.
    pub(super) came: Vec<Point>,
    /// The enemy units it must get farther from: those in its contact.
    pub(super) from: Vec<Known>,
    /// The enemy units its route must keep away from: those in its
    /// contact, and every other one its side knows of.
    pub(super) enemies: Vec<Known>,
    /// The other units of its side on the map.
    pub(super) friends: Vec<(UnitId, Point)>,
}

/// A way out that a unit found.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct WayOut {
    pub(super) route: Route,
    pub(super) description: Description,
    /// Why it goes that way, in words.
    pub(super) why: String,
}

/// What shuts every way a unit could fall back.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct NoWay {
    /// The place its instruction names, if it names one, and what shuts
    /// it.
    told: Option<(Point, Shut)>,
    /// The enemy units that shut the ways around it, in the order of their
    /// labels.
    enemies: Vec<String>,
    /// Whether the ground shuts any of them.
    ground: bool,
}

/// What keeps a unit from the place its instruction names.
#[derive(Clone, Debug, PartialEq)]
enum Shut {
    /// It stands there already.
    There,
    /// It can't get there.
    Ground,
    /// An enemy unit is near the place, or near where the unit would have
    /// to stop short of it.
    Near(String),
    /// The way there passes an enemy unit.
    Passes(String),
}

/// Points along a route: each bend, and every 25 m between.
pub(super) fn along(route: &Route) -> impl Iterator<Item = Point> + '_ {
    let first = route.points.first().copied();
    first
        .into_iter()
        .chain(route.points.windows(2).flat_map(|w| {
            let (a, b) = (w[0], w[1]);
            let steps = (distance_m(a, b) / 25.0).ceil().max(1.0) as i32;
            (1..=steps).map(move |k| {
                let f = f64::from(k) / f64::from(steps);
                [
                    a[0] + (f64::from(b[0] - a[0]) * f).round() as i32,
                    a[1] + (f64::from(b[1] - a[1]) * f).round() as i32,
                ]
            })
        }))
}

/// The enemy unit nearest a place, and how far it is, if there are any.
fn nearest(enemies: &[Known], p: Point) -> Option<(&str, f64)> {
    enemies
        .iter()
        .map(|(label, e)| (label.as_str(), distance_m(p, *e)))
        .min_by(|a, b| a.1.total_cmp(&b.1))
}

impl Retreat {
    /// What a unit in a contact goes by: it falls back from the enemy units
    /// it is `fighting` and keeps away from every one `known` too. Should
    /// none be left in its contact, it falls back from those known.
    pub(super) fn new(
        here: Point,
        came: Vec<Point>,
        fighting: Vec<Known>,
        known: Vec<Known>,
        friends: Vec<(UnitId, Point)>,
    ) -> Retreat {
        Retreat {
            here,
            came,
            from: if fighting.is_empty() {
                known.clone()
            } else {
                fighting.clone()
            },
            enemies: fighting.into_iter().chain(known).collect(),
            friends,
        }
    }

    /// How far the nearest enemy unit is from a place.
    fn nearest_m(&self, p: Point) -> f64 {
        nearest(&self.enemies, p).map_or(f64::INFINITY, |(_, d)| d)
    }

    /// The enemy units a route comes too near: within `reach` or, for one
    /// nearer than that where the route begins, more than
    /// [`NEARER_SLACK_M`] nearer than it was there.
    fn passed(&self, route: &Route, reach: f64) -> impl Iterator<Item = &str> + use<'_> {
        let points: Vec<Point> = along(route).collect();
        self.enemies.iter().filter_map(move |(label, e)| {
            let least = (distance_m(self.here, *e) - NEARER_SLACK_M).min(reach);
            points
                .iter()
                .any(|p| distance_m(*p, *e) < least)
                .then_some(label.as_str())
        })
    }

    /// The route to the place the unit's instruction names, or what shuts
    /// it. The place may be far, but the route there must end clear of the
    /// enemy, even where it stops short, and keep away from the enemy on
    /// the way.
    fn as_told(&self, mover: &Mover<'_>, reach: f64, to: Point) -> Result<Route, Shut> {
        if let Some((label, d)) = nearest(&self.enemies, to)
            && d <= reach
        {
            return Err(Shut::Near(label.to_string()));
        }
        let route = mover.route(self.here, &[], to).map_err(|_| Shut::Ground)?;
        if route.length_m() < 1.0 {
            return Err(if route.reached {
                Shut::There
            } else {
                Shut::Ground
            });
        }
        if let Some((label, d)) = nearest(&self.enemies, route.end())
            && d <= reach
        {
            return Err(Shut::Near(label.to_string()));
        }
        if let Some(label) = self.passed(&route, reach).next() {
            return Err(Shut::Passes(label.to_string()));
        }
        Ok(route)
    }

    /// The place `back_m` back along the way the unit came: `None` when it
    /// has come less than half that far.
    fn way_back(&self, back_m: f64) -> Option<Point> {
        let mut left = back_m;
        for w in self.came.windows(2).rev() {
            let (from, to) = (w[1], w[0]);
            let d = distance_m(from, to);
            if d > 0.0 && d >= left {
                let f = left / d;
                let step = |a: i32, b: i32| a + (f64::from(b - a) * f).round() as i32;
                return Some([step(from[0], to[0]), step(from[1], to[1])]);
            }
            left -= d;
        }
        (back_m - left >= back_m / 2.0).then(|| self.came[0])
    }

    /// Where the unit falls back to, by a `mover` of its type, or what
    /// shuts every way it could take. `told` is the place its instruction
    /// names, for a withdrawal, and `reach` is `fall_back_m`.
    pub(super) fn way_out(
        &self,
        mover: &Mover<'_>,
        terrain: &Terrain,
        reach: f64,
        told: Option<Point>,
    ) -> Result<WayOut, NoWay> {
        let mut no_way = NoWay {
            told: None,
            enemies: Vec::new(),
            ground: false,
        };
        if let Some(to) = told {
            match self.as_told(mover, reach, to) {
                Ok(route) => {
                    return Ok(WayOut {
                        description: mover.describe(&route, terrain),
                        route,
                        why: format!(
                            "the place its instruction names, with no enemy reported within {} of it",
                            distance(reach)
                        ),
                    });
                }
                Err(shut) => no_way.told = Some((to, shut)),
            }
        }

        // Friends behind it: farther from the enemy than it is now. One
        // nearer the enemy is no way back.
        let here = self.here;
        let behind = self.nearest_m(here);
        let friends: Vec<(&str, Point)> = self
            .friends
            .iter()
            .filter(|(_, p)| self.enemies.is_empty() || self.nearest_m(*p) > behind)
            .map(|(id, p)| (id.as_str(), *p))
            .collect();
        // The places to try: the way back first, then one every 22.5
        // degrees. A place beyond the map's edge becomes the nearest
        // place 10 m inside it.
        let (width, height) = terrain.frame().size_dm();
        let around = (0..16).map(|k| {
            let bearing = (f64::from(k) * 22.5).to_radians();
            [
                (here[0] + (bearing.sin() * reach * 10.0).round() as i32).clamp(100, width - 100),
                (here[1] + (bearing.cos() * reach * 10.0).round() as i32).clamp(100, height - 100),
            ]
        });
        let targets = self
            .way_back(reach)
            .map(|p| (true, p))
            .into_iter()
            .chain(around.map(|p| (false, p)));
        // The best place so far: the way back, among trees or buildings,
        // how far from the nearest friend in 100 m steps, and how far
        // from the enemy.
        let mut best: Option<((bool, bool, i64, f64), Route)> = None;
        let mut tried = BTreeSet::new();
        for (came, target) in targets {
            if !tried.insert(target) {
                continue;
            }
            let Ok(route) = mover.route(here, &[], target) else {
                no_way.ground = true;
                continue;
            };
            let end = route.end();
            if route.length_m() > 2.0 * reach || distance_m(here, end) < reach / 2.0 {
                no_way.ground = true;
                continue;
            }
            let nearer = self
                .from
                .iter()
                .filter(|(_, e)| distance_m(end, *e) <= distance_m(here, *e))
                .map(|(label, _)| label.as_str());
            let mut shut = nearer.chain(self.passed(&route, reach)).peekable();
            if shut.peek().is_some() {
                no_way.enemies.extend(shut.map(String::from));
                continue;
            }
            let cover = hiding_at(terrain, end) != Hiding::Open;
            let friend = friends
                .iter()
                .map(|(_, f)| distance_m(end, *f))
                .fold(f64::INFINITY, f64::min);
            let steps = if friend.is_finite() {
                (friend / 100.0).round() as i64
            } else {
                i64::MAX
            };
            let key = (came, cover, steps, self.nearest_m(end));
            let better = match &best {
                None => true,
                Some(((b, c, s, e), _)) => came
                    .cmp(b)
                    .then(cover.cmp(c))
                    .then(s.cmp(&steps))
                    .then(key.3.total_cmp(e))
                    .is_gt(),
            };
            if better {
                best = Some((key, route));
            }
            // Nothing beats the way it came, which is tried first.
            if came {
                break;
            }
        }
        let Some(((came, ..), route)) = best else {
            no_way.enemies.sort_by_key(|label| label_order(label));
            no_way.enemies.dedup();
            return Err(no_way);
        };
        let end = route.end();

        let mut reasons = Vec::new();
        if came {
            reasons.push("back the way it came".to_string());
        }
        let mut near: Vec<&str> = self
            .enemies
            .iter()
            .filter(|(label, e)| !label.is_empty() && distance_m(here, *e) <= 3.0 * reach)
            .map(|(label, _)| label.as_str())
            .collect();
        near.sort_by_key(|label| label_order(label));
        near.dedup();
        reasons.push(match near.as_slice() {
            [] => "away from the enemy".to_string(),
            labels => format!("away from {}", labels.join(" and ")),
        });
        let hiding = hiding_at(terrain, end);
        if hiding != Hiding::Open {
            reasons.push(format!("to cover {}", hiding.label()));
        }
        if let Some((friend, d)) = friends
            .iter()
            .map(|(id, f)| (*id, distance_m(end, *f)))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .filter(|(_, d)| *d <= 2.0 * reach)
        {
            reasons.push(format!("{} from {friend}", distance(d)));
        }
        Ok(WayOut {
            description: mover.describe(&route, terrain),
            route,
            why: reasons.join(", "),
        })
    }
}

impl NoWay {
    /// Why there is no way out, in words. `grid` writes a place as a grid
    /// reference, and `reach` is `fall_back_m`.
    pub(super) fn reason(&self, reach: f64, grid: impl Fn(Point) -> String) -> String {
        let near = distance(reach);
        let told = self.told.as_ref().map(|(to, shut)| {
            let place = format!("{}, the place its instruction names", grid(*to));
            match shut {
                Shut::There => format!("it stands at {place}, already"),
                Shut::Ground => format!("it can't get to {place}"),
                Shut::Near(enemy) => format!("{enemy} is within {near} of {place}"),
                Shut::Passes(enemy) => {
                    format!("the way to {place}, passes within {near} of {enemy}")
                }
            }
        });
        let every = if told.is_some() {
            "every other way out"
        } else {
            "every way out"
        };
        let around = match self.enemies.as_slice() {
            [] => format!("the ground closes {every}"),
            enemies => {
                let (last, rest) = enemies.split_last().expect("not empty");
                let (all, one) = if rest.is_empty() {
                    (last.clone(), "it")
                } else {
                    (format!("{} or {last}", rest.join(", ")), "one of them")
                };
                let ground = if self.ground {
                    ", or is closed by the ground"
                } else {
                    ""
                };
                format!("{every} leads nearer {all}, or passes within {near} of {one}{ground}")
            }
        };
        match told {
            Some(told) => format!("{told}, and {around}"),
            None => around,
        }
    }
}

impl World {
    /// Where a unit in contact falls back to: `None` when there is nowhere
    /// safe. `told` is the place its instruction names, for a withdrawal.
    pub(super) fn way_out(&self, unit: usize, told: Option<Point>) -> Option<WayOut> {
        let reach = self.scenario.stats.contact.fall_back_m;
        self.retreat(unit)
            .way_out(&self.mover(unit), &self.scenario.terrain, reach, told)
            .ok()
    }

    /// What a unit that falls back now goes by: the enemy units in its
    /// contact, where they really are, and those its side knows of, where
    /// its picture puts them. Should none be left in its contact, it falls
    /// back from those it knows of.
    fn retreat(&self, unit: usize) -> Retreat {
        let side = self.units[unit].side;
        let fighting: Vec<Known> = self.units[unit]
            .contact
            .and_then(|id| self.contacts.get(&id))
            .map(|c| {
                c.members
                    .iter()
                    .filter(|&&e| self.units[e].side != side)
                    .map(|&e| (self.label_for(side, e), self.units[e].position(self.now)))
                    .collect()
            })
            .unwrap_or_default();
        self.retreat_from(unit, fighting)
    }

    /// The same as far as the unit's side knows.
    pub(super) fn retreat_as_known(&self, unit: usize) -> Retreat {
        self.retreat_from(unit, self.fighting_as_known(&self.units[unit]))
    }

    /// The enemy units a unit's side was told are in its contact, where the
    /// side's picture puts them, however old its report.
    pub(super) fn fighting_as_known(&self, unit: &Unit) -> Vec<Known> {
        let side = unit.side;
        unit.contact
            .and_then(|id| self.contacts.get(&id))
            .and_then(|c| c.told.get(&side))
            .map(|told| {
                told.iter()
                    .filter_map(|&e| self.sides[&side].entry(&self.units[e].id))
                    .map(|s| (s.label.clone(), s.at))
                    .collect()
            })
            .unwrap_or_default()
    }

    fn retreat_from(&self, unit: usize, fighting: Vec<Known>) -> Retreat {
        let u = &self.units[unit];
        Retreat::new(
            u.position(self.now),
            u.came(self.now),
            fighting,
            self.known_enemies(u.side, Sight::Suspected),
            self.friends_of(unit),
        )
    }

    /// The other units of a unit's side on the map, and where they are.
    pub(super) fn friends_of(&self, unit: usize) -> Vec<(UnitId, Point)> {
        let side = self.units[unit].side;
        self.units
            .iter()
            .enumerate()
            .filter(|(i, u)| *i != unit && u.side == side && u.on_map())
            .map(|(_, u)| (u.id.clone(), u.position(self.now)))
            .collect()
    }

    /// Why a unit in contact finds nowhere to fall back to, in words, as
    /// far as its side knows. `told` is the place its instruction names,
    /// for a withdrawal.
    pub(super) fn no_way_out(&self, unit: usize, told: Option<Point>) -> String {
        let reach = self.scenario.stats.contact.fall_back_m;
        let terrain = &self.scenario.terrain;
        match self
            .retreat_as_known(unit)
            .way_out(&self.mover(unit), terrain, reach, told)
        {
            Err(no_way) => no_way.reason(reach, |p| self.grid(p)),
            Ok(way) => format!(
                "the enemy is not where its side's reports put it: by them, it could have gone to {}",
                self.grid(way.route.end())
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock;
    use crate::field::log::Event;
    use crate::field::scenario::{Scenario, short_ref};
    use crate::field::stats::Weather;
    use crate::field::testmap::{m, stats, unit, valley_scenario};
    use crate::units::Side;

    /// The valley, where units fall back 200 m, with these units on it.
    fn valley(units: &str) -> Scenario {
        let mut stats = stats();
        stats.contact.fall_back_m = 200.0;
        valley_scenario(units, true, stats).expect("the scenario loads")
    }

    fn known(places: &[(u32, Point)]) -> Vec<Known> {
        places
            .iter()
            .map(|(n, at)| (format!("enemy {n}"), *at))
            .collect()
    }

    /// Why a column of trucks at `here` can't get away from the enemy units
    /// in its contact and those its side knows of, or where it goes.
    fn trucks(
        here: Point,
        fighting: &[(u32, Point)],
        others: &[(u32, Point)],
        told: Option<Point>,
    ) -> Result<Point, String> {
        let s = valley(&unit("N1", "nato", "truck", here));
        let kind = s.stats.unit_type("truck").expect("trucks");
        let mover = Mover::new(&s.map, &s.stats, kind, Weather::CLEAR);
        Retreat::new(here, vec![here], known(fighting), known(others), vec![])
            .way_out(&mover, &s.terrain, 200.0, told)
            .map(|way| way.route.end())
            .map_err(|no_way| no_way.reason(200.0, |p| short_ref(&s.terrain, p)))
    }

    #[test]
    fn a_unit_with_nowhere_to_go_says_what_shuts_its_ways() {
        // The north-west corner, behind the ridge: the only way out is
        // south.
        let corner = m(30.0, 580.0);
        let out = trucks(corner, &[(1, m(110.0, 590.0))], &[], None).expect("a way");
        assert!(distance_m(out, corner) > 100.0);
        assert_eq!(
            trucks(corner, &[(1, m(30.0, 400.0))], &[], None),
            Err("every way out leads nearer enemy 1, or passes within 200 m of it, or is closed by the ground".into())
        );
        assert_eq!(
            trucks(
                corner,
                &[(10, m(30.0, 400.0))],
                &[(2, m(60.0, 380.0)), (3, m(390.0, 10.0))],
                None
            ),
            Err("every way out leads nearer enemy 2 or enemy 10, or passes within 200 m of one of them, or is closed by the ground".into())
        );

        // What keeps it from the place its instruction names comes first.
        let shut = |to: Point| {
            let error =
                trucks(corner, &[(1, m(30.0, 400.0))], &[], Some(to)).expect_err("there is no way");
            let (told, rest) = error.split_once(", and ").expect("two reasons");
            assert_eq!(
                rest,
                "every other way out leads nearer enemy 1, or passes within 200 m of it, or is closed by the ground"
            );
            told.to_string()
        };
        assert_eq!(
            shut(m(30.0, 300.0)),
            "enemy 1 is within 200 m of FE 4803 9330, the place its instruction names"
        );
        assert_eq!(
            shut(m(100.0, 20.0)),
            "the way to FE 4810 9302, the place its instruction names, passes within 200 m of enemy 1"
        );
        // Clear of enemy 1, though the unit isn't.
        let far = trucks(corner, &[(1, m(390.0, 300.0))], &[], Some(m(100.0, 20.0)));
        assert!(distance_m(far.expect("a way"), m(100.0, 20.0)) < 10.0);
        assert_eq!(
            trucks(corner, &[(1, m(30.0, 340.0))], &[], Some(corner)),
            Err("it stands at FE 4803 9358, the place its instruction names, already, and every other way out leads nearer enemy 1, or passes within 200 m of it, or is closed by the ground".into())
        );
        let ground = NoWay {
            told: Some((corner, Shut::Ground)),
            enemies: Vec::new(),
            ground: true,
        };
        assert_eq!(
            ground.reason(500.0, |_| "FE 4803 9358".into()),
            "it can't get to FE 4803 9358, the place its instruction names, and the ground closes every other way out"
        );
    }

    #[test]
    fn a_side_is_told_why_its_unit_could_not_get_away() {
        // The trucks have no weapons, so they withdraw, but R1 stands
        // where they would have to go.
        let mut world = World::from_scenario(valley(&format!(
            "{}{}",
            unit("N1", "nato", "truck", m(30.0, 580.0)),
            unit("R1", "russia", "infantry", m(30.0, 330.0)),
        )));
        world.run();
        let mut stayed = 0;
        for e in world.view(Some(Side::Nato)) {
            let Event::Consequence {
                unit, no_way_out, ..
            } = &e.event
            else {
                continue;
            };
            assert_eq!(unit, "N1");
            let failed =
                e.text.contains("no safe way to withdraw") || e.text.contains("nowhere safe");
            assert_eq!(no_way_out.is_some(), failed, "{}", e.text);
            if let Some(why) = no_way_out {
                stayed += 1;
                assert!(
                    why.starts_with(
                        "every way out leads nearer enemy 1, or passes within 200 m of it"
                    ),
                    "{why}"
                );
                // The log's own words stay as they were: old worlds are
                // checked against them.
                assert!(!e.text.contains(why), "{}", e.text);
            }
        }
        assert!(
            stayed > 0,
            "it got away: {:#?}",
            world.view(Some(Side::Nato))
        );
        // Russia hears nothing of it.
        assert!(
            world
                .view(Some(Side::Russia))
                .iter()
                .all(|e| !matches!(&e.event, Event::Consequence { unit, .. } if unit == "N1"))
        );
    }

    #[test]
    fn a_reason_never_says_where_the_enemy_really_is() {
        let mut world = World::from_scenario(valley(&format!(
            "{}{}",
            unit("N1", "nato", "truck", m(30.0, 580.0)),
            unit("R1", "russia", "infantry", m(110.0, 590.0)),
        )));
        world.advance_to(clock::parse("08:01").expect("a time"));
        let place = |id: &str| world.units.iter().position(|u| u.id == id).expect("a unit");
        let (n1, r1) = (place("N1"), place("R1"));
        assert!(world.units[n1].contact.is_some());
        assert!(world.way_out(n1, None).is_some());

        // R1 has slipped round to the south since NATO's report of it, and
        // shuts the only way out.
        world.units[r1].at = m(30.0, 330.0);
        assert_eq!(world.way_out(n1, None), None);
        let why = world.no_way_out(n1, None);
        assert!(
            why.starts_with(
                "the enemy is not where its side's reports put it: by them, it could have gone to FE 48"
            ),
            "{why}"
        );
    }
}
