// SPDX-License-Identifier: AGPL-3.0-or-later
//! Runs the Sejny contact test script on the committed Sejny map, and
//! checks sight and contact on real ground: sightings from distance,
//! contacts opened by sight and weapon range or by the ground the units
//! cover touching, surprise in the exchanges, fog, each side's own
//! reports with grid references, and units falling back away from the
//! enemy.

use std::path::PathBuf;
use std::sync::OnceLock;

use olive_drab_sim::events::Visibility;
use olive_drab_sim::field::world::{Entry, Event};
use olive_drab_sim::field::{Scenario, World};
use olive_drab_sim::judgment::Sight;
use olive_drab_sim::units::Side;
use olive_drab_terrain::query::distance_m;

/// The finished run, shared by the tests: it takes a few seconds.
fn run() -> &'static World {
    static WORLD: OnceLock<World> = OnceLock::new();
    WORLD.get_or_init(|| {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../data/scenarios/sejny-contact.toml");
        let scenario = Scenario::load(&path).expect("the Sejny contact script loads");
        let mut world = World::from_scenario(scenario);
        world.run();
        world
    })
}

#[test]
fn units_see_each_other_from_distance_and_fight_by_weapon_range() {
    let world = run();
    let events = world.events();

    // The NATO tanks on the hill see the Russian tanks on road 663 more
    // than a kilometre away, and open fire within their weapons' reach:
    // routine contact, with the 30-minute window.
    let seen = events.iter().find(|e| {
        matches!(&e.event, Event::Seen { watcher, target, .. }
            if watcher == "N3" && target == "R1")
    });
    let seen = seen.expect("N3 sees R1");
    assert!(seen.text.contains("1.1 km away"), "{}", seen.text);
    let first = events
        .iter()
        .find_map(|e| match &e.event {
            Event::ContactOpened {
                units,
                trigger,
                window,
                surprised,
                ..
            } => Some((units, trigger, window, surprised)),
            _ => None,
        })
        .expect("a contact");
    assert_eq!(first.0, &["N3", "R1"]);
    assert!(
        first.1.contains("within its weapons' reach of 2.0 km"),
        "{}",
        first.1
    );
    assert_eq!(*first.2, 30);
    assert!(first.3.is_empty(), "nobody is surprised at that range");
}

#[test]
fn units_that_cannot_see_each_other_meet_at_close_quarters() {
    let world = run();
    let close: Vec<(&Entry, &Vec<String>, &Vec<Side>)> = world
        .events()
        .iter()
        .filter_map(|e| match &e.event {
            Event::ContactOpened {
                units,
                window,
                trigger,
                surprised,
                ..
            } if *window == 15 && trigger.contains("the ground they cover touches") => {
                Some((e, units, surprised))
            }
            _ => None,
        })
        .collect();

    // The Russian carriers run into the NATO screen in the woods, and
    // neither side sees the other first.
    let (_, units, surprised) = close
        .iter()
        .find(|(_, units, _)| units.contains(&"N2".to_string()))
        .expect("a close contact with the screen");
    assert_eq!(*units, &["N2", "R3"]);
    assert_eq!(*surprised, &[Side::Nato, Side::Russia]);

    // In the fog, from 09:15, the Russian infantry walks into the police
    // headquarters before anyone sees it.
    let fog = close
        .iter()
        .filter(|(e, units, _)| {
            e.at.seconds() >= 9 * 3600 + 15 * 60 && units.contains(&"R2".to_string())
        })
        .count();
    assert!(fog >= 1, "no close contact in the fog");
}

#[test]
fn surprise_counts_in_a_contacts_first_exchange() {
    let world = run();
    // In the fog, the Russian infantry walks into NATO's infantry at the
    // police headquarters, which is ready for it: Russia is caught by
    // surprise, and that counts for NATO in the first exchange.
    let id = world
        .events()
        .iter()
        .find_map(|e| match &e.event {
            Event::ContactOpened {
                contact,
                units,
                surprised,
                ..
            } if units.iter().any(|u| u == "N1") && units.iter().any(|u| u == "R2") => {
                assert_eq!(surprised, &[Side::Russia], "{}", e.text);
                Some(*contact)
            }
            _ => None,
        })
        .expect("a contact between N1 and R2");
    let first = world
        .events()
        .iter()
        .find(|e| {
            matches!(e.event, Event::ExchangeJudged { contact, number: 1, .. } if contact == id)
        })
        .expect("its first exchange");
    assert!(first.text.contains("NATO: surprise"), "{}", first.text);
}

