// SPDX-License-Identifier: AGPL-3.0-or-later
//! A world's folder: the files a world keeps, and making, opening and
//! catching up a world from them.
//!
//! A world is a folder with these files:
//!
//! - `world.toml` names the scenario it plays, the real moment its clock
//!   began, how many world seconds pass in each real second (1 for a
//!   live world), and, if not every side's, whose scripted orders it
//!   plays. A world that waits for its host to begin it names no moment
//!   yet: its clock stands at the scenario's start until then, and its
//!   players can take their seats and give their first orders.
//! - `orders.jsonl` is its journal ([`olive_drab_sim::field::journal`]):
//!   every order given while it ran, written down the moment it is
//!   taken, and every ten minutes of world time a check on its history.
//! - `seats.toml`, once anyone is invited, holds its seats
//!   ([`crate::seats`]).
//! - `running.lock` is what a program running the world holds locked,
//!   so that only one runs it at a time.
//!
//! The journal is the save. To resume, the world plays its scenario again
//! with the journal's orders, checking its history as it goes, then
//! catches up to the real time: a world never pauses while nothing runs
//! it. Nothing is lost when the program stops, however it stops, except
//! an order still being sent.

use std::fs::{File, OpenOptions, TryLockError};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use olive_drab_sim::clock::{self, Time, civil_from_days, days_from_civil};
use olive_drab_sim::field::journal::{self, Line, Replayed};
use olive_drab_sim::field::route::duration;
use olive_drab_sim::field::scenario::is_terrain_scenario;
use olive_drab_sim::field::{Scenario, World};
use olive_drab_sim::units::Side;
use serde::{Deserialize, Serialize};

use crate::{Error, Result};

/// The world's own file, in its folder.
pub const WORLD_FILE: &str = "world.toml";
/// The journal, in the world's folder.
pub const JOURNAL_FILE: &str = "orders.jsonl";
/// The seats, in the world's folder.
pub const SEATS_FILE: &str = "seats.toml";
/// The file a running world holds locked, so that only one program runs
/// it at a time. The lock goes when the program stops, however it stops.
pub const LOCK_FILE: &str = "running.lock";
/// How often a running world writes a check on its history into the
/// journal, in world seconds.
pub const CHECK_EVERY_S: u32 = 600;

/// `world.toml`.
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct WorldFile {
    /// The scenario file the world plays.
    scenario: PathBuf,
    /// The real moment the scenario's start time came, as RFC 3339 text
    /// in UTC. Without it, the world waits for its host to begin it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    began: Option<String>,
    /// World seconds to each real second.
    speed: u32,
    /// The sides whose scripted orders the world plays. Without it,
    /// every side's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    scripted: Option<Vec<Side>>,
}

impl WorldFile {
    /// Reads a world's own file.
    fn read(folder: &Path) -> Result<WorldFile> {
        let path = folder.join(WORLD_FILE);
        let text = std::fs::read_to_string(&path).map_err(|e| {
            Error::new(format!(
                "could not read {}: {e}. Is {} a world's folder? Make one with `olive-drab world new`.",
                path.display(),
                folder.display()
            ))
        })?;
        toml::from_str(&text).map_err(|e| Error::new(format!("{}: {e}", path.display())))
    }

    /// Writes it whole, in place of the old one if there is one.
    fn write(&self, folder: &Path) -> Result<()> {
        let from = match &self.began {
            Some(_) => "from the real moment `began` on",
            None => "once its host begins it",
        };
        let scripted = match &self.scripted {
            Some(_) => "\n# `scripted` names the sides whose scripted orders it plays.",
            None => "",
        };
        let text = format!(
            "# An Olive Drab world, made by `olive-drab`. It plays the scenario named\n\
             # here {from}, `speed` world seconds\n\
             # to each real second. orders.jsonl beside it is its journal: every order\n\
             # given while it ran, and checks on its history.{scripted}\n\
             {}",
            toml::to_string(self).map_err(|e| Error::new(e.to_string()))?
        );
        replace(&folder.join(WORLD_FILE), &text)
    }
}

