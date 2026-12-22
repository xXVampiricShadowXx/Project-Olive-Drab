// SPDX-License-Identifier: AGPL-3.0-or-later
//! Runs the Sejny day, a whole scripted day on the committed Sejny map,
//! and checks stage 1's gate: the day runs start to finish with no call
//! left for a person. On the way, units come onto the map and leave it by
//! their sides' ways, objectives change hands, cover counts in the
//! exchanges, fire near protected sites is noted, and the day ends with
//! its result on the objectives.

use std::path::PathBuf;
use std::sync::OnceLock;

use olive_drab_sim::clock;
use olive_drab_sim::events::Visibility;
use olive_drab_sim::field::control::Outcome;
use olive_drab_sim::field::world::Event;
use olive_drab_sim::field::{Scenario, World};
use olive_drab_sim::units::Side;

fn load() -> World {
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data/scenarios/sejny-day.toml");
    World::from_scenario(Scenario::load(&path).expect("the Sejny day loads"))
}

/// The finished day, shared by the tests: it takes a few seconds.
fn run() -> &'static World {
    static WORLD: OnceLock<World> = OnceLock::new();
    WORLD.get_or_init(|| {
        let mut world = load();
        world.run();
        world
    })
}

#[test]
fn the_day_runs_start_to_finish_with_no_call_left_for_a_person() {
    let world = run();
    assert!(world.has_ended());
    assert_eq!(clock::format(world.now()), "D1 22:00");

    // Every contact report is answered by standing instructions, and no
    // unit waits out a deadline for the default response (J5).
    for e in world.events() {
        match &e.event {
            Event::ContactReport { awaiting, .. } => {
                assert!(awaiting.is_empty(), "{} {}", e.time, e.text);
            }
            Event::ResponseChosen { source, .. } => {
                assert!(
                    !source.starts_with("no instruction by the deadline"),
                    "{} {}",
                    e.time,
                    e.text
                );
            }
            _ => {}
        }
    }
    let contacts = world.contacts().count();
    assert!(contacts >= 5, "only {contacts} contacts");

    // The day ends with its result, for everyone to see.
    let last: Vec<&olive_drab_sim::field::world::Entry> =
        world.events().iter().rev().take(2).collect();
    assert!(
        matches!(last[1].event, Event::DayResult { .. }) && last[1].to == Visibility::Public,
        "{}",
        last[1].text
    );
    assert!(
        matches!(last[0].event, Event::SecondaryConditions { .. }),
        "{}",
        last[0].text
    );
    let result = world.control().result.as_ref().expect("a result");
    assert_eq!(result.unable, None);
    assert!(last[1].text.starts_with("Result: "), "{}", last[1].text);
    // Russia ends the day holding the bridge on national road 16, so
    // NATO does not hold every primary objective.
    assert_ne!(result.outcome, Outcome::Win(Side::Nato));
    assert!(result.tally.russia[0] >= 1, "{:?}", result.tally);
}

