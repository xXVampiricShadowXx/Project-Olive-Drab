// SPDX-License-Identifier: AGPL-3.0-or-later
//! A world's journal: every order given while it ran, each with the
//! moment it was given, and checks on its history.
//!
//! The journal and the scenario are the whole save. The engine is
//! deterministic: given the same orders at the same moments, a scenario
//! always plays out the same, entry for entry, however often the world is
//! looked at in between (see [`World::give`]). So a world is saved by
//! writing down each order as it is given, and resumed by playing the
//! scenario again with those orders, which takes seconds for a day.
//!
//! The journal is JSON Lines, one entry a line, in the order they
//! happened:
//!
//! ```text
//! {"at":"D1 08:05:17","side":"nato","order":{"unit":"N1","action":"move","to":"FE 5371 9758"}}
//! {"at":"D1 08:15","check":{"entries":42,"digest":"5f0e2a9c1b3d4e6f"}}
//! ```
//!
//! A **check** writes down how many entries the log had at a moment, and
//! a digest of them. Playing the journal again compares each one. If the
//! engine, the map or the rules changed since, in a way that changes what
//! happened, the replay stops at the first check that differs and says
//! so, instead of carrying on with a different past.

use serde::{Deserialize, Serialize};

use super::scenario::OrderText;
use super::world::World;
use crate::clock::{self, Time};
use crate::units::Side;
use crate::{Error, Result};

/// One entry in a journal.
#[derive(Clone, Debug, PartialEq)]
pub enum Line {
    /// An order one side's commander gave at `at`.
    Order {
        at: Time,
        side: Side,
        order: OrderText,
    },
    /// The log as it stood at `at`.
    Check { at: Time, check: Check },
}

/// How many entries the log had at a moment, and a digest of them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Check {
    pub entries: u64,
    /// The log's digest, as 16 hexadecimal digits: see [`World::check`].
    pub digest: String,
}

/// A journal line as it is written.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct LineJson {
    at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    side: Option<Side>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    order: Option<OrderText>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    check: Option<Check>,
}

impl Line {
    /// The moment it was written down.
    pub fn at(&self) -> Time {
        match self {
            Line::Order { at, .. } | Line::Check { at, .. } => *at,
        }
    }

    /// The line as one line of JSON, with no line break.
    pub fn to_json(&self) -> String {
        let line = match self {
            Line::Order { at, side, order } => LineJson {
                at: clock::format(*at),
                side: Some(*side),
                order: Some(order.clone()),
                check: None,
            },
            Line::Check { at, check } => LineJson {
                at: clock::format(*at),
                side: None,
                order: None,
                check: Some(check.clone()),
            },
        };
        serde_json::to_string(&line).expect("a journal line always writes")
    }

    /// Reads one line of JSON.
    pub fn from_json(text: &str) -> Result<Line> {
        let line: LineJson = serde_json::from_str(text).map_err(|e| Error::new(e.to_string()))?;
        let at = clock::parse(&line.at)?;
        match (line.side, line.order, line.check) {
            (Some(side), Some(order), None) => Ok(Line::Order { at, side, order }),
            (None, None, Some(check)) => Ok(Line::Check { at, check }),
            _ => Err(Error::new(
                "a journal line is either an order, with `side` and `order`, or a `check`",
            )),
        }
    }
}

/// Reads a whole journal: one JSON line each, blank lines skipped, in
/// the order they happened.
pub fn read(text: &str) -> Result<Vec<Line>> {
    let mut lines: Vec<Line> = Vec::new();
    for (n, text) in text.lines().enumerate() {
        if text.trim().is_empty() {
            continue;
        }
        let line = Line::from_json(text)
            .map_err(|e| Error::new(format!("journal line {}: {e}", n + 1)))?;
        if let Some(last) = lines.last()
            && line.at() < last.at()
        {
            return Err(Error::new(format!(
                "journal line {}: {} comes before the line above it, at {}",
                n + 1,
                clock::format(line.at()),
                clock::format(last.at())
            )));
        }
        lines.push(line);
    }
    Ok(lines)
}

