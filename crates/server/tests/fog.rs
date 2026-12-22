// SPDX-License-Identifier: AGPL-3.0-or-later
//! Leak tests: a seat gets what its side may know, and nothing else.
//!
//! The strongest check plays the same world twice, the second time with
//! everything about the enemy that a side cannot know changed: the
//! enemy's unit names and callsigns, its orders' names and purposes, its
//! ways and its side's name, and orders the enemy gives where nobody sees.
//! A seat's messages must come out the same, byte for byte, and so must
//! the previews it asks for. Anything that let the hidden part through
//! would change them.

mod common;

use std::collections::{BTreeMap, BTreeSet};

use common::{SEED, rename, scenario};
use olive_drab_server::protocol::{Preview, Status, ToClient, Update, View};
use olive_drab_server::view::{Feed, Pace};
use olive_drab_sim::clock::{self, Time};
use olive_drab_sim::field::scenario::{ActionKind, AfterContact, OnContactText, OrderText};
use olive_drab_sim::field::world::Event;
use olive_drab_sim::field::{Scenario, World};
use olive_drab_sim::orders::Response;
use olive_drab_sim::units::Side;
use olive_drab_terrain::DM_PER_M;

/// What renamed the enemy, in all its new names.
const TAG: &str = "Kestrel";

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

/// How often a seat asks for previews: every four hours of world time.
const ASKS_EVERY: u32 = 4 * 3600;

/// What a seat hears when it asks what each of its units would do with two
/// orders: to move 700 m towards the middle of the map, and to hold.
fn previews(world: &World, side: Side) -> Vec<ToClient> {
    let (width, height) = world.scenario().terrain.frame().size_dm();
    let mut out = Vec::new();
    for unit in View::of(world, side).units {
        let nearer = |at: f64, size: i32| {
            let at = (at * f64::from(DM_PER_M)).round() as i32;
            at + (size / 2 - at).signum() * 500 * DM_PER_M
        };
        let mut move_in = OrderText::new(&unit.id, ActionKind::Move);
        let to = [nearer(unit.at.x, width), nearer(unit.at.y, height)];
        move_in.to = Some(world.grid(to));
        let hold = OrderText::new(&unit.id, ActionKind::Hold);
        for order in [move_in, hold] {
            let reference = out.len() as u64;
            out.push(match world.draft(side, order) {
                Ok(draft) => ToClient::Preview {
                    reference,
                    preview: Box::new(Preview::of(&draft)),
                },
                Err(e) => ToClient::PreviewRefused {
                    reference,
                    reason: e.to_string(),
                },
            });
        }
    }
    out
}

/// Plays a world to its end, as a server would for a seat of `side`,
/// and returns every message the seat gets, as JSON: a snapshot at the
/// start, then an update each `every` seconds of world time and after
/// each order given, whenever anything changed, and the previews it asks
/// for now and then.
fn messages(scenario: Scenario, side: Side, every: u32, orders: &[Given]) -> Vec<String> {
    let mut world = World::from_scenario(scenario);
    let mut feed = Feed::new(side);
    let json = |m: ToClient| serde_json::to_string(&m).expect("a message writes");
    let mut out = vec![json(ToClient::Snapshot(Box::new(feed.snapshot(
        &world,
        Pace::begun(1),
        0,
    ))))];
    let mut orders = orders.iter().peekable();
    let mut t = world.start();
    while !world.has_ended() {
        t = t.plus_seconds(every);
        while let Some(g) = orders.next_if(|g| g.at < t) {
            world.advance_to(g.at);
            world
                .give(g.side, g.order.clone())
                .unwrap_or_else(|e| panic!("{} {}: {e}", g.side, g.order.unit));
            if let Some(u) = feed.update(&world, Pace::begun(1)) {
                out.push(json(ToClient::Update(Box::new(u))));
            }
        }
        world.advance_to(t);
        if let Some(u) = feed.update(&world, Pace::begun(1)) {
            out.push(json(ToClient::Update(Box::new(u))));
        }
        if t.seconds_since(world.start()).is_multiple_of(ASKS_EVERY) {
            out.extend(previews(&world, side).into_iter().map(json));
        }
    }
    out
}

