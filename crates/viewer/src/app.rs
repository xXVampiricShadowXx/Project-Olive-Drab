// SPDX-License-Identifier: AGPL-3.0-or-later
//! The viewer's state, and what each click, key, drag and tick does to
//! it: the moment shown, whose picture, the unit followed, the part of the
//! map in view, and playback.

use std::collections::HashMap;

use crate::data::{Data, Unit};
use crate::json;
use crate::ops::Ops;
use crate::text::round;

/// The page's speed menu starts at 60 game seconds to a real second.
const START_SPEED: f64 = 60.0;

/// The map's scale, and its size in map pixels.
#[derive(Clone, Copy)]
pub(crate) struct Geo {
    pub mpp: f64,
    pub height_m: f64,
    pub width_px: f64,
    pub height_px: f64,
}

impl Geo {
    /// A place on the map, in map pixels from the top left.
    pub fn px(self, x: f64, y: f64) -> (f64, f64) {
        (x / self.mpp, (self.height_m - y) / self.mpp)
    }
}

/// A unit's track: one list of moments and places across all its moves,
/// from the start of the run.
pub(crate) struct Track {
    pub t: Vec<f64>,
    pub x: Vec<f64>,
    pub y: Vec<f64>,
    /// When each move ends: the time of its last point.
    pub ends: Vec<f64>,
}

impl Track {
    fn new(u: &Unit, start: f64) -> Track {
        let (mut t, mut x, mut y) = (vec![start], vec![u.start.0], vec![u.start.1]);
        for p in u.legs.iter().flat_map(|l| &l.points) {
            t.push(p[0]);
            x.push(p[1]);
            y.push(p[2]);
        }
        let ends = u
            .legs
            .iter()
            .map(|l| l.points.last().map_or(f64::NEG_INFINITY, |p| p[0]))
            .collect();
        Track { t, x, y, ends }
    }

    /// Where the unit is at `t`, and the last point of its track it has
    /// reached.
    pub fn at(&self, t: f64) -> (f64, f64, usize) {
        let last = self.t.len() - 1;
        if t >= self.t[last] {
            return (self.x[last], self.y[last], last);
        }
        // Before its track begins, it is where it starts.
        if t < self.t[0] {
            return (self.x[0], self.y[0], 0);
        }
        let (mut lo, mut hi) = (0, last);
        while lo < hi {
            let mid = (lo + hi).div_ceil(2);
            if self.t[mid] <= t {
                lo = mid;
            } else {
                hi = mid - 1;
            }
        }
        let j = lo + 1;
        let f = if self.t[j] > self.t[lo] {
            (t - self.t[lo]) / (self.t[j] - self.t[lo])
        } else {
            1.0
        };
        (
            self.x[lo] + (self.x[j] - self.x[lo]) * f,
            self.y[lo] + (self.y[j] - self.y[lo]) * f,
            lo,
        )
    }

    /// The move the unit is making at `t`, if any.
    pub fn leg_at(&self, u: &Unit, t: f64) -> Option<usize> {
        u.legs
            .iter()
            .zip(&self.ends)
            .position(|(l, end)| l.start <= t && t < *end)
    }
}

/// A side's reports grouped by the enemy's label, as places in its
/// picture, labels in the order they first appear.
pub(crate) type ByLabel = Vec<(String, Vec<usize>)>;

/// What the page holds for a unit shown on the map: the part of its trail
/// already drawn, up to the last point it reached.
#[derive(Default)]
pub(crate) struct Part {
    pub reached: Option<usize>,
    pub trail: String,
}

/// The replay viewer: the run's data, what the page shows of it, and the
/// changes to send the page.
pub struct App {
    pub(crate) d: Data,
    pub(crate) geo: Geo,
    pub(crate) tracks: Vec<Track>,
    pub(crate) unit_by_id: HashMap<String, usize>,
    /// Each unit's states, as places in `d.states`.
    pub(crate) states_of: HashMap<String, Vec<usize>>,
    /// When units were in a contact.
    pub(crate) fights: Vec<(f64, f64)>,
    /// Each side's reports, by the enemy's label, as places in its picture.
    pub(crate) reports_of: Vec<(String, ByLabel)>,
    /// Each objective's changes, as places in the control record.
    pub(crate) holds_of: HashMap<usize, Vec<usize>>,
    /// The changes that gave an objective to the other side.
    pub(crate) takes: Vec<usize>,
    /// The sites that are objectives.
    pub(crate) objectives: Vec<usize>,