/// What playing a journal again did.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Replayed {
    /// Orders given again.
    pub orders: usize,
    /// Checks that matched.
    pub checks: usize,
    /// Checks that differed, when told to accept a changed history.
    pub differed: usize,
    /// Orders the world refused this time, when told to accept a changed
    /// history: each with its line number and the reason.
    pub refused: Vec<(usize, String)>,
}

/// Plays a journal into a world from its start: each order at its moment,
/// comparing the log at each check.
///
/// The first check that differs, or an order the world now refuses,
/// stops the replay with an error that says where, since the world's
/// history changed: the engine, the map or the rules are not the ones it
/// ran with. With `accept_changes`, the replay carries on regardless: it
/// counts the checks that differ, passes over any order refused, and
/// reports both.
pub fn replay(world: &mut World, lines: &[Line], accept_changes: bool) -> Result<Replayed> {
    let mut done = Replayed::default();
    for (i, line) in lines.iter().enumerate() {
        let n = i + 1;
        if line.at() < world.now() {
            return Err(Error::new(format!(
                "journal line {n}: {} is earlier than the world's clock, {}",
                clock::format(line.at()),
                clock::format(world.now())
            )));
        }
        world.advance_to(line.at());
        match line {
            Line::Order { side, order, .. } => match world.give(*side, order.clone()) {
                Ok(_) => done.orders += 1,
                Err(e) if accept_changes => done.refused.push((n, e.to_string())),
                Err(e) => {
                    return Err(Error::changed_history(format!(
                        "journal line {n}: the world now refuses the order {side} gave at {}: {e}. {CHANGED}",
                        clock::format(line.at())
                    )));
                }
            },
            Line::Check { at, check } => {
                let now = world.check();
                if now != *check && accept_changes {
                    done.differed += 1;
                } else if now != *check {
                    return Err(Error::changed_history(format!(
                        "journal line {n}: at {} the log has {} entries with digest {}, where the journal says {} with digest {}. {CHANGED}",
                        clock::format(*at),
                        now.entries,
                        now.digest,
                        check.entries,
                        check.digest
                    )));
                } else {
                    done.checks += 1;
                }
            }
        }
    }
    Ok(done)
}

/// Why a replay stops at a difference.
const CHANGED: &str = "The world's history has changed since it ran: the engine, the map or the rules are not the ones it ran with";

