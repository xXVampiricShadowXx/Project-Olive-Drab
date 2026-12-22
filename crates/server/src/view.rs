// SPDX-License-Identifier: AGPL-3.0-or-later
//! What each side may know of a world, and the feed that tells a seat of
//! it as the world runs.
//!
//! The engine keeps the true state of the world, and marks each log
//! entry public, for one side, or for the master record only. A side may
//! know:
//!
//! - the world's name, its map, its clock and its start and end, and
//!   whether it has begun;
//! - the light and the weather in force, which everyone sees;
//! - its own mission, its own units, all about them, and its own ways on
//!   and off the map;
//! - its picture of the enemy: the latest report of each enemy unit it
//!   has seen, under its own label for that unit, never the unit's name,
//!   and only as precise and as fresh as the report;
//! - who holds each objective, which the rules make public, and which of
//!   its own units stand on it;
//! - the open contacts its units are in, as it was told of them
//!   ([`olive_drab_sim::field::situation`]): the enemy units in them by
//!   its own labels, when the next exchange comes, and what the last one
//!   did to its own units;
//! - the log entries for it and the public ones, numbered in its own
//!   log, so that the numbers say nothing of the entries it doesn't see;
//! - what an order to one of its units would do, worked out from the same
//!   things ([`olive_drab_sim::field::preview`]);
//! - once the world has ended, how it went for the side
//!   ([`olive_drab_sim::field::summary`]).
//!
//! Nothing else reaches a seat: not the enemy's units, names, orders or
//! ways, not who saw whom, not the dice's seed, and not the master
//! record. [`View::of`] builds what a side knows from those parts alone,
//! and a [`Feed`] sends one seat a [`Snapshot`] of it, then an
//! [`Update`] with what changed each time it is asked.
//!
//! The leak tests in `tests/fog.rs` play the same world twice with the
//! enemy's units, names and orders changed, and check that the seat
//! gets the same messages, byte for byte.

use std::collections::BTreeSet;

use olive_drab_sim::clock;
use olive_drab_sim::dice::Relationship;
use olive_drab_sim::field::World;
use olive_drab_sim::field::control::Kept as SideKept;
use olive_drab_sim::field::picture::Sighting;
use olive_drab_sim::field::plain;
use olive_drab_sim::field::preview::{Draft, Goes, Starts as DraftStarts};
use olive_drab_sim::field::recovery::Recovery as UnitRecovery;
use olive_drab_sim::field::resume::{Interrupted as UnitInterrupted, Verdict};
use olive_drab_sim::field::route::Route as WorldRoute;
use olive_drab_sim::field::scenario::short_ref;
use olive_drab_sim::field::situation::{SideContact, SideExchange, WaitingOrder};
use olive_drab_sim::field::summary::Summary as SideSummary;
use olive_drab_sim::field::world::{Entry, Stance as UnitStance, Unit as WorldUnit};
use olive_drab_sim::units::Side;
use olive_drab_terrain::{DM_PER_M, Point, Terrain, Tier};

use crate::protocol::{
    ChangedHands, Clock, Contact, DayResult, Edge, Enemy, Exchange, FallBack, Fought, Frame, Hold,
    HoldChange, Instruction, Interrupted, Kept, Kind, Left, LogEntry, Near, Outlook, Passing,
    PlannedRoute, Preview, Recovery, RecoveryStep, Route, Rules, SideInfo, Site, Snapshot, Spot,
    Square, Stance, Standing, Starts, Status, Summary, TierHeld, Unit, UnitDay, Update, View,
    Waiting, Way, WorldInfo,
};

/// Metres east and north of the map's south-west corner, to the
/// decimetre.
fn metres(p: Point) -> (f64, f64) {
    let d = f64::from(DM_PER_M);
    (f64::from(p[0]) / d, f64::from(p[1]) / d)
}

/// A number to the tenth.
fn tenths(x: f64) -> f64 {
    (x * 10.0).round() / 10.0
}