    /// The moment shown.
    pub(crate) t: f64,
    /// The side the record is filtered to, if any.
    pub(crate) side: Option<String>,
    /// The unit followed: picked in the list, or named by a log line.
    pub(crate) selected: Option<String>,
    /// The part of the map in view, in map pixels.
    pub(crate) vx: f64,
    pub(crate) vy: f64,
    pub(crate) vw: f64,
    /// The map box's size on screen, in CSS pixels.
    pub(crate) width: f64,
    pub(crate) height: f64,

    playing: bool,
    last: f64,
    speed: f64,
    /// A frame was asked for and hasn't come.
    pending: bool,
    /// Another frame is wanted.
    wants: bool,
    pointers: Vec<(i32, f64, f64)>,
    pinch: f64,

    /// For each unit, what the page holds while it is shown.
    pub(crate) parts: Vec<Option<Part>>,
    /// The log lines shown, as places in `d.events`.
    pub(crate) shown_events: Vec<usize>,
    /// The ways shown, with where each is drawn.
    pub(crate) shown_ways: Vec<(usize, String, String)>,
    /// The last log line reached when the log was last marked; -2 when it
    /// has not been.
    pub(crate) last_current: i64,
    pub(crate) ops: Ops,
}

impl App {
    /// Starts the viewer on a replay's data, with the map box `width` by
    /// `height` CSS pixels. The first batch of changes fills the page.
    pub fn new(data: &str, width: f64, height: f64) -> Result<App, String> {
        let d = Data::read(&json::parse(data)?)?;
        let mpp = d.frame.m_per_px;
        let geo = Geo {
            mpp,
            height_m: d.frame.height_m,
            width_px: d.frame.width_m / mpp,
            height_px: d.frame.height_m / mpp,
        };
        let tracks: Vec<Track> = d.units.iter().map(|u| Track::new(u, d.start)).collect();
        let unit_by_id = d
            .units
            .iter()
            .enumerate()
            .map(|(i, u)| (u.id.clone(), i))
            .collect();

        // Each unit's states, and the spans when it was in a contact.
        let mut states_of: HashMap<String, Vec<usize>> = HashMap::new();
        let mut order = Vec::new();
        for (i, s) in d.states.iter().enumerate() {
            states_of
                .entry(s.unit.clone())
                .or_insert_with(|| {
                    order.push(s.unit.clone());
                    Vec::new()
                })
                .push(i);
        }
        let mut fights = Vec::new();
        for unit in &order {
            let mut from = None;
            for &i in &states_of[unit] {
                let s = &d.states[i];
                if s.contact.is_some() && from.is_none() {
                    from = Some(s.t);
                } else if s.contact.is_none()
                    && let Some(f) = from.take()
                {
                    fights.push((f, s.t));
                }
            }
            if let Some(f) = from {
                fights.push((f, d.end));
            }
        }

        let reports_of = d
            .pictures
            .iter()
            .map(|(side, list)| {
                let mut by_label: ByLabel = Vec::new();
                for (i, r) in list.iter().enumerate() {
                    match by_label.iter_mut().find(|(label, _)| *label == r.label) {
                        Some((_, entries)) => entries.push(i),
                        None => by_label.push((r.label.clone(), vec![i])),
                    }
                }
                (side.clone(), by_label)
            })
            .collect();

        // Who holds each objective as the day goes, and each time one
        // changed hands.
        let mut holds_of: HashMap<usize, Vec<usize>> = HashMap::new();
        let mut takes = Vec::new();
        if let Some(control) = &d.control {
            let mut holder: HashMap<usize, &str> = HashMap::new();
            for (k, c) in control.changes.iter().enumerate() {
                holds_of.entry(c.i).or_default().push(k);
                let before = holder
                    .get(&c.i)
                    .copied()
                    .filter(|h| !h.is_empty())
                    .unwrap_or(&control.start);
                if c.holder != before {
                    takes.push(k);
                }
                holder.insert(c.i, &c.holder);
            }
        }
        let objectives = d
            .sites
            .iter()
            .enumerate()
            .filter(|(_, s)| s.obj.is_some())
            .map(|(i, _)| i)
            .collect();

        // Open at the first contact, or else at the busiest moment of the
        // run, paused.
        let span = (d.end - d.start).max(1.0);
        let mut best = (-1_i64, d.start);
        for i in 0..=400 {
            let s = d.start + span * f64::from(i) / 400.0;
            let moving = d
                .units
                .iter()
                .zip(&tracks)
                .filter(|(u, tr)| tr.leg_at(u, s).is_some())
                .count() as i64;
            if moving > best.0 {
                best = (moving, s);
            }
        }
        let t = if fights.is_empty() {
            round(best.1)
        } else {
            fights.iter().map(|f| f.0).fold(f64::INFINITY, f64::min)
        };

        let units = d.units.len();
        let mut app = App {
            geo,
            tracks,
            unit_by_id,
            states_of,
            fights,
            reports_of,
            holds_of,
            takes,
            objectives,
            t,
            side: None,
            selected: None,
            vx: 0.0,
            vy: 0.0,
            vw: geo.width_px,
            width,
            height,
            playing: false,
            last: 0.0,
            speed: START_SPEED,
            pending: false,
            wants: false,
            pointers: Vec::new(),
            pinch: 0.0,
            parts: (0..units).map(|_| None).collect(),
            shown_events: Vec::new(),
            shown_ways: Vec::new(),
            last_current: -2,
            ops: Ops::default(),
            d,
        };
        app.setup();
        let idle = app.idle_readout();
        app.ops.text("readout", &idle);
        app.draw_ways();
        app.build();
        app.icon();
        app.fit_units();
        Ok(app)
    }

