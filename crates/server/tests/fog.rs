// SPDX-License-Identifier: AGPL-3.0-or-later
//! Leak tests: a seat gets what its side may know, and nothing else.
//!
//! The strongest check plays the same world twice, the second time with
//! everything about the enemy that a side cannot know changed: the
//! enemy's unit names and callsigns, its orders' names and purposes, its
//! ways and its side's name, and orders the enemy gives where nobody sees.
//! A seat's messages must come out the same, byte for byte. Anything
//! that let the hidden part through would change them.

use std::collections::BTreeMap;
use std::path::Path;

use olive_drab_server::protocol::{Status, ToClient, Update, View};
use olive_drab_server::view::Feed;
use olive_drab_sim::clock::{self, Time};
use olive_drab_sim::field::scenario::{Action, ActionKind, OnContactText, OrderText};
use olive_drab_sim::field::world::Event;
use olive_drab_sim::field::{Scenario, World};
use olive_drab_sim::orders::Response;
use olive_drab_sim::units::Side;

/// A seed no other number in a run is likely to match, so that finding
/// it in a seat's messages means the seed leaked.
const SEED: u64 = 4_815_162_342;

fn scenario(name: &str) -> Scenario {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../data/scenarios")
        .join(name);
    let mut scenario = Scenario::load(&path).expect("the scenario loads");
    scenario.seed = SEED;
    scenario
}

fn at(time: &str) -> Time {
    clock::parse(time).expect("a time")
}

/// An order given while the world runs: at a moment, by a side.
#[derive(Clone)]
struct Given {
    at: Time,
    side: Side,
    order: OrderText,
}

fn given(time: &str, side: Side, unit: &str, action: ActionKind) -> Given {
    Given {
        at: at(time),
        side,
        order: OrderText::new(unit, action),
    }
}

/// Plays a world to its end, as a server would for a seat of `side`,
/// and returns every message the seat gets, as JSON: a snapshot at the
/// start, then an update each `every` seconds of world time and after
/// each order given, whenever anything changed.
fn messages(scenario: Scenario, side: Side, every: u32, orders: &[Given]) -> Vec<String> {
    let mut world = World::from_scenario(scenario);
    let mut feed = Feed::new(side);
    let json = |m: ToClient| serde_json::to_string(&m).expect("a message writes");
    let mut out = vec![json(ToClient::Snapshot(Box::new(
        feed.snapshot(&world, 1, 0),
    )))];
    let mut orders = orders.iter().peekable();
    let mut t = world.start();
    while !world.has_ended() {
        t = t.plus_seconds(every);
        while let Some(g) = orders.next_if(|g| g.at < t) {
            world.advance_to(g.at);
            world
                .give(g.side, g.order.clone())
                .unwrap_or_else(|e| panic!("{} {}: {e}", g.side, g.order.unit));
            if let Some(u) = feed.update(&world) {
                out.push(json(ToClient::Update(Box::new(u))));
            }
        }
        world.advance_to(t);
        if let Some(u) = feed.update(&world) {
            out.push(json(ToClient::Update(Box::new(u))));
        }
    }
    out
}

/// Gives everything of `side` the other side cannot know new names:
/// callsigns, unit names, order names and purposes, ways and the side's
/// own name. The new callsigns run in the opposite order to the old,
/// so that nothing may depend on how they sort either. Returns the
/// callsigns, old to new.
fn rename(scenario: &mut Scenario, side: Side) -> BTreeMap<String, String> {
    let ours: Vec<usize> = (0..scenario.units.len())
        .filter(|&i| scenario.units[i].side == side)
        .collect();
    let mut calls = BTreeMap::new();
    for (k, &i) in ours.iter().enumerate() {
        let u = &mut scenario.units[i];
        let new = format!("Kestrel{}", 90 - k);
        calls.insert(u.id.clone(), new.clone());
        u.id = new;
        u.name = format!("Hidden formation {}", 90 - k);
    }
    let mut ways = BTreeMap::new();
    if let Some(list) = scenario.ways.get_mut(&side) {
        for (k, w) in list.iter_mut().enumerate() {
            let new = format!("Secret way {k}");
            ways.insert(w.name.clone(), new.clone());
            w.name = new;
        }
    }
    for (k, o) in scenario.orders.iter_mut().enumerate() {
        let Some(new) = calls.get(&o.order.unit) else {
            continue;
        };
        o.order.unit = new.clone();
        o.order.id = format!("Covert-{k}");
        o.order.purpose = format!("Secret intent {k}");
        if let Action::Leave { by, .. } = &mut o.order.action {
            *by = ways[by.as_str()].clone();
        }
    }
    scenario
        .sides
        .insert(side, "The hidden formation".to_string());
    calls
}