/// A place on the map, with its grid reference to 10 m.
fn spot_on(terrain: &Terrain, p: Point) -> Spot {
    let (x, y) = metres(p);
    Spot {
        x,
        y,
        grid: short_ref(terrain, p),
    }
}

/// A place on the world's map.
fn spot(world: &World, p: Point) -> Spot {
    spot_on(&world.scenario().terrain, p)
}

/// A route's points, as `[seconds, x, y]`, for a unit that sets off at
/// second `start`.
fn timed(route: &WorldRoute, start: f64) -> Vec<[f64; 3]> {
    route
        .points
        .iter()
        .zip(&route.times)
        .map(|(p, t)| {
            let (x, y) = metres(*p);
            [tenths(start + t), x, y]
        })
        .collect()
}

impl View {
    /// What `side` knows of the world now.
    pub fn of(world: &World, side: Side) -> View {
        let now = world.now();
        let scenario = world.scenario();
        let mut conditions: Vec<_> = scenario
            .conditions
            .iter()
            .filter(|c| c.active_at(now))
            .map(|c| c.kind)
            .collect();
        conditions.sort();
        conditions.dedup();
        View {
            clock: clock_of(world),
            light: world.light(),
            conditions,
            units: world
                .units()
                .filter(|u| u.side == side)
                .map(|u| unit(world, u))
                .collect(),
            enemies: world
                .picture(side)
                .sightings()
                .into_iter()
                .map(|s| enemy(world, s))
                .collect(),
            holds: world
                .control()
                .holds
                .iter()
                .enumerate()
                .map(|(i, h)| Hold {
                    holder: h.holder,
                    contested: h.contested,
                    units: world
                        .standing_on(i, side)
                        .into_iter()
                        .map(|s| Standing {
                            unit: s.unit,
                            cannot_take: s.cannot_take,
                        })
                        .collect(),
                })
                .collect(),
            contacts: world.contacts_of(side).into_iter().map(contact).collect(),
            summary: world.summary(side).map(summary),
        }
    }
}

/// The world's clock, for a world that has begun: a [`Feed`] knows better
/// from its server.
fn clock_of(world: &World) -> Clock {
    Clock {
        now: world.now().seconds(),
        time: clock::format(world.now()),
        ended: world.has_ended(),
        begun: true,
        begins_in_s: None,
    }
}

/// One of the side's own units, as its side knows it.
fn unit(world: &World, u: &WorldUnit) -> Unit {
    let status = if u.left.is_some() {
        Status::Left
    } else if u.arrives.is_some() {
        Status::Coming
    } else {
        Status::OnMap
    };
    let route = u.current().map(|leg| Route {
        order: leg.order.clone(),
        to: spot(world, leg.route.end()),
        arrives: leg.end().seconds(),
        points: timed(&leg.route, f64::from(leg.start.seconds())),
    });
    let at = match u.current() {
        Some(leg) => leg.route.start(),
        None => u.at,
    };
    Unit {
        id: u.id.clone(),
        name: u.name.clone(),
        kind: u.kind.clone(),
        status,
        at: spot(world, at),
        route,
        strength: u.strength,
        readiness: u.readiness,
        preparation: u.preparation,
        posture: u.posture,
        stance: match u.stance {
            UnitStance::Hold => Stance::Hold,
            UnitStance::Observe => Stance::Observe,
            UnitStance::Reorganize => Stance::Reorganize,
        },
        contact: u.contact,
        on_contact: u.on_contact.as_ref().map(|c| Instruction {
            response: c.response,
            withdraw_at: c.withdraw_at,
            withdraw_to: c.withdraw_to.map(|p| spot(world, p)),
        }),
        after_contact: u.after_contact,
        arrives: u.arrives.map(|t| t.seconds()),
        left: u.left.as_ref().map(|d| Left {
            at: d.at.seconds(),
            way: d.way.clone(),
        }),
        waiting: u.waiting_order().map(|w| waiting(world, u, w)),
        interrupted: u.interrupted.as_ref().map(|i| interrupted(world, i)),
        recovery: world.recovery(u).map(recovery),
    }
}