/// The words a seat of the other side must never get, once its enemy was
/// renamed: the tag in all its new names, and the seed.
fn canaries() -> Vec<String> {
    vec![TAG.to_string(), SEED.to_string()]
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
/// script: instructions for contact and for after it, moves, observing
/// and reorganizing, from both sides.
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
    moving.order.after_contact = Some(AfterContact::Wait);
    orders.push(moving);
    // This one meets the enemy on its way.
    let mut meeting = given("D1 11:30", Side::Nato, "N7", ActionKind::Move);
    meeting.order.to = Some("FE 5742 9788".into());
    orders.push(meeting);
    let mut going_on = given("D1 09:15", Side::Russia, "R1", ActionKind::Instruct);
    going_on.order.after_contact = Some(AfterContact::GoOn);
    orders.push(going_on);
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
        let calls = rename(&mut hidden, enemy, TAG);
        let disguised = messages(hidden, seat, 60, &renamed(&orders, &calls));
        assert_same(seat, &plain, &disguised);

        // The seat got none of the enemy's names, nor the seed.
        let all = disguised.join("\n");
        for word in canaries() {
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
        // The day had a side's contacts in it, with an exchange fought
        // and a unit near one, orders that waited, with what would become
        // of them, moves that a contact held up, units that recovered,
        // that stood on objectives or that found no way out, previews of
        // moves past reported enemies and of where a unit would fall back
        // to, reports in plain words, and a summary at the end: none of it
        // told the seat a name.
        for part in [
            "\"contacts\":[{",
            "\"next_exchange\":",
            "\"last\":{",
            "\"near\":[{",
            "\"waiting\":{",
            "\"outlook\":{",
            "\"interrupted\":{",
            "\"passes\":[{",
            "\"fall_back\":{",
            "\"no_way_out\":",
            "\"recovery\":{\"steps\":[{",
            "\"units\":[{\"unit\":",
            "\"source\":\"contact ",
            "\"plain\":\"Contact ",
            "\"summary\":{\"result\":{",
            "\"changed\":[{",
        ] {
            assert!(all.contains(part), "{seat}'s day had no {part}");
        }
        // A preview may say what the unit would recover, too.
        assert!(
            disguised.iter().any(|m| {
                m.starts_with("{\"type\":\"preview\"") && m.contains("\"recovery\":{\"steps\":[{")
            }),
            "{seat} asked for no order that brings something back"
        );
    }
}

#[test]
fn a_seat_gets_the_types_of_its_own_units_alone() {
    let world = World::from_scenario(scenario("sejny-day.toml"));
    for side in Side::BOTH {
        let snapshot = Feed::new(side).snapshot(&world, Pace::begun(1), 0);
        let own: BTreeSet<&str> = world
            .units()
            .filter(|u| u.side == side)
            .map(|u| u.kind.as_str())
            .collect();
        let told: Vec<&str> = snapshot.kinds.iter().map(|k| k.id.as_str()).collect();
        assert_eq!(told, own.into_iter().collect::<Vec<_>>());
        // Each unit's type is among them, with the numbers of the rules.
        for unit in &snapshot.view.units {
            let kind = snapshot.kinds.iter().find(|k| k.id == unit.kind);
            let kind = kind.unwrap_or_else(|| panic!("{} has no type", unit.id));
            let stats = &world.scenario().stats.types[&unit.kind];
            assert_eq!(
                (kind.weapon_m, kind.sight_m, kind.holds_ground),
                (stats.weapon_m, stats.sight_m, stats.holds_ground)
            );
        }
        assert_eq!(snapshot.rules.hold_m, world.scenario().stats.control.hold_m);
        assert!(snapshot.rules.exchange_minutes > snapshot.rules.close_exchange_minutes);
    }
}