#[test]
fn each_side_gets_only_its_own_reports() {
    let world = run();
    for side in Side::BOTH {
        let view = world.view(Some(side));
        // Who saw whom, and why, is for the master record only.
        assert!(
            !view
                .iter()
                .any(|e| matches!(e.event, Event::Seen { .. } | Event::ContactOpened { .. }))
        );
        // No entry the side sees names an enemy unit: reports call them
        // enemy 1, enemy 2 and so on.
        let enemy: Vec<String> = world
            .units()
            .filter(|u| u.side != side)
            .map(|u| u.id.clone())
            .collect();
        for e in &view {
            let words: Vec<&str> = e.text.split(|c: char| !c.is_alphanumeric()).collect();
            assert!(
                !enemy.iter().any(|id| words.contains(&id.as_str())),
                "{side} sees {}",
                e.text
            );
        }
        // Each report's grid reference is as precise as it is sure: to
        // 10 m confirmed, 100 m reported and 1 km suspected.
        let reports: Vec<(&String, Sight)> = view
            .iter()
            .filter_map(|e| match &e.event {
                Event::Report { at, confidence, .. } => Some((at, *confidence)),
                _ => None,
            })
            .collect();
        assert!(!reports.is_empty(), "{side} has no reports");
        for (at, sight) in reports {
            let digits = match sight {
                Sight::Confirmed => 4,
                Sight::Reported => 3,
                _ => 2,
            };
            let parts: Vec<&str> = at.split(' ').collect();
            assert_eq!(parts.len(), 3, "{at}");
            assert!(
                parts[1].len() == digits && parts[2].len() == digits,
                "{at} is not {sight:?}"
            );
        }
        // A side's own units' reports reach only that side.
        assert!(
            world
                .events()
                .iter()
                .filter(|e| matches!(e.event, Event::Report { .. }))
                .all(|e| matches!(e.to, Visibility::Side(_)))
        );
    }
}

#[test]
fn units_fall_back_away_from_the_enemy() {
    let world = run();
    let falls: Vec<(&String, &String, &String)> = world
        .events()
        .iter()
        .filter_map(|e| match &e.event {
            Event::FallingBack { unit, to, why, .. } => Some((unit, to, why)),
            _ => None,
        })
        .collect();
    // The NATO tanks on the hill, beaten by the Russian tanks, give
    // ground away from them: the second time, to cover among buildings.
    assert!(
        falls.iter().any(|(u, _, why)| *u == "N3"
            && why.starts_with("away from enemy 1")
            && why.ends_with("to cover among buildings")),
        "{falls:?}"
    );
    // The screen's instruction names a place by the police headquarters
    // to withdraw to, and NATO knows of no enemy near it, so the screen
    // goes there.
    assert!(
        falls.iter().any(|(u, to, why)| *u == "N2"
            && *to == "FE 5365 9745"
            && why.starts_with("the place its instruction names")),
        "{falls:?}"
    );
    // The Russian infantry, beaten back at the police headquarters, goes
    // back the way it came, clear of the NATO infantry there.
    let (_, to, _) = falls
        .iter()
        .find(|(u, _, why)| *u == "R2" && why.starts_with("back the way it came"))
        .expect("R2 falls back the way it came");
    let frame = *world.scenario().terrain.frame();
    let to = frame.point_of(to).expect("a grid reference");
    let n1 = world.unit("N1").expect("N1").at;
    assert!(distance_m(to, n1) > 400.0, "R2 falls back next to N1");
}

#[test]
fn units_move_continuously_on_the_map() {
    let world = run();
    let frame = *world.scenario().terrain.frame();
    for unit in world.units() {
        // Each move, falling back included, starts where the last one
        // ended: no unit jumps.
        let mut here = unit.start;
        for leg in &unit.legs {
            assert_eq!(leg.route.points[0], here, "{} jumped", unit.id);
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