/// A unit's order that waits to start.
fn waiting(world: &World, u: &WorldUnit, w: WaitingOrder) -> Waiting {
    Waiting {
        order: w.order,
        action: w.action,
        to: w.to.map(|p| spot(world, p)),
        by: w.by,
        paused: w.paused,
        owes_s: w.owes_s,
        starts: w.starts.map(|t| t.seconds()),
        outlook: world.outlook(u).map(outlook),
    }
}

/// What becomes of an order that a contact held up.
fn outlook(v: Verdict) -> Outlook {
    Outlook {
        goes_on: v.goes_on,
        cause: v.cause,
        why: v.why,
    }
}

/// What became of a unit's order that a contact held up.
fn interrupted(world: &World, i: &UnitInterrupted) -> Interrupted {
    Interrupted {
        order: i.order.clone(),
        action: i.action,
        to: i.to.map(|p| spot(world, p)),
        by: i.by.clone(),
        at: i.at.seconds(),
        outcome: outlook(i.verdict.clone()),
    }
}

/// What a unit can count on to recover.
fn recovery(r: UnitRecovery) -> Recovery {
    Recovery {
        steps: r
            .steps
            .into_iter()
            .map(|s| RecoveryStep {
                at: s.at.seconds(),
                readiness: s.readiness,
                strength: s.strength,
            })
            .collect(),
        held_up: r.held_up,
        ends_first: r.ends_first,
    }
}

/// An open contact, as the side knows it.
fn contact(c: SideContact) -> Contact {
    Contact {
        id: c.id,
        opened: c.opened_at.seconds(),
        next_exchange: c.next_exchange.map(|t| t.seconds()),
        enemies: c.enemies,
        last: c.last.map(exchange),
        near: c
            .near
            .into_iter()
            .map(|n| Near {
                unit: n.unit,
                enemy: n.enemy,
                apart: n.apart,
            })
            .collect(),
    }
}

/// An exchange, as the side knows it.
fn exchange(x: SideExchange) -> Exchange {
    Exchange {
        number: x.number,
        at: x.at.seconds(),
        nato_roll: x.nato_roll,
        russia_roll: x.russia_roll,
        edge: match x.relationship {
            Relationship::ClearEdge(side) => Some(Edge { side, clear: true }),
            Relationship::NarrowEdge(side) => Some(Edge { side, clear: false }),
            Relationship::Equal => None,
        },
        units: x
            .units
            .into_iter()
            .map(|u| Fought {
                unit: u.unit,
                response: u.response,
                effects: u.effects,
                plain: u.plain,
                no_way_out: u.no_way_out,
            })
            .collect(),
    }
}

/// How a world that has ended went for the side.
fn summary(s: SideSummary) -> Summary {
    let kept = |k: SideKept| Kept {
        points: k.points,
        of: k.of,
    };
    Summary {
        kept: s.kept.map(kept),
        enemy_kept: s.enemy_kept.map(kept),
        result: s.result.map(|r| DayResult {
            finish: r.finish,
            title: r.title,
            why: r.why,
            conditions: r.conditions,
            tiers: r
                .tiers
                .into_iter()
                .map(|t| TierHeld {
                    tier: t.tier,
                    total: t.total,
                    held: t.held,
                    enemy: t.enemy,
                    contested: t.contested,
                })
                .collect(),
            changed: r
                .changed
                .into_iter()
                .map(|c| ChangedHands {
                    objective: c.objective,
                    how: c.how,
                })
                .collect(),
        }),
        units: s
            .units
            .into_iter()
            .map(|u| UnitDay {
                unit: u.unit,
                contacts: u.contacts,
                exchanges: u.exchanges,
                lost: u.lost,
                regained: u.regained,
                moved_m: u.moved_m,
            })
            .collect(),
    }
}

