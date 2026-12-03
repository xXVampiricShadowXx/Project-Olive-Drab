// SPDX-License-Identifier: AGPL-3.0-or-later
//! The movement aid: how long a route takes.
//!
//! From "Movement aid" in `docs/reference/prototype/timing.md`:
//!
//! - Add the base time of **each sector entered**: 30 minutes for road or
//!   open ground, 45 for broken ground or woods, 60 for dense town or a
//!   difficult crossing.
//! - Add 30 minutes for an unknown route or forced detour.
//! - Apply **one** condition adjustment, the largest that applies.
//! - Round the total up to the next 15-minute multiple.
//! - A commander may order a slower, deliberate movement by stating how
//!   long it takes.
//!
//! **Assumption:** crossing the river at a crossing costs the
//! difficult-crossing time or the far sector's own time, whichever is
//! slower.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap};

use serde::Serialize;

use crate::clock::round_up;
use crate::map::{Map, SectorId};
use crate::rules::MovementTimes;

/// One sector entered along a route.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Leg {
    pub to: SectorId,
    pub minutes: u32,
    pub crossing: bool,
}

/// A planned movement, with the arithmetic shown.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Route {
    pub legs: Vec<Leg>,
    /// Sum of the base times.
    pub base_minutes: u32,
    pub unknown_route_minutes: u32,
    pub condition_minutes: u32,
    /// The adjusted total, rounded up to the next 15 minutes.
    pub rounded_minutes: u32,
    /// The rounded total, or the stated time of a slower, deliberate move.
    pub total_minutes: u32,
}

impl Route {
    pub fn sectors(&self) -> Vec<SectorId> {
        self.legs.iter().map(|l| l.to.clone()).collect()
    }

    /// The arithmetic in words, such as "30 + 60 = 90 min, +15 poor
    /// visibility = 105 min".
    pub fn explain(&self, condition: Option<&str>) -> String {
        let parts: Vec<String> = self.legs.iter().map(|l| l.minutes.to_string()).collect();
        let mut text = if parts.len() > 1 {
            format!("{} = {} min", parts.join(" + "), self.base_minutes)
        } else {
            format!("{} min", self.base_minutes)
        };
        if self.unknown_route_minutes > 0 {
            text += &format!(", +{} unknown route", self.unknown_route_minutes);
        }
        if self.condition_minutes > 0 {
            text += &format!(
                ", +{} {}",
                self.condition_minutes,
                condition.unwrap_or("condition")
            );
        }
        let adjusted = self.base_minutes + self.unknown_route_minutes + self.condition_minutes;
        if adjusted != self.base_minutes {
            text += &format!(" = {adjusted} min");
        }
        if self.rounded_minutes != adjusted {
            text += &format!(", rounded up to {} min", self.rounded_minutes);
        }
        if self.total_minutes != self.rounded_minutes {
            text += &format!(", taken at a deliberate pace as {} min", self.total_minutes);
        }
        text
    }

    /// Minutes for each leg as the unit moves: the base times, with every
    /// minute added beyond them on the last leg, so the unit reaches the
    /// sectors along the way at their base times.
    pub fn leg_times(&self) -> Vec<u32> {
        let mut times: Vec<u32> = self.legs.iter().map(|l| l.minutes).collect();
        if let Some(last) = times.last_mut() {
            *last += self.total_minutes - self.base_minutes;
        }
        times
    }
}

/// Minutes to move from `from` into the neighbor `to`, or `None` when the
/// two are not linked for movement.
pub fn leg_minutes(map: &Map, times: &MovementTimes, from: &str, to: &str) -> Option<(u32, bool)> {
    let link = map.link(from, to)?;
    let terrain = times.for_terrain(map.terrain(to));
    let minutes = if link.crossing {
        terrain.max(times.difficult_crossing)
    } else {
        terrain
    };
    Some((minutes, link.crossing))
}