    /// The changes made since the last call, for the page.
    pub fn take_ops(&mut self) -> String {
        self.ops.take()
    }

    /// Whether to ask the page for an animation frame: once for each
    /// frame wanted, and not while one is on its way.
    pub fn wants_frame(&mut self) -> bool {
        let ask = self.wants && !self.pending;
        self.wants = false;
        if ask {
            self.pending = true;
        }
        ask
    }

    /// The moment shown, in seconds since 00:00 on Day 1.
    pub fn time(&self) -> f64 {
        self.t
    }

    pub fn is_playing(&self) -> bool {
        self.playing
    }

    /// A click or key, named by the page: `play`, the map buttons `zin`,
    /// `zout`, `fit` and `all`, `side:` and a side (or nothing for both),
    /// `unit:` and a unit's place in the list, or `log:` and a log line's.
    /// `now` is the page's clock, in milliseconds.
    pub fn act(&mut self, action: &str, now: f64) {
        match action {
            "play" => self.play(!self.playing, now),
            "zin" => self.zoom(1.0 / 1.5, self.width / 2.0, self.height / 2.0),
            "zout" => self.zoom(1.5, self.width / 2.0, self.height / 2.0),
            "fit" => self.fit_units(),
            "all" => self.fit_to(0.0, 0.0, self.geo.width_px, self.geo.height_px),
            _ => {
                if let Some(side) = action.strip_prefix("side:") {
                    self.choose_side(side);
                } else if let Some(i) = action.strip_prefix("unit:") {
                    if let Some(u) = i.parse::<usize>().ok().and_then(|i| self.d.units.get(i)) {
                        let id = u.id.clone();
                        self.select(&id, true);
                    }
                } else if let Some(i) = action.strip_prefix("log:")
                    && let Ok(i) = i.parse::<usize>()
                {
                    self.jump(i);
                }
            }
        }
    }

    /// An animation frame, at the page's clock in milliseconds.
    pub fn frame(&mut self, now: f64) {
        self.pending = false;
        if !self.playing {
            return;
        }
        // A frame's time can be a moment earlier than the key or click
        // that started playback, so never step back.
        let dt = ((now - self.last) / 1000.0).clamp(0.0, 0.25);
        self.last = now;
        self.t = (self.t + dt * self.speed).min(self.d.end);
        self.draw();
        if self.t >= self.d.end {
            self.playing = false;
            self.icon();
            return;
        }
        self.wants = true;
    }

    /// The time bar moved to `t`.
    pub fn scrub(&mut self, t: f64) {
        self.t = t;
        self.draw();
    }

    /// Game seconds for each real second.
    pub fn set_speed(&mut self, speed: f64) {
        self.speed = speed;
    }