#[test]
fn units_come_and_go_by_their_sides_ways() {
    let world = run();
    let came: Vec<(String, String, String)> = world
        .events()
        .iter()
        .filter_map(|e| match &e.event {
            Event::EnteredMap { unit, way, .. } => {
                Some((unit.clone(), e.time.clone(), way.clone()))
            }
            _ => None,
        })
        .collect();
    let south = "the south edge, from national road 16 to the south-east corner";
    let expected = [
        ("R1", "D1 08:00", south),
        ("R2", "D1 08:00", south),
        ("R3", "D1 08:00", south),
        ("R4", "D1 08:00", south),
        ("N7", "D1 09:30", "national road 16 east, toward Lithuania"),
        ("R5", "D1 10:00", south),
        ("R6", "D1 10:00", south),
        ("R7", "D1 10:00", south),
        ("N8", "D1 11:00", "road 653 west, toward Suwałki"),
        ("R8", "D1 13:00", south),
        ("R9", "D1 13:00", south),
        ("R10", "D1 13:00", south),
        ("N9", "D1 14:00", "road 651 west"),
    ];
    assert_eq!(
        came,
        expected
            .iter()
            .map(|(u, t, w)| (u.to_string(), t.to_string(), w.to_string()))
            .collect::<Vec<_>>()
    );
    // Each side hears only of its own.
    let nato = world.view(Some(Side::Nato));
    assert!(
        nato.iter()
            .all(|e| !e.text.starts_with('R') || !e.text.contains("comes onto the map"))
    );

    // The supply column leaves for Poland: a formal withdrawal.
    let n6 = world.unit("N6").expect("N6");
    let left = n6.left.as_ref().expect("N6 left the map");
    assert_eq!(left.way, "road 653 west, toward Suwałki");
    assert_eq!(left.order, "N6-1");
    assert!(!n6.on_map());
    assert!(world.units().filter(|u| u.left.is_some()).count() == 1);
    assert!(world.units().all(|u| u.arrives.is_none()));
}

#[test]
fn objectives_change_hands_and_protected_sites_are_never_fought_for() {
    let world = run();
    let taken: Vec<(Side, String)> = world
        .events()
        .iter()
        .filter_map(|e| match &e.event {
            Event::ObjectiveChanged {
                objective,
                holder,
                taken_from: Some(_),
                ..
            } => Some((*holder, objective.clone())),
            _ => None,
        })
        .collect();
    assert!(
        taken.contains(&(Side::Russia, "Bridge on DK16".to_string())),
        "{taken:?}"
    );
    // NATO takes something back: the counterattack at dusk.
    assert!(
        taken.iter().any(|(side, _)| *side == Side::Nato),
        "{taken:?}"
    );

    // Protected sites are never objectives, and fire near one is noted in
    // the master record only.
    let control = world.control();
    assert!(!control.protected.is_empty());
    assert!(
        control
            .objectives
            .iter()
            .all(|o| control.protected.iter().all(|p| p.name != o.name))
    );
    let fire: Vec<&olive_drab_sim::field::world::Entry> = world
        .events()
        .iter()
        .filter(|e| matches!(e.event, Event::ProtectedSiteFire { .. }))
        .collect();
    assert!(!fire.is_empty());
    assert!(fire.iter().all(|e| e.to == Visibility::Master));
    for side in Side::BOTH {
        assert!(
            world
                .view(Some(side))
                .iter()
                .all(|e| !e.text.contains("protected sites"))
        );
    }
}

#[test]
fn cover_counts_in_the_exchanges() {
    // NATO holds the town from its buildings, and the band counts the
    // cover in some of the fights there.
    let world = run();
    assert!(
        world
            .events()
            .iter()
            .any(|e| matches!(e.event, Event::ExchangeJudged { .. })
                && e.text.contains("NATO: cover")),
        "no exchange counts NATO's cover"
    );
}

#[test]
fn each_side_has_a_mission_to_read() {
    let world = load();
    for side in Side::BOTH {
        let mission = &world.scenario().missions[&side];
        // One paragraph, however the file breaks its lines.
        assert!(
            !mission.contains('\n') && !mission.contains("  ") && mission.ends_with('.'),
            "{side}: {mission}"
        );
        assert!(
            mission.contains("Sejny") && mission.contains("22:00"),
            "{side}: {mission}"
        );
    }
}

#[test]
fn the_same_script_and_seed_give_the_same_day() {
    // Run again from scratch to noon: the morning comes out the same,
    // event for event.
    let mut again = load();
    let noon = clock::parse("12:00").expect("a time");
    again.advance_to(noon);
    let first: Vec<&str> = run()
        .events()
        .iter()
        .take_while(|e| e.at <= noon)
        .map(|e| e.text.as_str())
        .collect();
    let second: Vec<&str> = again.events().iter().map(|e| e.text.as_str()).collect();
    assert_eq!(first, second);
}