/// How the journal file ends.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tail {
    /// With a whole line and its line break.
    Whole,
    /// With a whole line but no line break, as after an edit by hand.
    NoBreak,
    /// With a line cut off part way, as when the program stopped while
    /// it wrote the line.
    Cut,
}

/// A world's folder, opened.
pub struct Saved {
    folder: PathBuf,
    file: WorldFile,
    /// When the scenario's start time came, in seconds since 1970 (UTC),
    /// if the world does not wait for its host to begin it.
    began: Option<i64>,
    lines: Vec<Line>,
    tail: Tail,
}

impl Saved {
    /// Opens a world's folder: its file and its journal.
    pub fn open(folder: &Path) -> Result<Saved> {
        let path = folder.join(WORLD_FILE);
        let file = WorldFile::read(folder)?;
        let began = file
            .began
            .as_deref()
            .map(parse_utc)
            .transpose()
            .map_err(|e| Error::new(format!("{}: began: {e}", path.display())))?;
        if file.speed == 0 {
            return Err(Error::new(format!(
                "{}: speed must be at least 1",
                path.display()
            )));
        }
        let journal_path = folder.join(JOURNAL_FILE);
        let text = match std::fs::read_to_string(&journal_path) {
            Ok(text) => text,
            Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
            Err(e) => {
                return Err(Error::new(format!(
                    "could not read {}: {e}",
                    journal_path.display()
                )));
            }
        };
        let (lines, tail) = read_journal(&text)
            .map_err(|e| Error::new(format!("{}: {e}", journal_path.display())))?;
        Ok(Saved {
            folder: folder.to_path_buf(),
            file,
            began,
            lines,
            tail,
        })
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// The scenario file the world plays.
    pub fn scenario_path(&self) -> &Path {
        &self.file.scenario
    }

    /// World seconds to each real second.
    pub fn speed(&self) -> u32 {
        self.file.speed
    }

    /// When the scenario's start time came, in seconds since 1970 (UTC),
    /// or `None` for a world that waits for its host to begin it.
    pub fn began(&self) -> Option<i64> {
        self.began
    }

    /// Begins the world's clock at `began`, in seconds since 1970, and
    /// writes that down.
    pub fn begin(&mut self, began: i64) -> Result<()> {
        begin(&self.folder, began)?;
        self.file.began = Some(format_utc(began));
        self.began = Some(began);
        Ok(())
    }

    /// Has the world play its scenario from where its file is now, and
    /// writes that down if it moved. A file with another name is another
    /// scenario, and an error.
    pub fn plays_from(&mut self, scenario: &Path) -> Result<()> {
        let path = absolute(scenario)?;
        if path == self.file.scenario {
            return Ok(());
        }
        let name = |p: &Path| p.file_name().unwrap_or(p.as_os_str()).display().to_string();
        if path.file_name() != self.file.scenario.file_name() {
            return Err(Error::new(format!(
                "{} plays {}, not {}",
                self.folder.display(),
                name(&self.file.scenario),
                name(&path)
            )));
        }
        self.file.scenario = path;
        self.file.write(&self.folder)
    }

    /// The sides whose scripted orders the world plays: `None` for every
    /// side's.
    pub fn scripted(&self) -> Option<&[Side]> {
        self.file.scripted.as_deref()
    }

    /// How the journal file ends.
    pub fn tail(&self) -> Tail {
        self.tail
    }

    /// The world's clock at a real moment, in seconds since 1970: from
    /// the scenario's start, never past its end.
    pub fn world_time(&self, scenario: &Scenario, real: f64) -> Time {
        let began = self.began.map(|t| t as f64);
        world_time(scenario, began, self.file.speed, real)
    }

    /// Loads the world's scenario, with only the scripted orders the
    /// world plays.
    pub fn scenario(&self) -> Result<Scenario> {
        let mut scenario = Scenario::load(&self.file.scenario)?;
        if let Some(sides) = &self.file.scripted {
            keep_script(&mut scenario, sides);
        }
        Ok(scenario)
    }

    /// Loads the scenario and plays the journal into it. With
    /// `accept_changes`, a changed history is taken as it now plays out.
    pub fn resume(&self, accept_changes: bool) -> Result<(World, Replayed)> {
        let mut world = World::from_scenario(self.scenario()?);
        let replayed = journal::replay(&mut world, &self.lines, accept_changes).map_err(|e| {
            let changed_history = e.is_changed_history();
            let and_then = if changed_history {
                ". To carry on with its orders as the world now plays them, give --accept-changes."
            } else {
                ""
            };
            let journal = self.folder.join(JOURNAL_FILE);
            Error {
                changed_history,
                ..Error::new(format!("{}: {e}{and_then}", journal.display()))
            }
        })?;
        Ok((world, replayed))
    }

    /// Writes the journal again where it needs it: without a last line
    /// cut off as it was written, and, after a changed history was
    /// accepted, without the checks on the old history and the orders
    /// the world now refuses. Returns whether it wrote it.
    pub fn tidy(&mut self, replayed: &Replayed) -> Result<bool> {
        let changed = replayed.differed > 0 || !replayed.refused.is_empty();
        if !changed && self.tail == Tail::Whole {
            return Ok(false);
        }
        if changed {
            let refused: Vec<usize> = replayed.refused.iter().map(|(n, _)| *n).collect();
            self.lines = self
                .lines
                .iter()
                .enumerate()
                .filter(|(i, l)| matches!(l, Line::Order { .. }) && !refused.contains(&(i + 1)))
                .map(|(_, l)| l.clone())
                .collect();
        }
        let text: String = self.lines.iter().map(|l| l.to_json() + "\n").collect();
        replace(&self.folder.join(JOURNAL_FILE), &text)?;
        self.tail = Tail::Whole;
        Ok(true)
    }

    /// The moment of the last line in the journal, if it has one.
    pub fn last_written(&self) -> Option<Time> {
        self.lines.last().map(Line::at)
    }

    /// Opens the journal to add lines to it.
    pub fn journal(&self) -> Result<Journal> {
        let path = self.folder.join(JOURNAL_FILE);
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .map_err(|e| Error::new(format!("could not open {}: {e}", path.display())))?;
        Ok(Journal {
            file,
            last: self.lines.last().cloned(),
        })
    }
}

/// The world's clock at a real moment, in seconds since 1970, for a world
/// whose clock began at `began` and runs `speed` world seconds to each
/// real second: from the scenario's start, never past its end. Without a
/// beginning, it stands at the start.
pub fn world_time(scenario: &Scenario, began: Option<f64>, speed: u32, real: f64) -> Time {
    let elapsed = began.map_or(0.0, |began| ((real - began) * f64::from(speed)).floor());
    let span = scenario.end.seconds_since(scenario.start);
    let seconds = if elapsed <= 0.0 {
        0
    } else {
        elapsed.min(f64::from(span)) as u32
    };
    scenario.start.plus_seconds(seconds)
}

/// How long a world lasts from its beginning, in whole real seconds, at
/// `speed` world seconds to each of them.
pub fn lasts_s(scenario: &Scenario, speed: u32) -> i64 {
    let span = scenario.end.seconds_since(scenario.start);
    i64::from(span.div_ceil(speed))
}

/// Begins the clock of a world that waits, at `began`, in seconds since
/// 1970, and writes that into its folder. A world told to begin later
/// begins then instead. One that has begun stays as it is, and it is an
/// error to ask.
pub fn begin(folder: &Path, began: i64) -> Result<()> {
    let mut file = WorldFile::read(folder)?;
    if let Some(old) = &file.began {
        let old = parse_utc(old).map_err(|e| {
            Error::new(format!("{}: began: {e}", folder.join(WORLD_FILE).display()))
        })?;
        if old <= began {
            return Err(Error::new("the world has begun already"));
        }
    }
    file.began = Some(format_utc(began));
    file.write(folder)
}

/// Drops the scripted orders of every side but `sides`, so that players
/// can command those sides without the script.
pub fn keep_script(scenario: &mut Scenario, sides: &[Side]) {
    let units = &scenario.units;
    scenario.orders.retain(|o| {
        units
            .iter()
            .any(|u| u.id == o.order.unit && sides.contains(&u.side))
    });
}

/// Writes a file whole, in place of the old one: first to a new file
/// beside it, then over the old one, so that a stop part way leaves the
/// old file whole.
pub fn replace(path: &Path, text: &str) -> Result<()> {
    let mut new = path.as_os_str().to_owned();
    new.push(".new");
    let new = PathBuf::from(new);
    let mut file = File::create(&new)
        .map_err(|e| Error::new(format!("could not write {}: {e}", new.display())))?;
    file.write_all(text.as_bytes())?;
    file.sync_all()?;
    std::fs::rename(&new, path)
        .map_err(|e| Error::new(format!("could not replace {}: {e}", path.display())))?;
    Ok(())
}

/// Takes a world's lock, so that no other program runs it while this one
/// does. The lock lasts as long as the file it returns is open.
pub fn lock(folder: &Path) -> Result<File> {
    let path = folder.join(LOCK_FILE);
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&path)
        .map_err(|e| Error::new(format!("could not open {}: {e}", path.display())))?;
    match file.try_lock() {
        Ok(()) => Ok(file),
        Err(TryLockError::WouldBlock) => Err(Error::new(format!(
            "{} is running already, in another window or program: stop that one first",
            folder.display()
        ))),
        Err(TryLockError::Error(e)) => Err(Error::new(format!(
            "could not lock {}: {e}",
            path.display()
        ))),
    }
}