/// The fastest route from `from` to `to` as the list of sectors entered.
/// Ties go to the route through alphabetically earlier sectors, so the
/// answer never depends on chance.
pub fn fastest_route(
    map: &Map,
    times: &MovementTimes,
    from: &str,
    to: &str,
) -> Option<Vec<SectorId>> {
    if from == to {
        return Some(Vec::new());
    }
    let mut best: BTreeMap<SectorId, u32> = BTreeMap::new();
    let mut came_from: BTreeMap<SectorId, SectorId> = BTreeMap::new();
    let mut queue = BinaryHeap::new();
    best.insert(from.to_string(), 0);
    queue.push(Reverse((0u32, from.to_string())));
    while let Some(Reverse((cost, here))) = queue.pop() {
        if here == to {
            break;
        }
        if best.get(&here).is_some_and(|&b| cost > b) {
            continue;
        }
        for link in map.links(&here) {
            let (minutes, _) = leg_minutes(map, times, &here, &link.to).expect("linked");
            let next = cost + minutes;
            if best.get(&link.to).is_none_or(|&b| next < b) {
                best.insert(link.to.clone(), next);
                came_from.insert(link.to.clone(), here.clone());
                queue.push(Reverse((next, link.to.clone())));
            }
        }
    }
    if !came_from.contains_key(to) {
        return None;
    }
    let mut path = vec![to.to_string()];
    let mut at = to.to_string();
    while let Some(prev) = came_from.get(&at) {
        if prev == from {
            break;
        }
        path.push(prev.clone());
        at = prev.clone();
    }
    path.reverse();
    Some(path)
}

/// Minutes along the fastest route, or `None` if there is no route.
pub fn travel_minutes(map: &Map, times: &MovementTimes, from: &str, to: &str) -> Option<u32> {
    let route = fastest_route(map, times, from, to)?;
    let mut here = from.to_string();
    let mut total = 0;
    for sector in route {
        total += leg_minutes(map, times, &here, &sector)?.0;
        here = sector;
    }
    Some(total)
}

/// What a move order asks for.
#[derive(Clone, Debug, Default)]
pub struct MoveRequest<'a> {
    pub from: &'a str,
    pub to: &'a str,
    /// Every sector entered, in order. Empty means the fastest route.
    pub route: &'a [SectorId],
    pub unknown_route: bool,
    /// The largest active condition adjustment for movement.
    pub condition_minutes: u32,
    /// A deliberate, slower movement's stated time.
    pub at_least_minutes: Option<u32>,
}