/// A side's latest report of an enemy unit, and how sure it is now.
fn enemy(world: &World, s: &Sighting) -> Enemy {
    let now = match &world.scenario().contact {
        Some(rules) => rules
            .judgment
            .aged(s.sight, world.now().minutes_since(s.reported_at)),
        None => s.sight,
    };
    let (x, y) = metres(s.at);
    Enemy {
        label: s.label.clone(),
        x,
        y,
        square_m: s.square_m,
        grid: s.grid.clone(),
        sight: s.sight,
        now,
        source: s.source.clone(),
        reported: s.reported_at.seconds(),
        moving: s.moving,
        in_view: s.in_view,
    }
}

impl Preview {
    /// Works out what an order would do. This can take a second or two for
    /// a long route.
    pub fn of(draft: &Draft) -> Preview {
        let terrain = &draft.scenario().terrain;
        let shown = draft.preview();
        let (starts, starts_at) = match shown.starts {
            DraftStarts::Now => (Starts::Now, None),
            DraftStarts::AfterContact(_) => (Starts::AfterContact, None),
            DraftStarts::OnceBack(at) => (Starts::OnceBack, Some(at.seconds())),
        };
        let mut preview = Preview {
            starts,
            starts_at,
            from: spot_on(terrain, shown.from),
            comes_back: None,
            route: None,
            there: false,
            short_by_m: None,
            objectives: shown.objectives,
            cannot_take: shown.cannot_take,
            fall_back: shown.fall_back.map(|f| FallBack {
                from: spot_on(terrain, f.from),
                to: f.route.as_ref().map(|r| spot_on(terrain, r.end())),
                points: f.route.as_ref().map_or_else(Vec::new, |r| timed(r, 0.0)),
                why: f.why,
            }),
            recovery: shown.recovery.map(recovery),
        };
        match shown.goes {
            Goes::Nowhere => {}
            Goes::ComesBack(reason) => preview.comes_back = Some(reason),
            Goes::There { short_by_m } => {
                preview.there = true;
                preview.short_by_m = short_by_m.map(f64::round);
            }
            Goes::Moves(way) => {
                preview.short_by_m = way.short_by_m.map(f64::round);
                preview.route = Some(PlannedRoute {
                    to: spot_on(terrain, way.route.end()),
                    length_m: way.route.length_m().round(),
                    takes_s: way.route.seconds().ceil() as u32,
                    points: timed(&way.route, 0.0),
                    ground: way.ground,
                    crossings: way.crossings,
                    passes: way
                        .passes
                        .into_iter()
                        .map(|p| Passing {
                            enemy: p.enemy,
                            m: p.m.round(),
                        })
                        .collect(),
                });
            }
        }
        preview
    }
}

/// The types of a side's own units, in the order of their keys. The
/// enemy's types stay out: a report never says what kind of unit it saw.
fn kinds(world: &World, side: Side) -> Vec<Kind> {
    let used: BTreeSet<&str> = world
        .units()
        .filter(|u| u.side == side)
        .map(|u| u.kind.as_str())
        .collect();
    let types = &world.scenario().stats.types;
    used.into_iter()
        .filter_map(|id| types.get(id))
        .map(|t| Kind {
            id: t.id.clone(),
            name: t.name.clone(),
            moves: t.moves,
            water: t.water,
            sight_m: t.sight_m,
            weapon_m: t.weapon_m,
            footprint_m: t.footprint_m,
            holds_ground: t.holds_ground,
        })
        .collect()
}

/// The rules' numbers a player plans by. In a scenario without contact,
/// those of contacts and reports stay at 0.
fn rules(world: &World) -> Rules {
    let scenario = world.scenario();
    let stats = &scenario.stats;
    let contact = scenario.contact.as_ref();
    let windows = contact.map(|c| &c.timing.contact);
    Rules {
        hold_m: stats.control.hold_m,
        fall_back_m: stats.contact.fall_back_m,
        exchange_minutes: windows.map_or(0, |w| w.routine_window),
        close_exchange_minutes: windows.map_or(0, |w| w.close_contact_window),
        lull_s: stats.contact.ends_after_s,
        stale_after_minutes: contact.map_or(0, |c| c.judgment.observation.stale_after_minutes),
        observing: stats.watch.observing,
        reorganizing: stats.watch.reorganizing,
        holding_minutes: stats.recovery.holding_minutes,
        reorganizing_minutes: stats.recovery.reorganizing_minutes,
        strength_minutes: stats.recovery.strength_minutes,
    }
}