/// Whether a program runs the world now: whether its lock is held.
pub fn running(folder: &Path) -> bool {
    let Ok(file) = OpenOptions::new().write(true).open(folder.join(LOCK_FILE)) else {
        return false;
    };
    matches!(file.try_lock(), Err(TryLockError::WouldBlock))
}

/// Reads a journal's text. A last line cut off part way, which a stop
/// while it was written leaves, is left out: the program wrote it down
/// as it took the order, and stopped before the order was on the disk.
fn read_journal(text: &str) -> std::result::Result<(Vec<Line>, Tail), String> {
    let tail = if text.is_empty() || text.ends_with('\n') {
        Tail::Whole
    } else {
        Tail::NoBreak
    };
    match journal::read(text) {
        Ok(lines) => Ok((lines, tail)),
        Err(e) if tail == Tail::NoBreak => {
            let whole = &text[..text.rfind('\n').map_or(0, |i| i + 1)];
            match journal::read(whole) {
                Ok(lines) => Ok((lines, Tail::Cut)),
                Err(_) => Err(e.to_string()),
            }
        }
        Err(e) => Err(e.to_string()),
    }
}

/// The journal, open for adding lines.
pub struct Journal {
    file: File,
    /// The last line in it.
    last: Option<Line>,
}

impl Journal {
    /// Adds a line, and makes sure it is on the disk before going on.
    pub fn add(&mut self, line: Line) -> Result<()> {
        self.file.write_all((line.to_json() + "\n").as_bytes())?;
        self.file.sync_data()?;
        self.last = Some(line);
        Ok(())
    }

