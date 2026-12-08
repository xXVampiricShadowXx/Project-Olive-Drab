// SPDX-License-Identifier: AGPL-3.0-or-later
//! Runs the Sejny movement test script on the committed Sejny map, and
//! checks that units cross the Marycha and the lakes by the rule owner's
//! crossing rules.

use std::path::PathBuf;
use std::sync::OnceLock;

use olive_drab_sim::field::world::Event;
use olive_drab_sim::field::{Scenario, World};

/// The finished run, shared by the tests: it takes a few seconds.
fn run() -> &'static World {
    static WORLD: OnceLock<World> = OnceLock::new();
    WORLD.get_or_init(|| {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../data/scenarios/sejny-movement.toml");
        let scenario = Scenario::load(&path).expect("the Sejny movement script loads");
        let mut world = World::from_scenario(scenario);
        world.run();
        world
    })
}

/// How each unit crossed water, in order.
fn crossings(world: &World, unit: &str) -> Vec<String> {
    world
        .events()
        .iter()
        .filter_map(|e| match &e.event {
            Event::Crossed {
                unit: u, crossing, ..
            } if u == unit => Some(crossing.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn the_sejny_morning_follows_the_crossing_rules() {
    let world = run();
    let events = world.events();

    // Every order was carried out, and every unit stopped by the end.
    assert!(
        !events
            .iter()
            .any(|e| matches!(e.event, Event::OrderReturned { .. })),
        "an order was returned"
    );
    assert!(
        matches!(
            events.last().expect("a log").event,
            Event::ScenarioEnded { .. }
        ),
        "the log ends with the end of the scenario"
    );
    let still: Vec<&str> = events
        .iter()
        .filter(|e| matches!(e.event, Event::StillMoving { .. }))
        .map(|e| e.text.as_str())
        .collect();
    assert!(still.is_empty(), "{still:?}");

    // Vehicles cross the Marycha by road bridges, and infantry on foot by
    // any bridge.
    assert_eq!(
        crossings(world, "R1"),
        ["crossed the Marycha by the bridge on road 16"]
    );
    assert_eq!(
        crossings(world, "R3"),
        ["crossed the Marycha by the bridge on road 653"]
    );
    assert_eq!(
        crossings(world, "N1"),
        [
            "crossed the Marycha by the bridge on Wileńska",
            "crossed the Marycha by the bridge on Wileńska"
        ]
    );
    // Infantry with assault boats crosses the river away from the
    // bridges.
    assert_eq!(crossings(world, "N3"), ["crossed the Marycha in its boats"]);
    // An amphibious carrier swims across a lake.
    assert_eq!(
        crossings(world, "R2"),
        [
            "crossed the Marycha by the bridge on road 102261B",
            "crossed the Marycha by the bridge on Wileńska",
            "swam across lake Sejny",
        ]
    );
    // The patrol boat, sent to the town office, goes as near as the water
    // takes it and stops short.
    let n4 = world.unit("N4").expect("N4");
    assert!(events.iter().any(|e| matches!(
        &e.event,
        Event::Arrived { unit, short_by: Some(_), .. } if unit == "N4"
    )));
    assert_eq!(world.grid(n4.at), "FE 5345 9832");

    // A new order stops a moving unit, and the hold keeps it where it
    // stopped until the next order.
    let r1 = world.unit("R1").expect("R1");
    assert_eq!(r1.legs.len(), 2);
    assert_ne!(r1.legs[0].route, r1.legs[0].planned, "R1-1 was cut short");
    assert!(events.iter().any(|e| matches!(
        &e.event,
        Event::HoldOrdered { unit, replaces: Some(r), .. } if unit == "N2" && r == "N2-1"
    )));

    // Each unit ends where its last order sent it, or beside it: the
    // trucks stop outside the county office, which they cannot enter.
    let at = |id: &str| world.grid(world.unit(id).expect("a unit").at);
    assert_eq!(at("N1"), "FE 5374 9773");
    assert_eq!(at("N2"), "FE 5372 9800");
    assert_eq!(at("N3"), "FE 5450 9600");
    assert_eq!(at("R2"), "FE 5180 9986");
    assert_eq!(at("R3"), "FE 5374 9774");
    assert_eq!(at("R4"), "FE 5378 9528");
}

#[test]
fn units_move_continuously_on_the_map() {
    let world = run();
    let frame = *world.scenario().terrain.frame();
    for unit in world.units() {
        // Each move starts where the last one ended: no unit jumps.
        let mut here = unit.start;
        for leg in &unit.legs {
            assert_eq!(leg.route.points[0], here, "{} jumped", unit.id);
            // Every point is on the map, and time only goes forward.
            assert!(leg.route.points.iter().all(|p| frame.contains(*p)));
            assert!(leg.route.times.windows(2).all(|t| t[0] <= t[1]));
            here = leg.route.end();
        }
        assert_eq!(
            here, unit.at,
            "{} is not where its last move ended",
            unit.id
        );
    }
}