#[test]
fn orders_the_enemy_gives_unseen_change_nothing_a_seat_gets() {
    // A Russian reserve platoon stands in woods in the south-east corner,
    // more than 6 km from any NATO unit. One run gives it nothing to do;
    // the other has it observe, reorganize and hold, at odd seconds, when
    // nothing else happens. Units look only on the beat, so no report
    // NATO gets may come at an order's second, nor any sooner or later
    // for it.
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
        given("D1 08:05:07", Side::Russia, "R9", ActionKind::Observe),
        given("D1 08:12:33", Side::Russia, "R9", ActionKind::Reorganize),
        given("D1 08:30:41", Side::Russia, "R9", ActionKind::Hold),
        given("D1 08:30:41", Side::Russia, "R9", ActionKind::Observe),
        given("D1 09:15:19", Side::Russia, "R9", ActionKind::Reorganize),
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
    assert!(orders >= 5, "Russia's log has the reserve's orders");
}

#[test]
fn when_an_enemy_order_comes_unseen_changes_nothing_a_seat_gets() {
    // The world is quiet until 08:20: nothing moves and nobody sees
    // anyone. Then Russia's tanks drive into town, where NATO sees them.
    // In one run, Russia's reserve also sets off at 08:12:07, an odd
    // second, on a move NATO never sees. Were units to look at the
    // second of every order, the reserve's order would set the seconds
    // at which they looked from then on, and NATO's reports of the tanks
    // would come at seconds that tell when it was given.
    let base = || {
        let mut s = scenario("sejny-contact.toml");
        let start = s.start;
        s.orders
            .retain(|o| o.at == start && ["N1", "N2", "N3", "R1"].contains(&o.order.unit.as_str()));
        for o in &mut s.orders {
            if o.order.unit == "R1" {
                o.at = at("D1 08:20");
            }
        }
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
    let mut setting_off = given("D1 08:12:07", Side::Russia, "R9", ActionKind::Move);
    setting_off.order.to = Some("FE 5680 9380".into());
    let a = messages(base(), Side::Nato, 30, &[]);
    let b = messages(base(), Side::Nato, 30, std::slice::from_ref(&setting_off));
    assert_same(Side::Nato, &a, &b);

    // The premise: NATO saw the tanks, but never the reserve, which did
    // move, and was in no contact.
    assert!(a.join("\n").contains("Report: enemy 1"), "NATO saw nothing");
    let mut world = World::from_scenario(base());
    world.advance_to(setting_off.at);
    world
        .give(Side::Russia, setting_off.order.clone())
        .expect("taken");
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
    let reserve = world.unit("R9").expect("R9");
    assert!(!reserve.legs.is_empty() && !reserve.is_moving(), "R9 moved");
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
            ToClient::Preview { .. } | ToClient::PreviewRefused { .. } => continue,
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
    let first = feed.snapshot(&world, Pace::begun(1), 0);
    let mut view: View = first.view.clone();
    let mut log = first.log.clone();
    let mut t = world.start();
    let mut updates: Vec<Update> = Vec::new();
    let (mut opened, mut ended) = (false, false);
    for minutes in [10, 25, 47, 60, 75, 90, 120, 150] {
        let next = world.start().plus_minutes(minutes);
        while t < next {
            t = t.plus_seconds(10);
            world.advance_to(t);
            if let Some(u) = feed.update(&world, Pace::begun(1)) {
                updates.push(u);
            }
        }
        // A quiet seat's clock comes with the server's heartbeat.
        updates.push(feed.heartbeat(&world, Pace::begun(1)));
        for u in updates.drain(..) {
            view.apply(&u);
            log.extend(u.log);
            opened |= !view.contacts.is_empty();
            ended |= opened && view.contacts.is_empty();
        }
        let late = Feed::new(Side::Russia).snapshot(&world, Pace::begun(1), 0);
        assert_eq!(view, late.view, "at {}", clock::format(t));
        assert_eq!(log, late.log, "at {}", clock::format(t));
        // One that has the first entries gets the rest.
        let rest = Feed::new(Side::Russia).snapshot(&world, Pace::begun(1), 5);
        assert_eq!(rest.log[..], late.log[5..]);
    }
    assert!(world.has_ended() && view.clock.ended);
    assert!(view.summary.is_some(), "the end came with a summary");
    // Units moved and fought on the way: the updates had things to say.
    assert!(view.enemies.len() >= 2, "{:?}", view.enemies);
    assert!(view.units.iter().all(|u| u.status == Status::OnMap));
    assert!(opened && ended, "contacts came and went");
}