    /// Adds a check on the world's history now, unless the last line is
    /// the same check: a world that has ended, or waits for its start,
    /// needs only one.
    pub fn check(&mut self, world: &World) -> Result<()> {
        let line = Line::Check {
            at: world.now(),
            check: world.check(),
        };
        if self.last.as_ref() == Some(&line) {
            return Ok(());
        }
        self.add(line)
    }
}

/// Seconds since 1970 now, in UTC.
pub fn real_now() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64())
}

/// The first moment after `t` on a whole [`CHECK_EVERY_S`].
pub fn next_check_after(t: Time) -> Time {
    Time::from_seconds((t.seconds() / CHECK_EVERY_S + 1) * CHECK_EVERY_S)
}

/// What a new world is to be.
pub struct NewWorld<'a> {
    pub scenario: &'a Path,
    pub folder: &'a Path,
    /// World seconds to each real second.
    pub speed: u32,
    /// When the scenario's start time comes, in seconds since 1970, or
    /// `None` for a world that waits for its host to begin it.
    pub began: Option<i64>,
    /// The sides whose scripted orders the world plays: `None` for every
    /// side's.
    pub scripted: Option<Vec<Side>>,
}

/// Makes a world's folder, and returns the scenario it plays.
pub fn make(new: &NewWorld) -> Result<Scenario> {
    let path = new.folder.join(WORLD_FILE);
    if path.exists() || new.folder.join(JOURNAL_FILE).exists() {
        return Err(Error::new(format!(
            "{} holds a world already; give a new folder",
            new.folder.display()
        )));
    }
    if new.speed == 0 {
        return Err(Error::new("a world's speed must be at least 1"));
    }
    let scenario_path = absolute(new.scenario)?;
    let text = std::fs::read_to_string(&scenario_path)
        .map_err(|e| Error::new(format!("could not read {}: {e}", scenario_path.display())))?;
    if !is_terrain_scenario(&text) {
        return Err(Error::new(format!(
            "{} is a scenario on sectors; a world plays a scenario on a terrain map",
            new.scenario.display()
        )));
    }
    let scenario = Scenario::load(&scenario_path)?;
    let file = WorldFile {
        scenario: scenario_path,
        began: new.began.map(format_utc),
        speed: new.speed,
        scripted: new.scripted.clone(),
    };
    std::fs::create_dir_all(new.folder)
        .map_err(|e| Error::new(format!("could not make {}: {e}", new.folder.display())))?;
    file.write(new.folder)?;
    File::create(new.folder.join(JOURNAL_FILE))?;
    Ok(scenario)
}

