// SPDX-License-Identifier: AGPL-3.0-or-later
//! Runs the scripted Brackenford Day 1 from start to finish.

use std::path::PathBuf;

use olive_drab_sim::events::Event;
use olive_drab_sim::units::Side;
use olive_drab_sim::{Scenario, World, clock};

fn day1() -> Scenario {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../data/scenarios/brackenford-day1.toml");
    Scenario::load(&path).expect("the Day 1 script loads")
}

fn run(seed: Option<u64>) -> World {
    let mut world = World::from_scenario(day1(), seed);
    world.run();
    world
}

fn log_json(world: &World) -> Vec<String> {
    world
        .events()
        .iter()
        .map(|e| serde_json::to_string(e).expect("serializes"))
        .collect()
}

#[test]
fn the_day_runs_to_the_final_control_check() {
    let world = run(None);
    let outcome = world.outcome().expect("the day ended");
    assert_eq!(outcome.ended_at, clock::parse("22:00").unwrap());
    assert!(!outcome.early);
    assert_eq!(
        outcome.stats.rule_gaps, 0,
        "the day hit a case no rule covers"
    );
    assert!(outcome.stats.contacts > 0 && outcome.stats.exchanges > 0);
    let last = world.events().last().expect("a log");
    assert!(matches!(last.event, Event::ScenarioEnded { .. }));
}

#[test]
fn many_seeds_run_cleanly() {
    for seed in 1..=40 {
        let world = run(Some(seed));
        let outcome = world.outcome().expect("the day ended");
        assert_eq!(outcome.stats.rule_gaps, 0, "seed {seed} hit a rule gap");
        // Every unit is still on the map and in a real sector.
        for unit in world.units() {
            assert!(
                world.map().contains(&unit.sector),
                "seed {seed}: {} is off the map",
                unit.id
            );
        }
    }
}

#[test]
fn the_same_seed_gives_the_same_day() {
    assert_eq!(log_json(&run(Some(7))), log_json(&run(Some(7))));
}

#[test]
fn different_seeds_give_different_rolls() {
    let rolls = |world: &World| -> Vec<(u8, u8)> {
        world
            .events()
            .iter()
            .filter_map(|e| match e.event {
                Event::ExchangeRolled {
                    nato_roll,
                    russia_roll,
                    ..
                } => Some((nato_roll, russia_roll)),
                _ => None,
            })
            .collect()
    };
    let first = rolls(&run(Some(1)));
    assert!((2..=6).any(|seed| rolls(&run(Some(seed))) != first));
}

#[test]
fn each_side_sees_only_what_it_could_know() {
    let world = run(None);
    for side in Side::BOTH {
        let enemy_ids: Vec<String> = world
            .units()
            .filter(|u| u.side != side)
            .map(|u| format!("\"{}\"", u.id))
            .collect();
        let view = world.view(Some(side));
        assert!(
            view.len() < world.events().len(),
            "the master record holds more than any side sees"
        );
        for (i, entry) in view.iter().enumerate() {
            assert!(entry.to.shown_to(side));
            assert_eq!(
                entry.seq,
                i as u64 + 1,
                "gaps in a side's numbering would hint at hidden events"
            );
            let json = serde_json::to_string(entry).expect("serializes");
            for id in &enemy_ids {
                assert!(
                    !json.contains(id.as_str()),
                    "{side} would see enemy unit {id}: {json}"
                );
            }
        }
    }
}