/// The entry at `i` of the world's log, which `side` may see, as its own
/// log numbers it.
fn log_entry(log: &[Entry], i: usize, side: Side, seq: u64) -> LogEntry {
    let e = &log[i];
    LogEntry {
        seq,
        at: e.at.seconds(),
        time: e.time.clone(),
        to: e.to.label().to_string(),
        text: e.text.clone(),
        plain: Some(plain::words(log, i, side).unwrap_or_default()),
        event: serde_json::to_value(&e.event).expect("an event always writes"),
    }
}

impl Frame {
    /// Where a terrain map lies on the grid, as a seat is told it. The
    /// desktop client's map files carry the same, so that the client
    /// can tell that its map is the world's.
    pub fn of(frame: &olive_drab_terrain::Frame) -> Frame {
        let frame = *frame;
        let mut squares = Vec::new();
        let mut zone_band = String::new();
        let first = |v: i32| v.div_euclid(100_000) * 100_000;
        let mut e0 = first(frame.west_m);
        while e0 < frame.west_m + frame.width_m as i32 {
            let mut n0 = first(frame.south_m);
            while n0 < frame.south_m + frame.height_m as i32 {
                let inside = frame.from_utm(
                    f64::from(e0.max(frame.west_m)) + 0.5,
                    f64::from(n0.max(frame.south_m)) + 0.5,
                );
                let reference = frame.grid_ref(inside, 1);
                let mut words = reference.split(' ');
                zone_band = words.next().unwrap_or_default().to_string();
                let letters = words.next().unwrap_or_default().to_string();
                squares.push(Square { letters, e0, n0 });
                n0 += 100_000;
            }
            e0 += 100_000;
        }
        Frame {
            width_m: frame.width_m,
            height_m: frame.height_m,
            west_m: frame.west_m,
            south_m: frame.south_m,
            zone_band,
            squares,
        }
    }
}

/// How a world runs against the real clock: what its server knows of it,
/// and the world itself doesn't.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pace {
    /// World seconds to each real second.
    pub speed: u32,
    pub begins: Begins,
}

/// Whether a world has begun, or when it does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Begins {
    Begun,
    /// By itself, in this many real seconds.
    In(u32),
    /// Once its host says so.
    OnceToldTo,
}

impl Pace {
    /// The pace of a world that has begun.
    pub fn begun(speed: u32) -> Pace {
        Pace {
            speed,
            begins: Begins::Begun,
        }
    }
}

/// A seat's feed: it tells one seat what its side knows, first all of
/// it, then what changed.
#[derive(Clone, Debug)]
pub struct Feed {
    side: Side,
    /// How many of the world's log entries it has gone through.
    read: usize,
    /// How many of those the side may see: the number of the side's last
    /// entry.
    seq: u64,
    /// The view it last sent.
    sent: Option<View>,
}

impl Feed {
    pub fn new(side: Side) -> Feed {
        Feed {
            side,
            read: 0,
            seq: 0,
            sent: None,
        }
    }

    pub fn side(&self) -> Side {
        self.side
    }

    /// What the side knows now, with the clock as the server knows it.
    fn view(&self, world: &World, pace: Pace) -> View {
        let mut view = View::of(world, self.side);
        view.clock.begun = pace.begins == Begins::Begun;
        view.clock.begins_in_s = match pace.begins {
            Begins::In(s) => Some(s),
            Begins::Begun | Begins::OnceToldTo => None,
        };
        view
    }

