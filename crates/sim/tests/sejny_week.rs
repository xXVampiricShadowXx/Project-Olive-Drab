// SPDX-License-Identifier: AGPL-3.0-or-later
//! Runs the Sejny week, a scripted world of seven days and nights on the
//! committed Sejny map, and checks milestone 1's gate: a seven-day world
//! runs unattended, resumes from a save unchanged, and never gets stuck.
//!
//! The week runs as a live world runs: a check on its history goes into
//! its journal every ten minutes of world time, and a few orders come on
//! the way, as players would type them. Nothing in it may be stuck at any
//! of those moments. Then the journal is played again into a new world,
//! whole, or cut off half way and caught up to the end in one go, as when
//! the program stops and starts again days later; the world must come out
//! the same.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::OnceLock;

use olive_drab_sim::clock::{self, Time};
use olive_drab_sim::field::journal::{self, Line};
use olive_drab_sim::field::plain;
use olive_drab_sim::field::scenario::{ActionKind, OnContactText, OrderText};
use olive_drab_sim::field::world::Event;
use olive_drab_sim::field::{Scenario, World};
use olive_drab_sim::orders::Response;
use olive_drab_sim::units::Side;

/// World seconds between checks on the history, as a live world writes
/// them.
const CHECK_EVERY_S: u32 = 600;
const DAY_S: u32 = 86_400;

fn load() -> World {
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data/scenarios/sejny-week.toml");
    World::from_scenario(Scenario::load(&path).expect("the Sejny week loads"))
}

fn at(time: &str) -> Time {
    clock::parse(time).expect("a time")
}

/// The orders players give while the week runs, each with its moment and
/// side, between whole seconds of the script.
fn orders() -> Vec<(Time, Side, OrderText)> {
    let mut hold = OrderText::new("N2", ActionKind::Hold);
    hold.on_contact = Some(OnContactText {
        response: Response::Withdraw,
        withdraw_at: None,
        withdraw_to: None,
    });
    let mut trucks = OrderText::new("R10", ActionKind::Move);
    trucks.to = Some("FE 5592 9582".into());
    let mut out = OrderText::new("N13", ActionKind::Leave);
    out.by = Some("road 653 west, toward Suwałki".into());
    vec![
        (
            at("D2 12:34:56"),
            Side::Nato,
            OrderText::new("N8", ActionKind::Observe),
        ),
        (
            at("D4 09:15:30"),
            Side::Russia,
            OrderText::new("R3", ActionKind::Reorganize),
        ),
        (at("D5 10:20:07"), Side::Nato, hold),
        (at("D6 15:45:07"), Side::Russia, trucks),
        (at("D7 10:00:01"), Side::Nato, out),
    ]
}

/// The week run to its end as a live world, and the journal it wrote:
/// each order as it was given, and a check every ten minutes. Shared by
/// the tests: it takes some seconds.
fn run() -> &'static (World, Vec<Line>) {
    static RUN: OnceLock<(World, Vec<Line>)> = OnceLock::new();
    RUN.get_or_init(|| {
        let mut world = load();
        let mut journal = Vec::new();
        let mut orders = orders().into_iter().peekable();
        loop {
            let next =
                Time::from_seconds((world.now().seconds() / CHECK_EVERY_S + 1) * CHECK_EVERY_S);
            while let Some((t, side, order)) = orders.next_if(|(t, ..)| *t < next) {
                world.advance_to(t);
                assert_eq!(world.stuck(), Vec::<String>::new(), "at {t}");
                world
                    .give(side, order.clone())
                    .unwrap_or_else(|e| panic!("at {t}, {side} gives {order:?}: {e}"));
                journal.push(Line::Order { at: t, side, order });
            }
            world.advance_to(next);
            assert_eq!(world.stuck(), Vec::<String>::new(), "at {next}");
            journal.push(Line::Check {
                at: world.now(),
                check: world.check(),
            });
            if world.has_ended() {
                break;
            }
        }
        assert!(orders.next().is_none(), "every order was given");
        (world, journal)
    })
}

/// The days, from 1, on which `wanted` entries are in the log.
fn days(world: &World, wanted: impl Fn(&Event) -> bool) -> BTreeSet<u32> {
    world
        .events()
        .iter()
        .filter(|e| wanted(&e.event))
        .map(|e| e.at.seconds() / DAY_S + 1)
        .collect()
}