    /// A pointer on the map, at `x`, `y` CSS pixels from the map box's top
    /// left: `kind` 0 is down, 1 a move, 2 up or cancelled, 3 leaving.
    pub fn pointer(&mut self, kind: u32, id: i32, x: f64, y: f64) {
        match kind {
            0 => {
                match self.pointers.iter_mut().find(|p| p.0 == id) {
                    Some(p) => *p = (id, x, y),
                    None => self.pointers.push((id, x, y)),
                }
                self.ops.class("map", "dragging", true);
            }
            1 => {
                let k = self.k();
                let (mx, my) = (self.vx + x * k, self.vy + y * k);
                let here = self
                    .d
                    .frame
                    .grid(mx * self.geo.mpp, self.geo.height_m - my * self.geo.mpp);
                let readout = format!("{} {here}", self.d.frame.zone_band);
                self.ops.text("readout", &readout);
                let Some(p) = self.pointers.iter().position(|p| p.0 == id) else {
                    return;
                };
                let (_, ox, oy) = self.pointers[p];
                self.pointers[p] = (id, x, y);
                if self.pointers.len() == 1 {
                    self.vx -= (x - ox) * k;
                    self.vy -= (y - oy) * k;
                    self.draw();
                } else if self.pointers.len() == 2 {
                    let (a, c) = (self.pointers[0], self.pointers[1]);
                    let d = (a.1 - c.1).hypot(a.2 - c.2);
                    if self.pinch != 0.0 {
                        self.zoom(self.pinch / d, (a.1 + c.1) / 2.0, (a.2 + c.2) / 2.0);
                    }
                    self.pinch = d;
                }
            }
            2 => {
                self.pointers.retain(|p| p.0 != id);
                if self.pointers.len() < 2 {
                    self.pinch = 0.0;
                }
                if self.pointers.is_empty() {
                    self.ops.class("map", "dragging", false);
                }
            }
            _ => {
                let idle = self.idle_readout();
                self.ops.text("readout", &idle);
            }
        }
    }

    /// The wheel turned over the map at `x`, `y`.
    pub fn wheel(&mut self, dy: f64, x: f64, y: f64) {
        self.zoom(if dy > 0.0 { 1.18 } else { 1.0 / 1.18 }, x, y);
    }

    /// The map box is now `width` by `height` CSS pixels.
    pub fn resize(&mut self, width: f64, height: f64) {
        self.width = width;
        self.height = height;
        self.draw();
    }

    fn idle_readout(&self) -> String {
        format!("{} grid: point at the map", self.d.frame.zone_band)
    }

    fn play(&mut self, on: bool, now: f64) {
        if on && self.t >= self.d.end {
            self.t = self.d.start;
        }
        self.playing = on && self.t < self.d.end;
        self.icon();
        if self.playing {
            self.last = now;
            self.wants = true;
        }
    }

    /// Filters the record to one side, or both with an empty `side`.
    fn choose_side(&mut self, side: &str) {
        if self.d.view != "master" {
            return;
        }
        self.side = (!side.is_empty()).then(|| side.to_string());
        for (key, id) in [
            ("", "view-all"),
            ("nato", "view-nato"),
            ("russia", "view-russia"),
        ] {
            let pressed = if key == side { "true" } else { "false" };
            self.ops.attr(id, "aria-pressed", pressed);
        }
        self.draw_ways();
        self.build();
        self.draw();
    }

    /// Jumps to a log line's moment, following the unit it is about.
    fn jump(&mut self, i: usize) {
        let Some(e) = self.d.events.get(i) else {
            return;
        };
        self.t = e.t;
        if let Some(unit) = e.unit.clone().filter(|u| !u.is_empty()) {
            self.select(&unit, false);
        }
        self.draw();
    }

    /// Follows a unit; picked again from the list, it stops following it.
    /// From the list, the map also centres on it.
    pub(crate) fn select(&mut self, id: &str, centre: bool) {
        self.selected = if self.selected.as_deref() == Some(id) && centre {
            None
        } else {
            Some(id.to_string())
        };
        for (i, u) in self.d.units.iter().enumerate() {
            if self.parts[i].is_some() {
                let pressed = self.selected.as_deref() == Some(u.id.as_str());
                self.ops.attr(
                    &format!("ub{i}"),
                    "aria-pressed",
                    if pressed { "true" } else { "false" },
                );
            }
        }
        for &i in &self.shown_events {
            let mine = self.selected.is_some()
                && self.d.events[i].unit.as_deref() == self.selected.as_deref();
            self.ops.class(&format!("ev{i}"), "mine", mine);
        }
        if centre && let Some(&u) = self.selected.as_ref().and_then(|s| self.unit_by_id.get(s)) {
            let (x, y, _) = self.tracks[u].at(self.t);
            let (sx, sy) = self.geo.px(x, y);
            self.vx = sx - self.vw / 2.0;
            self.vy = sy - self.vw * self.height / self.width.max(1.0) / 2.0;
        }
        self.draw();
    }