/// Plans a move order: checks the route, times each leg, and applies the
/// unknown-route time, one condition adjustment and the rounding.
pub fn plan(map: &Map, times: &MovementTimes, req: &MoveRequest) -> Result<Route, String> {
    if !map.contains(req.to) {
        return Err(format!("{} is not on the map", req.to));
    }
    if req.from == req.to {
        return Err(format!("the unit is already in {}", req.to));
    }
    let sectors: Vec<SectorId> = if req.route.is_empty() {
        fastest_route(map, times, req.from, req.to)
            .ok_or_else(|| format!("there is no route from {} to {}", req.from, req.to))?
    } else {
        if req.route.last().map(String::as_str) != Some(req.to) {
            return Err(format!("the route should end at {}", req.to));
        }
        req.route.to_vec()
    };
    let mut legs = Vec::new();
    let mut here = req.from.to_string();
    for sector in &sectors {
        let (minutes, crossing) = leg_minutes(map, times, &here, sector).ok_or_else(|| {
            if map.are_neighbors(&here, sector) {
                format!("{here} and {sector} are on opposite banks with no crossing between them")
            } else {
                format!("{sector} is not next to {here}")
            }
        })?;
        legs.push(Leg {
            to: sector.clone(),
            minutes,
            crossing,
        });
        here = sector.clone();
    }
    let base_minutes: u32 = legs.iter().map(|l| l.minutes).sum();
    let unknown_route_minutes = if req.unknown_route {
        times.unknown_route
    } else {
        0
    };
    let adjusted = base_minutes + unknown_route_minutes + req.condition_minutes;
    let rounded_minutes = round_up(adjusted, times.round_to);
    let total_minutes = rounded_minutes.max(req.at_least_minutes.unwrap_or(0));
    Ok(Route {
        legs,
        base_minutes,
        unknown_route_minutes,
        condition_minutes: req.condition_minutes,
        rounded_minutes,
        total_minutes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{base_map, timing};

    fn plan_move(from: &str, to: &str) -> Result<Route, String> {
        plan(
            &base_map(),
            &timing().movement,
            &MoveRequest {
                from,
                to,
                ..Default::default()
            },
        )
    }

    #[test]
    fn one_sector_costs_the_entered_sectors_time() {
        // Open or road: 30. Broken or woods: 45. Built: 60.
        assert_eq!(plan_move("A2", "B2").unwrap().total_minutes, 30);
        assert_eq!(plan_move("B2", "C2").unwrap().total_minutes, 30);
        assert_eq!(plan_move("A2", "A1").unwrap().total_minutes, 45);
        assert_eq!(plan_move("C2", "C3").unwrap().total_minutes, 60);
    }

    #[test]
    fn multi_sector_routes_add_each_sector() {
        // "Do not choose one terrain category for the entire route when
        // sectors differ."
        let route = plan_move("A2", "C3").unwrap();
        assert_eq!(route.sectors(), ["B2", "C2", "C3"]);
        assert_eq!(route.base_minutes, 30 + 30 + 60);
        assert_eq!(route.total_minutes, 120);
    }

    #[test]
    fn the_river_is_crossed_at_a_crossing_and_takes_60() {
        let route = plan_move("C4", "C5").unwrap();
        assert_eq!(
            route.legs[0],
            Leg {
                to: "C5".into(),
                minutes: 60,
                crossing: true
            }
        );
        // B4 to B5 has no crossing, so the route goes round by C4 and C5.
        let route = plan_move("B4", "B5").unwrap();
        assert_eq!(route.sectors(), ["C4", "C5", "B5"]);
        assert_eq!(route.total_minutes, 60 + 60 + 30);
    }

    #[test]
    fn a_named_route_must_be_connected() {
        let map = base_map();
        let times = timing().movement;
        let bad = ["B5".to_string()];
        let req = MoveRequest {
            from: "B4",
            to: "B5",
            route: &bad,
            ..Default::default()
        };
        let err = plan(&map, &times, &req).unwrap_err();
        assert!(err.contains("no crossing"), "{err}");
    }

    #[test]
    fn one_condition_adjustment_then_rounding() {
        let map = base_map();
        let times = timing().movement;
        let req = MoveRequest {
            from: "A2",
            to: "C2",
            condition_minutes: 15,
            ..Default::default()
        };
        let route = plan(&map, &times, &req).unwrap();
        assert_eq!(route.total_minutes, 75);
        assert_eq!(
            route.explain(Some("poor visibility")),
            "30 + 30 = 60 min, +15 poor visibility = 75 min"
        );
        // The extra time goes on the last leg.
        assert_eq!(route.leg_times(), [30, 45]);
    }

    #[test]
    fn unknown_route_and_deliberate_movement() {
        let map = base_map();
        let times = timing().movement;
        let req = MoveRequest {
            from: "A2",
            to: "B2",
            unknown_route: true,
            ..Default::default()
        };
        assert_eq!(plan(&map, &times, &req).unwrap().total_minutes, 60);
        let req = MoveRequest {
            from: "A2",
            to: "B2",
            at_least_minutes: Some(50),
            ..Default::default()
        };
        assert_eq!(plan(&map, &times, &req).unwrap().total_minutes, 50);
    }

    #[test]
    fn fastest_route_ties_are_stable() {
        let map = base_map();
        let times = timing().movement;
        let a = fastest_route(&map, &times, "F3", "D4").unwrap();
        let b = fastest_route(&map, &times, "F3", "D4").unwrap();
        assert_eq!(a, b);
        assert_eq!(travel_minutes(&map, &times, "F3", "D4"), Some(180));
    }
}