/// A path as it holds from any folder.
fn absolute(path: &Path) -> Result<PathBuf> {
    std::path::absolute(path)
        .map_err(|e| Error::new(format!("could not find {}: {e}", path.display())))
}

/// A world opened and caught up to a real moment.
pub struct CaughtUp {
    pub saved: Saved,
    pub world: World,
    /// What opening it took and found, a line each, to tell whoever
    /// opened it.
    pub notes: Vec<String>,
    /// The same for a host who may also play: without how many orders
    /// the journal holds, or why one was refused, since either could say
    /// something of the enemy's orders.
    pub host_notes: Vec<String>,
}

/// Opens a world and catches it up to the real moment `real`: plays its
/// journal again, then moves its clock on. With `write`, it also tidies
/// the journal where it needs it.
pub fn catch_up(folder: &Path, accept_changes: bool, real: f64, write: bool) -> Result<CaughtUp> {
    let started = Instant::now();
    let mut saved = Saved::open(folder)?;
    let (mut world, replayed) = saved.resume(accept_changes)?;
    // Each note as whoever opened the world reads it, and as a host who
    // may also play reads it.
    let mut said: Vec<(String, String)> = Vec::new();
    let same = |text: String| (text.clone(), text);
    for (n, reason) in &replayed.refused {
        said.push((
            format!(
                "The order on journal line {n} is left out: the world now refuses it: {reason}."
            ),
            format!("The order on journal line {n} is left out: the world now refuses it."),
        ));
    }
    if replayed.differed > 0 {
        said.push(same(format!(
            "The world's history is taken as it now plays out: {} of its checks differed.",
            replayed.differed
        )));
    }
    if saved.tail == Tail::Cut {
        said.push(same(
            "The journal's last line was cut off when the program stopped as it wrote it; it is left out."
                .into(),
        ));
    }
    if write && saved.tidy(&replayed)? {
        said.push(same("The journal is written again to match.".into()));
    }
    let last = saved.last_written();
    let to = saved.world_time(world.scenario(), real);
    world.advance_to(to);
    let took = started.elapsed().as_secs_f64();
    if last.is_some() {
        said.push((
            format!(
                "{}: played again from its journal in {took:.1} s: {}, and {} on its history that matched.",
                world.name(),
                count(replayed.orders, "order"),
                count(replayed.checks, "check"),
            ),
            format!(
                "{}: played again from its journal in {took:.1} s.",
                world.name()
            ),
        ));
    } else {
        said.push(same(format!(
            "{}: loaded in {took:.1} s, with no orders yet.",
            world.name()
        )));
    }
    said.push(same(match last {
        Some(t) if world.now() > t => format!(
            "Its clock reads {}: {} of world time passed since it last ran, at {}.",
            clock::format(world.now()),
            duration(f64::from(world.now().seconds_since(t))),
            clock::format(t)
        ),
        _ => format!("Its clock reads {}.", clock::format(world.now())),
    }));
    let (notes, host_notes) = said.into_iter().unzip();
    Ok(CaughtUp {
        saved,
        world,
        notes,
        host_notes,
    })
}