impl World {
    /// How many entries the log has now, and a digest of all of them:
    /// each entry's moment, who may see it and its words, by 64-bit
    /// FNV-1a. Two runs whose logs match have the same digest.
    pub fn check(&self) -> Check {
        const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
        const PRIME: u64 = 0x0000_0100_0000_01b3;
        let mut hash = OFFSET;
        let mut eat = |bytes: &[u8]| {
            for b in bytes {
                hash ^= u64::from(*b);
                hash = hash.wrapping_mul(PRIME);
            }
        };
        for entry in self.events() {
            eat(&entry.at.seconds().to_le_bytes());
            eat(entry.to.label().as_bytes());
            eat(&[0]);
            eat(entry.text.as_bytes());
            eat(&[0xff]);
        }
        Check {
            entries: self.events().len() as u64,
            digest: format!("{hash:016x}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::field::scenario::ActionKind;
    use crate::field::stats::Stats;
    use crate::field::testmap::{grid, m, stats, unit, valley_scenario};

    fn at(time: &str) -> Time {
        clock::parse(time).expect("a time")
    }

    fn move_to(unit: &str, x: f64, y: f64) -> OrderText {
        let mut text = OrderText::new(unit, ActionKind::Move);
        text.to = Some(grid(m(x, y)));
        text
    }

    /// Two infantry platoons that meet on the valley, with no orders yet.
    fn meeting() -> World {
        meeting_with(stats())
    }

    /// The same, with other stats.
    fn meeting_with(stats: Stats) -> World {
        let rest = format!(
            "{}{}",
            unit("N1", "nato", "infantry", m(100.0, 100.0)),
            unit("R1", "russia", "infantry", m(330.0, 100.0)),
        );
        World::from_scenario(valley_scenario(&rest, true, stats).expect("the scenario loads"))
    }

    /// Runs `world` live, a second at a time, giving each order at its
    /// moment and checking the log every five minutes; returns the
    /// journal it writes.
    fn run_live(world: &mut World, orders: &[(&str, Side, OrderText)]) -> Vec<Line> {
        let mut journal = Vec::new();
        let mut t = world.now();
        while !world.has_ended() {
            for (time, side, order) in orders {
                if at(time) == t {
                    world.give(*side, order.clone()).expect("taken");
                    journal.push(Line::Order {
                        at: t,
                        side: *side,
                        order: order.clone(),
                    });
                }
            }
            if t.seconds().is_multiple_of(300) {
                journal.push(Line::Check {
                    at: t,
                    check: world.check(),
                });
            }
            t = t.plus_seconds(1);
            world.advance_to(t);
        }
        journal
    }

    fn orders() -> Vec<(&'static str, Side, OrderText)> {
        vec![
            ("08:01:17", Side::Nato, move_to("N1", 300.0, 100.0)),
            ("08:01:17", Side::Russia, move_to("R1", 120.0, 100.0)),
            ("08:20:05", Side::Nato, move_to("N1", 100.0, 100.0)),
        ]
    }

    #[test]
    fn a_journal_line_reads_back_from_its_json() {
        let order = Line::Order {
            at: at("08:05:17"),
            side: Side::Nato,
            order: move_to("N1", 300.0, 100.0),
        };
        let json = order.to_json();
        assert_eq!(
            json,
            format!(
                r#"{{"at":"D1 08:05:17","side":"nato","order":{{"unit":"N1","action":"move","to":"{}"}}}}"#,
                grid(m(300.0, 100.0))
            )
        );
        assert_eq!(Line::from_json(&json).ok(), Some(order));
        let check = Line::Check {
            at: at("D2 08:15"),
            check: Check {
                entries: 42,
                digest: "5f0e2a9c1b3d4e6f".into(),
            },
        };
        let json = check.to_json();
        assert_eq!(
            json,
            r#"{"at":"D2 08:15","check":{"entries":42,"digest":"5f0e2a9c1b3d4e6f"}}"#
        );
        assert_eq!(Line::from_json(&json).ok(), Some(check));

        // Each line is an order or a check, never both or neither.
        for bad in [
            r#"{"at":"08:15"}"#,
            r#"{"at":"08:15","side":"nato"}"#,
            r#"{"at":"08:15","check":{"entries":1,"digest":"0"},"side":"nato","order":{"unit":"N1","action":"hold"}}"#,
        ] {
            assert!(Line::from_json(bad).is_err(), "{bad}");
        }
        assert!(Line::from_json(r#"{"at":"08:15","note":"x"}"#).is_err());
    }

    #[test]
    fn a_journal_reads_in_order_and_says_where_it_is_wrong() {
        let text = format!(
            "{}\n\n{}\n",
            r#"{"at":"08:15","check":{"entries":1,"digest":"0"}}"#,
            r#"{"at":"08:20","side":"russia","order":{"unit":"R1","action":"hold"}}"#
        );
        let lines = read(&text).expect("it reads");
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[1].at(), at("08:20"));

        let backwards = format!(
            "{}\n{}\n",
            r#"{"at":"08:20","side":"russia","order":{"unit":"R1","action":"hold"}}"#,
            r#"{"at":"08:15","check":{"entries":1,"digest":"0"}}"#
        );
        assert_eq!(
            read(&backwards).expect_err("out of order").to_string(),
            "journal line 2: D1 08:15 comes before the line above it, at D1 08:20"
        );
        let e = read("{\"at\":\"08:15\"}\nnot json\n").expect_err("bad");
        assert!(e.to_string().starts_with("journal line 1: "), "{e}");
    }

    #[test]
    fn a_world_played_again_from_its_journal_is_the_same_world() {
        let mut live = meeting();
        let journal = run_live(&mut live, &orders());
        assert!(live.contacts().count() > 0, "the units meet");
        assert_eq!(
            journal
                .iter()
                .filter(|l| matches!(l, Line::Check { .. }))
                .count(),
            12,
            "a check every five minutes, from 08:00 to 08:55"
        );

        // Through its JSON, as a journal file holds it.
        let text: String = journal.iter().map(|l| l.to_json() + "\n").collect();
        let lines = read(&text).expect("it reads back");
        assert_eq!(lines, journal);

        let mut again = meeting();
        let done = replay(&mut again, &lines, false).expect("the same history");
        assert_eq!(
            done,
            Replayed {
                orders: 3,
                checks: 12,
                ..Replayed::default()
            }
        );
        again.run();
        assert_eq!(again.events().len(), live.events().len());
        assert_eq!(again.check(), live.check());
        assert_eq!(again.states(), live.states());

        // Stopped part way and resumed from the journal so far, the world
        // goes on the same.
        let mut part = meeting();
        let so_far: Vec<Line> = lines
            .iter()
            .filter(|l| l.at() <= at("08:10"))
            .cloned()
            .collect();
        replay(&mut part, &so_far, false).expect("the same history");
        part.advance_to(at("08:10"));
        let rest: Vec<Line> = lines
            .iter()
            .filter(|l| l.at() > at("08:10"))
            .cloned()
            .collect();
        replay(&mut part, &rest, false).expect("the same history");
        part.run();
        assert_eq!(part.check(), live.check());
    }

    #[test]
    fn a_changed_history_stops_the_replay_unless_accepted() {
        let mut live = meeting();
        let journal = run_live(&mut live, &orders());

        // The same orders, but units see only half as far: the rules
        // changed, and with them what happened.
        let mut half_sight = stats();
        for kind in half_sight.types.values_mut() {
            kind.sight_m /= 2.0;
        }
        let mut changed = meeting_with(half_sight.clone());
        let e = replay(&mut changed, &journal, false).expect_err("a different history");
        let e = e.to_string();
        assert!(e.starts_with("journal line "), "{e}");
        assert!(e.contains("the log has "), "{e}");
        assert!(
            e.ends_with("The world's history has changed since it ran: the engine, the map or the rules are not the ones it ran with"),
            "{e}"
        );

        // Told to accept the change, it carries on with the orders.
        let mut accepted = meeting_with(half_sight);
        let done = replay(&mut accepted, &journal, true).expect("accepted");
        assert_eq!(done.orders, 3);
        // The checks before the units first see each other still match.
        assert!(done.checks > 0 && done.differed > 0, "{done:?}");
        assert_eq!(done.checks + done.differed, 12);

        // An order the world now refuses stops it too.
        let mut gone = journal.clone();
        gone.push(Line::Order {
            at: at("08:59"),
            side: Side::Nato,
            order: OrderText::new("N7", ActionKind::Hold),
        });
        let mut again = meeting();
        let e = replay(&mut again, &gone, false).expect_err("refused");
        assert!(
            e.to_string().starts_with(&format!(
                "journal line {}: the world now refuses the order NATO gave at D1 08:59: NATO has no unit called N7.",
                gone.len()
            )),
            "{e}"
        );
        let mut again = meeting();
        let done = replay(&mut again, &gone, true).expect("accepted");
        assert_eq!(
            done.refused,
            vec![(gone.len(), "NATO has no unit called N7".to_string())]
        );
    }

    #[test]
    fn the_digest_follows_every_entry() {
        let mut a = meeting();
        let mut b = meeting();
        assert_eq!(a.check(), b.check());
        a.advance_to(at("08:01"));
        a.give(Side::Nato, move_to("N1", 300.0, 100.0))
            .expect("taken");
        b.advance_to(at("08:01"));
        b.give(Side::Nato, move_to("N1", 290.0, 100.0))
            .expect("taken");
        assert_eq!(a.check().entries, b.check().entries);
        assert_ne!(a.check().digest, b.check().digest);
        assert_eq!(a.check().digest.len(), 16);
    }
}