/// The words a seat of the other side must never get, once `side` was
/// renamed: its new callsigns, names, order names, purposes and ways,
/// and the seed.
fn canaries(calls: &BTreeMap<String, String>) -> Vec<String> {
    let mut words: Vec<String> = calls.values().cloned().collect();
    words.extend(
        [
            "Hidden formation",
            "Covert-",
            "Secret intent",
            "Secret way",
            "The hidden formation",
        ]
        .map(String::from),
    );
    words.push(SEED.to_string());
    words
}

/// Renames the units in some orders, as the renamed world calls them.
fn renamed(orders: &[Given], calls: &BTreeMap<String, String>) -> Vec<Given> {
    orders
        .iter()
        .map(|g| {
            let mut g = g.clone();
            if let Some(new) = calls.get(&g.order.unit) {
                g.order.unit = new.clone();
            }
            g
        })
        .collect()
}

/// Every message the same, or the first that differs.
fn assert_same(seat: Side, a: &[String], b: &[String]) {
    for (i, (x, y)) in a.iter().zip(b).enumerate() {
        assert_eq!(x, y, "{seat}'s message {i} differs");
    }
    assert_eq!(
        a.len(),
        b.len(),
        "{seat} gets a different number of messages"
    );
}

/// Orders the commanders give during the Sejny day, on top of its
/// script: an instruction for contact, a move, observing and
/// reorganizing, from both sides.
fn day_orders() -> Vec<Given> {
    let mut orders = vec![
        given("D1 08:20", Side::Russia, "R3", ActionKind::Hold),
        given("D1 09:00", Side::Nato, "N5", ActionKind::Observe),
        given("D1 12:40", Side::Russia, "R4", ActionKind::Reorganize),
        given("D1 17:00", Side::Nato, "N2", ActionKind::Reorganize),
    ];
    orders[0].order.on_contact = Some(OnContactText {
        response: Response::Withdraw,
        withdraw_at: None,
        withdraw_to: None,
    });
    let mut moving = given("D1 10:30", Side::Nato, "N4", ActionKind::Move);
    moving.order.to = Some("FE 5290 9620".into());
    orders.push(moving);
    orders.sort_by_key(|g| g.at);
    orders
}

#[test]
fn a_seat_gets_the_same_messages_whatever_the_enemy_is_called() {
    let orders = day_orders();
    for seat in Side::BOTH {
        let enemy = seat.other();
        let plain = messages(scenario("sejny-day.toml"), seat, 60, &orders);
        let mut hidden = scenario("sejny-day.toml");
        let calls = rename(&mut hidden, enemy);
        let disguised = messages(hidden, seat, 60, &renamed(&orders, &calls));
        assert_same(seat, &plain, &disguised);

        // The seat got none of the enemy's names, nor the seed.
        let all = disguised.join("\n");
        for word in canaries(&calls) {
            assert!(!all.contains(&word), "{seat}'s seat got \"{word}\"");
        }
        // It did get its own units, the public result and reports of
        // the enemy, by the side's own labels.
        assert!(all.contains("\"label\":\"enemy 1\""), "{seat} saw no enemy");
        assert!(all.contains("Result: "), "{seat} got no result");
        let own = if seat == Side::Nato {
            "\"id\":\"N1\""
        } else {
            "\"id\":\"R1\""
        };
        assert!(all.contains(own), "{seat} got no {own}");
    }
}