/// A number of things: `1 order`, `2 orders`.
pub fn count(n: usize, thing: &str) -> String {
    if n == 1 {
        format!("1 {thing}")
    } else {
        format!("{n} {thing}s")
    }
}

/// Seconds since 1970 of an RFC 3339 time, such as
/// `2026-12-07T13:00:00Z` or `2026-12-08T08:00:00+01:00`. The seconds may
/// be left out, and a space may stand for the `T`.
pub fn parse_utc(text: &str) -> std::result::Result<i64, String> {
    let bad = || format!("\"{text}\" is not a time like 2026-12-08T08:00:00+01:00");
    let number = |s: &str| s.parse::<i64>().map_err(|_| bad());
    let (date, rest) = text.trim().split_at_checked(10).ok_or_else(bad)?;
    let date: Vec<&str> = date.split('-').collect();
    let [y, m, d] = date[..] else {
        return Err(bad());
    };
    let (y, m, d) = (number(y)?, number(m)?, number(d)?);
    let rest = rest.strip_prefix(['T', 't', ' ']).ok_or_else(bad)?;
    // The zone: Z, or an offset from UTC.
    let (time, offset) = if let Some(time) = rest.strip_suffix(['Z', 'z']) {
        (time, 0)
    } else {
        let at = rest.rfind(['+', '-']).ok_or_else(bad)?;
        let (time, zone) = rest.split_at(at);
        let (h, min) = zone[1..].split_once(':').ok_or_else(bad)?;
        let (h, min) = (number(h)?, number(min)?);
        if h > 23 || min > 59 {
            return Err(bad());
        }
        let sign = if zone.starts_with('-') { -1 } else { 1 };
        (time, sign * (h * 3600 + min * 60))
    };
    let hms: Vec<&str> = time.split(':').collect();
    let (h, min, s) = match hms[..] {
        [h, min] => (number(h)?, number(min)?, 0),
        [h, min, s] => (number(h)?, number(min)?, number(s)?),
        _ => return Err(bad()),
    };
    if !(1..=12).contains(&m) || h > 23 || min > 59 || s > 59 {
        return Err(bad());
    }
    let (m, d) = (m as u32, u32::try_from(d).map_err(|_| bad())?);
    let first = days_from_civil(y, m, 1);
    let next = if m == 12 {
        days_from_civil(y + 1, 1, 1)
    } else {
        days_from_civil(y, m + 1, 1)
    };
    if d == 0 || i64::from(d) > next - first {
        return Err(bad());
    }
    Ok(days_from_civil(y, m, d) * 86_400 + h * 3600 + min * 60 + s - offset)
}

/// Seconds since 1970 as RFC 3339 text in UTC: `2026-12-07T13:00:00Z`.
pub fn format_utc(t: i64) -> String {
    let (y, m, d) = civil_from_days(t.div_euclid(86_400));
    let s = t.rem_euclid(86_400);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        s / 3600,
        s / 60 % 60,
        s % 60
    )
}