#[test]
fn the_week_runs_unattended_to_its_end_and_never_gets_stuck() {
    let (world, journal) = run();
    assert!(world.has_ended());
    assert_eq!(world.now(), at("D8 06:00"));
    let result = world.control().result.as_ref().expect("a result");
    assert_eq!(result.unable, None, "the week ended early");
    let checks = journal
        .iter()
        .filter(|l| matches!(l, Line::Check { .. }))
        .count();
    assert_eq!(checks, 7 * 24 * 6, "a check every ten minutes");

    // No call is left for a person: standing instructions answer every
    // contact report, and no unit waits out a deadline for the default
    // response (J5).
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

    // Night falls every day: first light, sunrise, sunset and full dark
    // on each of the seven.
    for day in 1..=7 {
        let changes = world
            .events()
            .iter()
            .filter(|e| {
                matches!(e.event, Event::LightChanged { .. }) && e.at.seconds() / DAY_S + 1 == day
            })
            .count();
        assert_eq!(changes, 4, "day {day}");
    }

    // Help comes on five of the days, and units fight on most of them.
    let arrivals = days(world, |e| matches!(e, Event::EnteredMap { .. }));
    assert_eq!(arrivals, BTreeSet::from([1, 2, 3, 4, 5]));
    let fights = days(world, |e| matches!(e, Event::ExchangeRolled { .. }));
    assert!(fights.len() >= 4, "units fight only on days {fights:?}");

    // Every contact ends, none lasting more than a few hours: none goes
    // on for ever.
    let mut contacts = 0;
    for c in world.contacts() {
        contacts += 1;
        let ended = c
            .ended_at
            .unwrap_or_else(|| panic!("contact {} never ended", c.id));
        let lasted = ended.seconds_since(c.opened_at);
        assert!(
            lasted <= 6 * 3600,
            "contact {} lasted from {} to {}",
            c.id,
            c.opened_at,
            ended
        );
    }
    assert!(contacts >= 15, "only {contacts} contacts");

    // Out of contact, units get their readiness back on most days, and
    // their strength back by reorganizing, which some finish.
    let recovered = days(world, |e| matches!(e, Event::ReadinessRecovered { .. }));
    assert!(
        recovered.len() >= 5,
        "readiness back only on days {recovered:?}"
    );
    let stronger = days(world, |e| matches!(e, Event::StrengthRecovered { .. }));
    assert!(
        stronger.len() >= 3,
        "strength back only on days {stronger:?}"
    );
    let finished = days(world, |e| matches!(e, Event::ReorganizeFinished { .. }));
    assert!(!finished.is_empty(), "no unit finished reorganizing");
}

#[test]
fn the_weeks_summary_and_plain_words_name_the_days() {
    let (world, _) = run();
    let day = world.summary(Side::Russia).expect("the week is over");
    let changed = day.result.expect("a result").changed;
    assert!(!changed.is_empty());
    for c in &changed {
        // Each time says its day, in a world of several.
        let times = c.how.matches(" at ").count();
        assert_eq!(c.how.matches(" on day ").count(), times, "{}", c.how);
    }
    // The log says the day of a time only when it isn't the entry's own.
    let log = world.events();
    let said = |i: usize| plain::words(log, i, Side::Nato);
    let dusk = (0..log.len())
        .filter(|&i| log[i].text.starts_with("Night falls"))
        .find_map(said)
        .expect("night fell");
    assert!(
        dusk.starts_with("Night falls: dark until first light at ") && dusk.ends_with(" on day 2."),
        "{dusk}"
    );
    let dawn = (0..log.len())
        .filter(|&i| log[i].text.starts_with("The sun rises"))
        .find_map(said)
        .expect("the sun rose");
    assert!(!dawn.contains("day 1"), "{dawn}");
}

#[test]
fn the_week_resumes_from_its_save_unchanged() {
    let (world, journal) = run();
    let mut again = load();
    let replayed = journal::replay(&mut again, journal, false).expect("the journal plays again");
    assert_eq!(replayed.orders, orders().len());
    assert_eq!(replayed.checks, 7 * 24 * 6);
    assert!(again.has_ended());
    assert_eq!(again.check(), world.check());
}

#[test]
fn a_week_stopped_half_way_catches_up_to_the_end_unchanged() {
    // The program stops at noon on Day 4, with the journal written up to
    // then, and starts again once the week is over: the world plays its
    // journal again, then catches up the rest of the week in one go.
    // The orders after noon on Day 4 are given as they were.
    let (world, journal) = run();
    let stop = at("D4 12:00");
    let saved: Vec<Line> = journal.iter().filter(|l| l.at() <= stop).cloned().collect();
    let mut again = load();
    journal::replay(&mut again, &saved, false).expect("the journal plays again");
    assert_eq!(again.now(), stop);
    for (t, side, order) in orders().into_iter().filter(|(t, ..)| *t > stop) {
        again.advance_to(t);
        again.give(side, order).expect("the order is taken again");
    }
    again.run();
    assert!(again.has_ended());
    assert_eq!(again.check(), world.check());
    assert_eq!(again.events().len(), world.events().len());
}