    /// Map pixels to a CSS pixel.
    pub(crate) fn k(&self) -> f64 {
        self.vw / self.width.max(1.0)
    }

    pub(crate) fn set_view(&mut self) {
        let vh = self.vw * self.height / self.width.max(1.0);
        let view = format!(
            "{} {} {} {}",
            crate::text::num(self.vx),
            crate::text::num(self.vy),
            crate::text::num(self.vw),
            crate::text::num(vh)
        );
        self.ops.attr("map", "viewBox", &view);
    }

    /// Shows the part of the map from `x0`, `y0` to `x1`, `y1`, with room
    /// around it, but never less than 1.5 km across.
    pub(crate) fn fit_to(&mut self, x0: f64, y0: f64, x1: f64, y1: f64) {
        let aspect = self.height / self.width.max(1.0);
        let w = (x1 - x0).max((y1 - y0) / aspect).max(1500.0 / self.geo.mpp);
        self.vw = (w * 1.15).min(self.geo.width_px * 1.2);
        let vh = self.vw * aspect;
        self.vx = (x0 + x1) / 2.0 - self.vw / 2.0;
        self.vy = (y0 + y1) / 2.0 - vh / 2.0;
        self.draw();
    }

    /// Shows everywhere the units shown go.
    pub(crate) fn fit_units(&mut self) {
        let (mut x0, mut y0, mut x1, mut y1) = (
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        );
        for (u, tr) in self.d.units.iter().zip(&self.tracks) {
            if !self.visible(u) {
                continue;
            }
            for j in 0..tr.t.len() {
                let (x, y) = self.geo.px(tr.x[j], tr.y[j]);
                x0 = x0.min(x);
                x1 = x1.max(x);
                y0 = y0.min(y);
                y1 = y1.max(y);
            }
        }
        if x0 == f64::INFINITY {
            self.fit_to(0.0, 0.0, self.geo.width_px, self.geo.height_px);
        } else {
            self.fit_to(x0, y0, x1, y1);
        }
    }

    /// Zooms by `factor` about `cx`, `cy` CSS pixels from the map box's
    /// top left.
    pub(crate) fn zoom(&mut self, factor: f64, cx: f64, cy: f64) {
        let k = self.k();
        let (mx, my) = (self.vx + cx * k, self.vy + cy * k);
        self.vw = (self.geo.width_px * 1.5).min((self.vw * factor).max(80.0));
        let k = self.k();
        self.vx = mx - cx * k;
        self.vy = my - cy * k;
        self.draw();
    }

    /// Whether a unit is on the side shown.
    pub(crate) fn visible(&self, u: &Unit) -> bool {
        self.side.as_deref().is_none_or(|s| u.side == s)
    }

    /// Whose picture of the enemy is shown, if one side's.
    pub(crate) fn viewer(&self) -> Option<&str> {
        self.side
            .as_deref()
            .or((self.d.view != "master").then_some(self.d.view.as_str()))
    }

    /// A unit's state at `t`, as its place in `d.states`.
    pub(crate) fn state_at(&self, unit: &str, t: f64) -> Option<usize> {
        let list = self.states_of.get(unit)?;
        let n = list.partition_point(|&i| self.d.states[i].t <= t);
        n.checked_sub(1).map(|n| list[n])
    }

    /// Who holds an objective at `t`, and whether it is contested.
    pub(crate) fn hold_at(&self, obj: usize, t: f64) -> (&str, bool) {
        let Some(control) = &self.d.control else {
            return ("", false);
        };
        let list = self.holds_of.get(&obj).map_or(&[][..], Vec::as_slice);
        let n = list.partition_point(|&i| control.changes[i].t <= t);
        match n.checked_sub(1) {
            Some(n) => {
                let c = &control.changes[list[n]];
                (&c.holder, c.contested)
            }
            None => (&control.start, false),
        }
    }
}