#[test]
fn orders_the_enemy_gives_unseen_change_nothing_a_seat_gets() {
    // A Russian reserve platoon stands in woods in the south-east corner,
    // more than 6 km from any NATO unit. One run gives it nothing to do;
    // the other has it observe, reorganize and hold. The orders come at
    // moments the script has orders anyway, since the engine looks
    // around at every moment something happens: a report at an odd
    // second could hint at an order given then. That is the one hint the
    // engine still gives (crates/README.md, "What a side may know").
    let base = || {
        let mut s = scenario("sejny-contact.toml");
        let mut reserve = s.units.iter().find(|u| u.id == "R2").cloned().expect("R2");
        reserve.id = "R9".into();
        reserve.name = "reserve platoon".into();
        reserve.at = s
            .terrain
            .frame()
            .point_of("34U FE 5780 9330")
            .expect("on the map");
        s.units.push(reserve);
        s
    };
    let quiet: Vec<Given> = Vec::new();
    let busy = vec![
        given("D1 08:05", Side::Russia, "R9", ActionKind::Observe),
        given("D1 08:30", Side::Russia, "R9", ActionKind::Reorganize),
        given("D1 09:15", Side::Russia, "R9", ActionKind::Hold),
        given("D1 09:15", Side::Russia, "R9", ActionKind::Observe),
    ];
    let a = messages(base(), Side::Nato, 30, &quiet);
    let b = messages(base(), Side::Nato, 30, &busy);
    assert_same(Side::Nato, &a, &b);

    // The premise: NATO never saw the reserve, and it was in no contact.
    let mut world = World::from_scenario(base());
    for g in &busy {
        world.advance_to(g.at);
        world.give(g.side, g.order.clone()).expect("taken");
    }
    world.run();
    for e in world.events() {
        match &e.event {
            Event::Seen { target, .. } => assert_ne!(target, "R9", "{}", e.text),
            Event::ContactOpened { units, .. } | Event::ContactJoined { units, .. } => {
                assert!(!units.iter().any(|u| u == "R9"), "{}", e.text)
            }
            _ => {}
        }
    }
    let orders = world
        .events()
        .iter()
        .filter(|e| e.text.contains("R9"))
        .count();
    assert!(orders >= 4, "Russia's log has the reserve's orders");
}

#[test]
fn a_seat_gets_its_own_log_numbered_in_order() {
    let all = messages(scenario("sejny-contact.toml"), Side::Nato, 60, &[]);
    let mut next = 1;
    for m in &all {
        let message: ToClient = serde_json::from_str(m).expect("a message reads");
        let log = match message {
            ToClient::Snapshot(s) => s.log,
            ToClient::Update(u) => u.log,
            other => panic!("{other:?}"),
        };
        for e in log {
            assert_eq!(e.seq, next, "{}", e.text);
            assert!(matches!(e.to.as_str(), "public" | "nato"), "{}", e.text);
            next += 1;
        }
    }
    // Every public entry and every one for NATO, and nothing else.
    let mut world = World::from_scenario(scenario("sejny-contact.toml"));
    world.run();
    assert_eq!(next - 1, world.view(Some(Side::Nato)).len() as u64);
}

#[test]
fn a_fresh_snapshot_agrees_with_the_updates_before_it() {
    // A seat that stayed and one that joins late see the same world.
    let mut world = World::from_scenario(scenario("sejny-contact.toml"));
    let mut feed = Feed::new(Side::Russia);
    let first = feed.snapshot(&world, 1, 0);
    let mut view: View = first.view.clone();
    let mut log = first.log.clone();
    let mut t = world.start();
    let mut updates: Vec<Update> = Vec::new();
    for minutes in [10, 25, 47, 60, 75, 90, 120, 150] {
        let next = world.start().plus_minutes(minutes);
        while t < next {
            t = t.plus_seconds(10);
            world.advance_to(t);
            if let Some(u) = feed.update(&world) {
                updates.push(u);
            }
        }
        // A quiet seat's clock comes with the server's heartbeat.
        updates.push(feed.heartbeat(&world));
        for u in updates.drain(..) {
            view.apply(&u);
            log.extend(u.log);
        }
        let late = Feed::new(Side::Russia).snapshot(&world, 1, 0);
        assert_eq!(view, late.view, "at {}", clock::format(t));
        assert_eq!(log, late.log, "at {}", clock::format(t));
        // One that has the first entries gets the rest.
        let rest = Feed::new(Side::Russia).snapshot(&world, 1, 5);
        assert_eq!(rest.log[..], late.log[5..]);
    }
    assert!(world.has_ended() && view.clock.ended);
    // Units moved and fought on the way: the updates had things to say.
    assert!(view.enemies.len() >= 2, "{:?}", view.enemies);
    assert!(view.units.iter().all(|u| u.status == Status::OnMap));
}