/// Seconds since 1970 as people read them: `2026-12-07 13:00:00 UTC`.
pub fn readable_utc(t: i64) -> String {
    format_utc(t).replace('T', " ").replace('Z', " UTC")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utc_times_read_and_write() {
        assert_eq!(parse_utc("1970-01-01T00:00:00Z"), Ok(0));
        let t = parse_utc("2026-12-07T13:00:00Z").expect("a time");
        assert_eq!(format_utc(t), "2026-12-07T13:00:00Z");
        assert_eq!(parse_utc("2026-12-07 14:00+01:00"), Ok(t));
        assert_eq!(parse_utc("2026-12-07t08:00:00-05:00"), Ok(t));
        assert_eq!(readable_utc(t), "2026-12-07 13:00:00 UTC");
        assert_eq!(
            parse_utc("2028-02-29T00:00:00Z").map(format_utc),
            Ok("2028-02-29T00:00:00Z".into())
        );
        for bad in [
            "2026-12-07",
            "2026-12-07T13:00",
            "2026-02-29T13:00:00Z",
            "2026-13-01T13:00:00Z",
            "2026-00-01T13:00:00Z",
            "2026-12-00T13:00:00Z",
            "2026-12-07T24:00:00Z",
            "2026-12-07T13:00:00+25:00",
            "2026-12-07T13:00:00:00Z",
            "7 December",
        ] {
            assert!(parse_utc(bad).is_err(), "{bad}");
        }
        assert_eq!(format_utc(-1), "1969-12-31T23:59:59Z");
    }

    /// A scenario of the repository's.
    fn scenario(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../data/scenarios")
            .join(name)
    }

    #[test]
    fn a_world_waits_until_it_is_begun_and_keeps_the_moment() {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test-scratch/server/folder-waits");
        let _ = std::fs::remove_dir_all(&folder);
        let made = make(&NewWorld {
            scenario: &scenario("sejny-movement.toml"),
            folder: &folder,
            speed: 10,
            began: None,
            scripted: None,
        })
        .expect("the world is made");
        let mut saved = Saved::open(&folder).expect("it opens");
        assert_eq!(saved.began(), None);
        assert_eq!(saved.world_time(&made, real_now()), made.start);

        saved.begin(1_800_000_000).expect("it begins");
        assert_eq!(
            saved.world_time(&made, 1_800_000_001.5),
            made.start.plus_seconds(15)
        );
        let again = Saved::open(&folder).expect("it opens again");
        assert_eq!(again.began(), Some(1_800_000_000));
        // Begun at that moment, it can't begin again after it. Seen from
        // before, it had yet to begin, and can begin sooner.
        let e = begin(&folder, 1_800_000_000).expect_err("it has begun");
        assert_eq!(e.to_string(), "the world has begun already");
        begin(&folder, 1_799_999_000).expect("it begins sooner");

        // The scenario's file can move, but not turn into another.
        let mut saved = Saved::open(&folder).expect("it opens");
        assert_eq!(saved.began(), Some(1_799_999_000));
        let moved = scenario("../scenarios/sejny-movement.toml");
        saved.plays_from(&moved).expect("written down");
        let mut saved = Saved::open(&folder).expect("it opens");
        // Saving uses an absolute path. Windows resolves the ".." components.
        assert_eq!(saved.file.scenario, std::path::absolute(moved).unwrap());
        assert_eq!(saved.began(), Some(1_799_999_000));
        assert_eq!(saved.scenario().expect("it loads").name, made.name);
        let e = saved
            .plays_from(&scenario("sejny-contact.toml"))
            .expect_err("another scenario");
        assert!(
            e.to_string()
                .ends_with(" plays sejny-movement.toml, not sejny-contact.toml"),
            "{e}"
        );
    }

    #[test]
    fn a_world_can_play_only_some_sides_scripts() {
        let path = scenario("sejny-day.toml");
        let load = || Scenario::load(&path).expect("it loads");
        let scenario = load();
        let of = |s: &Scenario, side: Side| {
            s.orders
                .iter()
                .filter(|o| {
                    s.units
                        .iter()
                        .any(|u| u.id == o.order.unit && u.side == side)
                })
                .count()
        };
        let (nato, russia) = (of(&scenario, Side::Nato), of(&scenario, Side::Russia));
        assert!(nato > 0 && russia > 0);
        let mut only = load();
        keep_script(&mut only, &[Side::Russia]);
        assert_eq!(
            (of(&only, Side::Nato), of(&only, Side::Russia)),
            (0, russia)
        );
        let mut none = load();
        keep_script(&mut none, &[]);
        assert!(none.orders.is_empty());
    }
}