    /// Everything the side knows now, with its log entries after number
    /// `log_after`.
    pub fn snapshot(&mut self, world: &World, pace: Pace, log_after: u64) -> Snapshot {
        let side = self.side;
        let scenario = world.scenario();
        let control = world.control();
        self.read = 0;
        self.seq = 0;
        let log = self.new_entries(world, log_after);
        let view = self.view(world, pace);
        self.sent = Some(view.clone());
        Snapshot {
            world: WorldInfo {
                name: world.name().to_string(),
                map: scenario.terrain.manifest.name.clone(),
                start: world.start().seconds(),
                end: world.end().seconds(),
                speed: pace.speed,
                frame: Frame::of(world.scenario().terrain.frame()),
            },
            side: SideInfo {
                side,
                name: scenario.sides.get(&side).cloned().unwrap_or_default(),
                mission: scenario.missions.get(&side).cloned(),
                ways: scenario
                    .ways
                    .get(&side)
                    .map(|ways| {
                        ways.iter()
                            .map(|w| Way {
                                name: w.name.clone(),
                                from: spot(world, w.from),
                                to: spot(world, w.to),
                            })
                            .collect()
                    })
                    .unwrap_or_default(),
            },
            objectives: control
                .objectives
                .iter()
                .map(|o| Site {
                    name: o.name.clone(),
                    kind: o.kind.clone(),
                    tier: o.tier,
                    at: spot(world, o.at),
                })
                .collect(),
            protected: control
                .protected
                .iter()
                .map(|p| Site {
                    name: p.name.clone(),
                    kind: p.kind.clone(),
                    tier: Tier::Protected,
                    at: spot(world, p.at),
                })
                .collect(),
            kinds: kinds(world, side),
            rules: rules(world),
            view,
            log,
        }
    }

    /// What changed for the side since the last snapshot or update, or
    /// `None` when nothing did but the clock. Asked for after a snapshot.
    pub fn update(&mut self, world: &World, pace: Pace) -> Option<Update> {
        let (update, news) = self.changes(world, pace);
        news.then_some(update)
    }

    /// The same as [`Feed::update`], but always an update, if only of
    /// the clock: to keep a quiet seat's clock right.
    pub fn heartbeat(&mut self, world: &World, pace: Pace) -> Update {
        self.changes(world, pace).0
    }

    /// What changed, and whether anything did but the clock's time.
    fn changes(&mut self, world: &World, pace: Pace) -> (Update, bool) {
        let log = self.new_entries(world, self.seq);
        let new = self.view(world, pace);
        let old = self
            .sent
            .replace(new.clone())
            .expect("a feed sends a snapshot first");
        let update = Update {
            clock: new.clock.clone(),
            light: (new.light != old.light).then_some(new.light),
            conditions: (new.conditions != old.conditions).then(|| new.conditions.clone()),
            units: new
                .units
                .iter()
                .filter(|u| !old.units.contains(u))
                .cloned()
                .collect(),
            enemies: new
                .enemies
                .iter()
                .filter(|e| !old.enemies.contains(e))
                .cloned()
                .collect(),
            holds: new
                .holds
                .iter()
                .enumerate()
                .filter(|(i, h)| old.holds.get(*i) != Some(h))
                .map(|(objective, hold)| HoldChange {
                    objective,
                    hold: hold.clone(),
                })
                .collect(),
            contacts: (new.contacts != old.contacts).then(|| new.contacts.clone()),
            summary: new.summary.clone().filter(|_| new.summary != old.summary),
            log,
        };
        let news = !(update.log.is_empty()
            && update.units.is_empty()
            && update.enemies.is_empty()
            && update.holds.is_empty()
            && update.contacts.is_none()
            && update.summary.is_none()
            && update.light.is_none()
            && update.conditions.is_none()
            && new.clock.ended == old.clock.ended
            && new.clock.begun == old.clock.begun);
        (update, news)
    }

    /// The side's entries the feed has not gone through yet, numbered in
    /// the side's own log, keeping those after number `after`.
    fn new_entries(&mut self, world: &World, after: u64) -> Vec<LogEntry> {
        let log = world.events();
        let mut out = Vec::new();
        for i in self.read..log.len() {
            if log[i].to.shown_to(self.side) {
                self.seq += 1;
                if self.seq > after {
                    out.push(log_entry(log, i, self.side, self.seq));
                }
            }
        }
        self.read = log.len();
        out
    }
}
