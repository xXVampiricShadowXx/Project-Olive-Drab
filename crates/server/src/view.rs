// SPDX-License-Identifier: AGPL-3.0-or-later
//! What each side may know of a world, and the feed that tells a seat of
//! it as the world runs.
//!
//! The engine keeps the true state of the world, and marks each log
//! entry public, for one side, or for the master record only. A side may
//! know:
//!
//! - the world's name, its map, its clock and its start and end;
//! - the light and the weather in force, which everyone sees;
//! - its own units, all about them, and its own ways on and off the map;
//! - its picture of the enemy: the latest report of each enemy unit it
//!   has seen, under its own label for that unit, never the unit's name,
//!   and only as precise and as fresh as the report;
//! - who holds each objective, which the rules make public;
//! - the log entries for it and the public ones, numbered in its own
//!   log, so that the numbers say nothing of the entries it doesn't see.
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

use olive_drab_sim::clock;
use olive_drab_sim::field::World;
use olive_drab_sim::field::picture::Sighting;
use olive_drab_sim::field::world::{Entry, Stance as UnitStance, Unit as WorldUnit};
use olive_drab_sim::units::Side;
use olive_drab_terrain::{DM_PER_M, Point, Tier};

use crate::protocol::{
    Clock, Enemy, Frame, Hold, HoldChange, Instruction, Left, LogEntry, Route, SideInfo, Site,
    Snapshot, Spot, Square, Stance, Status, Unit, Update, View, Way, WorldInfo,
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
fn spot(world: &World, p: Point) -> Spot {
    let (x, y) = metres(p);
    Spot {
        x,
        y,
        grid: world.grid(p),
    }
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
                .map(|h| Hold {
                    holder: h.holder,
                    contested: h.contested,
                })
                .collect(),
        }
    }
}

fn clock_of(world: &World) -> Clock {
    Clock {
        now: world.now().seconds(),
        time: clock::format(world.now()),
        ended: world.has_ended(),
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
    let route = u.current().map(|leg| {
        let start = f64::from(leg.start.seconds());
        Route {
            order: leg.order.clone(),
            to: spot(world, leg.route.end()),
            arrives: leg.end().seconds(),
            points: leg
                .route
                .points
                .iter()
                .zip(&leg.route.times)
                .map(|(p, t)| {
                    let (x, y) = metres(*p);
                    [tenths(start + t), x, y]
                })
                .collect(),
        }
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
        arrives: u.arrives.map(|t| t.seconds()),
        left: u.left.as_ref().map(|d| Left {
            at: d.at.seconds(),
            way: d.way.clone(),
        }),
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
        reported: s.reported_at.seconds(),
        moving: s.moving,
        in_view: s.in_view,
    }
}

/// A log entry as a side's own log numbers it.
fn log_entry(e: &Entry, seq: u64) -> LogEntry {
    LogEntry {
        seq,
        at: e.at.seconds(),
        time: e.time.clone(),
        to: e.to.label().to_string(),
        text: e.text.clone(),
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

    /// Everything the side knows now, with its log entries after number
    /// `log_after`. `speed` is the world's: world seconds to each real
    /// second.
    pub fn snapshot(&mut self, world: &World, speed: u32, log_after: u64) -> Snapshot {
        let side = self.side;
        let scenario = world.scenario();
        let control = world.control();
        self.read = 0;
        self.seq = 0;
        let log = self.new_entries(world, log_after);
        let view = View::of(world, side);
        self.sent = Some(view.clone());
        Snapshot {
            world: WorldInfo {
                name: world.name().to_string(),
                map: scenario.terrain.manifest.name.clone(),
                start: world.start().seconds(),
                end: world.end().seconds(),
                speed,
                frame: Frame::of(world.scenario().terrain.frame()),
            },
            side: SideInfo {
                side,
                name: scenario.sides.get(&side).cloned().unwrap_or_default(),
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
            view,
            log,
        }
    }

    /// What changed for the side since the last snapshot or update, or
    /// `None` when nothing did but the clock. Asked for after a snapshot.
    pub fn update(&mut self, world: &World) -> Option<Update> {
        let (update, news) = self.changes(world);
        news.then_some(update)
    }

    /// The same as [`Feed::update`], but always an update, if only of
    /// the clock: to keep a quiet seat's clock right.
    pub fn heartbeat(&mut self, world: &World) -> Update {
        self.changes(world).0
    }

    /// What changed, and whether anything did but the clock's time.
    fn changes(&mut self, world: &World) -> (Update, bool) {
        let log = self.new_entries(world, self.seq);
        let new = View::of(world, self.side);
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
                    hold: *hold,
                })
                .collect(),
            log,
        };
        let news = !(update.log.is_empty()
            && update.units.is_empty()
            && update.enemies.is_empty()
            && update.holds.is_empty()
            && update.light.is_none()
            && update.conditions.is_none()
            && new.clock.ended == old.clock.ended);
        (update, news)
    }

    /// The side's entries the feed has not gone through yet, numbered in
    /// the side's own log, keeping those after number `after`.
    fn new_entries(&mut self, world: &World, after: u64) -> Vec<LogEntry> {
        let mut out = Vec::new();
        for e in &world.events()[self.read..] {
            if e.to.shown_to(self.side) {
                self.seq += 1;
                if self.seq > after {
                    out.push(log_entry(e, self.seq));
                }
            }
        }
        self.read = world.events().len();
        out
    }
}
