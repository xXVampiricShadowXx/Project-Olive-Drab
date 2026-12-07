// SPDX-License-Identifier: AGPL-3.0-or-later
//! The page's parts that change only with the side shown: the words about
//! the run, the time bar, places, sites and ways, and each unit's marks,
//! list entry and log lines.

use std::fmt::Write;

use crate::app::{App, Part};
use crate::data::Unit;
use crate::text::{cap, esc, fixed, num, stamp, undated};

const NATO_FRAME: &str = r#"<rect x="-13" y="-9" width="26" height="18" rx="1"/>"#;
const RUSSIA_FRAME: &str = r#"<path d="M0 -14L14 0L0 14L-14 0Z"/>"#;
const PLAY: &str =
    r#"<svg viewBox="0 0 18 18"><path d="M4 2L16 9L4 16Z" fill="currentColor"/></svg>"#;
const PAUSE: &str = r#"<svg viewBox="0 0 18 18"><rect x="3" y="2" width="4" height="14" fill="currentColor"/><rect x="11" y="2" width="4" height="14" fill="currentColor"/></svg>"#;

/// A side's colour.
pub(crate) fn colour(side: &str) -> &'static str {
    if side == "nato" {
        "var(--nato)"
    } else {
        "var(--russia)"
    }
}

/// A side's name in the page's words.
pub(crate) fn side_name(side: &str) -> &'static str {
    if side == "nato" { "NATO" } else { "Russia" }
}

/// A place's name size and weight, for the towns and villages shown.
pub(crate) fn place_style(kind: &str) -> Option<(f64, u32)> {
    match kind {
        "town" => Some((15.0, 700)),
        "village" => Some((12.0, 500)),
        _ => None,
    }
}

/// A unit's symbol, drawn in screen pixels around its place: the side's
/// frame, and inside it how it moves.
pub(crate) fn symbol(u: &Unit) -> String {
    let friend = u.side == "nato";
    let frame = if friend { NATO_FRAME } else { RUSSIA_FRAME };
    let fill = if friend {
        "var(--nato-fill)"
    } else {
        "var(--russia-fill)"
    };
    let (w, h, foot) = if friend { (9, 6, 9) } else { (6, 6, 14) };
    let moves = u.moves.as_deref();
    let inside = match moves {
        Some("on foot") => format!(
            r#"<path d="M{} {}L{w} {h}M{} {h}L{w} {}"/>"#,
            -w, -h, -w, -h
        ),
        Some("tracked") => format!(r#"<ellipse rx="{}" ry="{}" fill="none"/>"#, w - 1, h - 2),
        Some("boat") => r#"<path d="M-8 -2H8L5 4H-5Z" fill="var(--sym)"/>"#.to_string(),
        _ => String::new(),
    };
    let mut under = String::new();
    if moves == Some("wheeled") {
        let y = foot + 4;
        let _ = write!(
            under,
            r#"<circle cx="-5" cy="{y}" r="2.6" fill="var(--halo)"/><circle cx="5" cy="{y}" r="2.6" fill="var(--halo)"/>"#
        );
    }
    if u.water && moves != Some("boat") {
        let y = foot + if moves == Some("wheeled") { 10 } else { 4 };
        let _ = write!(
            under,
            r#"<path d="M-9 {y}q2.25 -3 4.5 0t4.5 0t4.5 0t4.5 0" fill="none"/>"#
        );
    }
    format!(
        r#"<g fill="{fill}" stroke="var(--sym)" stroke-width="1.6" stroke-linejoin="round">{frame}{inside}{under}</g>"#
    )
}

/// An enemy unit as a side's report shows it: the enemy's frame with
/// nothing inside, since a report does not say what the enemy is, and a
/// question mark while it is only suspected or too old to trust.
pub(crate) fn ghost(enemy: &str, level: usize) -> String {
    let c = colour(enemy);
    let frame = if enemy == "nato" {
        NATO_FRAME
    } else {
        RUSSIA_FRAME
    };
    let mut out = format!(
        r#"<g fill="var(--halo)" fill-opacity=".75" stroke="{c}" stroke-width="2" stroke-linejoin="round">{frame}</g>"#
    );
    if level < 2 {
        let _ = write!(
            out,
            r#"<text y="5" font-size="14" font-weight="800" text-anchor="middle" fill="{c}" stroke-width="0">?</text>"#
        );
    }
    out
}

/// The star behind a unit in a contact: 12 points.
fn star() -> String {
    let mut d = String::new();
    for i in 0..24 {
        let a = std::f64::consts::PI * f64::from(i) / 12.0;
        let r = if i % 2 == 1 { 17.0 } else { 25.0 };
        let _ = write!(
            d,
            "{}{} {}",
            if i == 0 { "M" } else { "L" },
            fixed(r * a.sin(), 1),
            fixed(-r * a.cos(), 1)
        );
    }
    d.push('Z');
    d
}

impl App {
    /// Fills the parts of the page that never change.
    pub(crate) fn setup(&mut self) {
        let d = &self.d;
        let forces = ["nato", "russia"]
            .iter()
            .filter_map(|s| d.force(s))
            .filter(|f| !f.is_empty())
            .collect::<Vec<_>>()
            .join(" against the ");
        let whose = if d.view == "master" {
            "The whole picture, both sides".to_string()
        } else {
            format!(
                "What the {} commander sees",
                if d.view == "nato" { "NATO" } else { "Russian" }
            )
        };
        let how = if d.contact {
            format!(
                "Units move by the engine's placeholder stats, see each other by distance, line of sight and cover, and fight by the contact procedure's response windows and dice, seed {}.",
                d.seed.as_deref().unwrap_or("null")
            )
        } else {
            "Units move and cross water by the engine's placeholder stats; in this scenario they do not see or fight each other.".to_string()
        };
        let goal = d.control.as_ref().map_or(String::new(), |c| {
            format!(
                " {} holds every objective at the start; a unit standing on one, out of a fight, takes it for its side.",
                cap(side_name(&c.start))
            )
        });
        let about = format!(
            "{} the {} terrain map from {} to {}. {whose}. {how}{goal}",
            if forces.is_empty() {
                "On".to_string()
            } else {
                format!("{forces}, on")
            },
            d.map,
            stamp(d.start),
            stamp(d.end)
        );
        let key_sites = if d.control.is_some() {
            "Diamonds on the map are objectives, largest for primary and smallest for tertiary, filled in the colour of the side that holds them, with an orange ring while units of both sides stand on one. Rings are protected sites, never objectives. An arrow or a dashed band at the map's edge in a side's colour is one of its ways on or off the map."
        } else {
            "Diamonds on the map are objectives, largest and darkest for primary; rings are protected sites."
        };
        let credits = (!d.credits.is_empty()).then(|| format!("Map data: {}", d.credits.join(" ")));
        let dark = !d.light.is_empty();
        let lane = self.lane();
        let places = self.places();
        let sites = self.sites();
        let (start, end, contact, master, control) = (
            self.d.start,
            self.d.end,
            self.d.contact,
            self.d.view == "master",
            self.d.control.is_some(),
        );
        let name = self.d.name.clone();
        let (width_px, height_px) = (self.geo.width_px, self.geo.height_px);

        let ops = &mut self.ops;
        ops.text("name", &name);
        ops.text("about", &about);
        if contact {
            ops.remove("key-contact", "hidden");
        } else {
            ops.attr("key-contact", "hidden", "");
        }
        ops.text("key-sites", key_sites);
        if dark {
            ops.remove("key-light", "hidden");
        } else {
            ops.attr("key-light", "hidden", "");
        }
        // The shade that darkens the land at night covers the whole map.
        ops.attr("dark", "width", &num(width_px));
        ops.attr("dark", "height", &num(height_px));
        if let Some(credits) = credits {
            ops.text("credit", &credits);
            ops.remove("credit", "hidden");
        }
        ops.attr("time", "min", &num(start));
        ops.attr("time", "max", &num(end));
        ops.text("t0", &stamp(start));
        ops.text("t1", &stamp(end));
        ops.html("lane", &lane);
        // Whose picture: the whole record can be filtered to one side.
        if master {
            ops.remove("views", "hidden");
            ops.html(
                "views",
                r#"<button type="button" id="view-all" data-side="" aria-pressed="true">Both sides</button><button type="button" id="view-nato" data-side="nato" aria-pressed="false">NATO</button><button type="button" id="view-russia" data-side="russia" aria-pressed="false">Russia</button>"#,
            );
        }
        ops.html("places", &places);
        ops.html("sites", &sites);
        if control {
            ops.remove("score", "hidden");
            ops.class("aside", "scored", true);
        }
    }

    /// The time bar: twilight and night, the contacts, the weather, the
    /// log's entries and each objective taken.
    fn lane(&self) -> String {
        let d = &self.d;
        let span = (d.end - d.start).max(1.0);
        let pct = |t: f64| format!("{}%", fixed((t - d.start) / span * 100.0, 3));
        let mut out = String::new();
        for c in &d.light {
            let _ = write!(
                out,
                r#"<div class="dark {}" style="left:{};width:calc({} - {})" title="{}, {} to {}"></div>"#,
                esc(&c.kind),
                pct(c.from),
                pct(c.until),
                pct(c.from),
                esc(&cap(&c.kind)),
                stamp(c.from),
                stamp(c.until)
            );
        }
        for &(a, b) in &self.fights {
            let _ = write!(
                out,
                r#"<div class="fight" style="left:{};width:calc({} - {})"></div>"#,
                pct(a),
                pct(b),
                pct(a)
            );
        }
        for c in &d.conditions {
            let _ = write!(
                out,
                r#"<div class="wx" style="left:{};width:calc({} - {})" title="{}, {} to {}"></div>"#,
                pct(c.from),
                pct(c.until),
                pct(c.from),
                esc(&c.kind),
                stamp(c.from),
                stamp(c.until)
            );
        }
        for e in &d.events {
            if e.unit.as_deref().is_some_and(|u| !u.is_empty()) {
                let _ = write!(
                    out,
                    r#"<span class="tick {}" style="left:{}"></span>"#,
                    esc(&e.to),
                    pct(e.t)
                );
            }
        }
        if let Some(control) = &d.control {
            for &k in &self.takes {
                let c = &control.changes[k];
                let name = d
                    .sites
                    .iter()
                    .find(|s| s.obj == Some(c.i))
                    .map_or("", |s| s.name.as_str());
                let _ = write!(
                    out,
                    r#"<span class="take {}" style="left:{}" title="{} taken by {}, {}"></span>"#,
                    esc(&c.holder),
                    pct(c.t),
                    esc(name),
                    side_name(&c.holder),
                    stamp(c.t)
                );
            }
        }
        out
    }

    /// The towns' and villages' names.
    fn places(&self) -> String {
        let mut out = String::new();
        for (j, p) in self.d.places.iter().enumerate() {
            let Some((_, weight)) = place_style(&p.kind) else {
                continue;
            };
            let (x, y) = self.geo.px(p.x, p.y);
            let _ = write!(
                out,
                r##"<text id="pl{j}" x="{}" y="{}" font-weight="{weight}" fill="#3b3f30" text-anchor="middle">{}</text>"##,
                num(x),
                num(y),
                esc(&p.name)
            );
        }
        out
    }

    /// The objectives, as diamonds by tier with a ring for a contested
    /// one, and the protected sites, as rings.
    fn sites(&self) -> String {
        let mut out = String::new();
        for (j, s) in self.d.sites.iter().enumerate() {
            let shape = if s.tier == "protected" {
                r##"<circle r="4" fill="none" stroke="#6b6f5c" stroke-width="1.5"/>"##.to_string()
            } else {
                let r = match s.tier.as_str() {
                    "primary" => 8.0,
                    "secondary" => 6.0,
                    "tertiary" => 4.5,
                    _ => 6.0,
                };
                let fill = match s.tier.as_str() {
                    "primary" => "var(--sym)",
                    "secondary" => "#6b6f5c",
                    _ => "var(--halo)",
                };
                format!(
                    r#"<circle id="ring{j}" class="ring" r="{}" fill="none" stroke="var(--fight)" stroke-width="3" visibility="hidden"/><path id="obj{j}" class="obj" d="M0 {}L{} 0L0 {}L{} 0Z" fill="{fill}" stroke="var(--sym)" stroke-width="1.2"/>"#,
                    num(r + 5.0),
                    num(-r),
                    num(r),
                    num(r),
                    num(-r)
                )
            };
            let what = if s.tier == "protected" {
                "protected site".to_string()
            } else {
                format!("{} objective", esc(&s.tier))
            };
            let obj = s
                .obj
                .map_or(String::new(), |o| format!(r#" data-obj="{o}""#));
            let _ = write!(
                out,
                r#"<g class="site" id="site{j}"{obj}><title>{} ({}), {what}, {}</title>{shape}</g>"#,
                esc(&s.name),
                esc(&s.kind),
                esc(&s.grid)
            );
        }
        out
    }

    /// The ways on and off the map of the sides shown. A way is a place on
    /// the map's edge, drawn as an arrow pointing off the map, or a stretch
    /// of the edge, drawn as a dashed band.
    pub(crate) fn draw_ways(&mut self) {
        let geo = self.geo;
        let (width_m, height_m) = (self.d.frame.width_m, self.d.frame.height_m);
        let mut out = String::new();
        let mut shown = Vec::new();
        for (j, w) in self.d.ways.iter().enumerate() {
            if self.side.as_deref().is_some_and(|s| w.side != s) {
                continue;
            }
            let c = match w.side.as_str() {
                "nato" => "var(--nato)",
                "russia" => "var(--russia)",
                _ => "",
            };
            let (ax, ay) = geo.px(w.from.0, w.from.1);
            let (bx, by) = geo.px(w.to.0, w.to.1);
            let (mx, my) = ((w.from.0 + w.to.0) / 2.0, (w.from.1 + w.to.1) / 2.0);
            // The edge it lies on, and the way off the map from there. West
            // and east, the name reads inside the map; south and north,
            // along the edge outside it.
            let edges = [
                (mx, 180, "start", 16, 4),
                (width_m - mx, 0, "end", -16, 4),
                (my, 90, "middle", 0, 22),
                (height_m - my, -90, "middle", 0, -14),
            ];
            let (_, rot, anchor, lx, ly) = edges
                .into_iter()
                .reduce(|a, b| if b.0 < a.0 { b } else { a })
                .unwrap_or(edges[0]);
            let (cx, cy) = geo.px(mx, my);
            let mut mark = format!(
                r#"<path d="M-2 -8L10 0L-2 8Z" fill="{c}" stroke="var(--sym)" stroke-width="1.2" stroke-linejoin="round" transform="rotate({rot})"/>"#
            );
            let name = esc(&w.name);
            if ax != bx || ay != by {
                let _ = write!(
                    out,
                    r#"<line x1="{}" y1="{}" x2="{}" y2="{}" stroke="{c}" stroke-width="6" stroke-dasharray="12 7" stroke-opacity=".75" vector-effect="non-scaling-stroke"><title>{name}</title></line>"#,
                    fixed(ax, 1),
                    fixed(ay, 1),
                    fixed(bx, 1),
                    fixed(by, 1)
                );
                mark.clear();
            }
            let _ = write!(
                out,
                r#"<g class="way" id="way{j}"><title>{name}: a way on and off the map for {}</title>{mark}<text id="wayname{j}" x="{lx}" y="{ly}" font-size="12" font-weight="650" fill="var(--sym)" stroke-width="3.5" text-anchor="{anchor}">{name}</text></g>"#,
                side_name(&w.side)
            );
            shown.push((j, fixed(cx, 1), fixed(cy, 1)));
        }
        self.shown_ways = shown;
        self.ops.html("ways", &out);
    }

    /// Builds what the page shows of each unit on the side shown: its
    /// footprint, trail, the way ahead and its symbol on the map, its entry
    /// in the units list, and the log lines the side may see.
    pub(crate) fn build(&mut self) {
        self.ops.forget();
        let geo = self.geo;
        let star = star();
        let (mut trails, mut marks, mut list) = (String::new(), String::new(), String::new());
        for (i, u) in self.d.units.iter().enumerate() {
            let shown = self.side.as_deref().is_none_or(|s| u.side == s);
            self.parts[i] = shown.then(Part::default);
            if !shown {
                continue;
            }
            let c = colour(&u.side);
            let r = u.footprint_m / 2.0 / geo.mpp;
            let _ = write!(
                trails,
                r#"<g><circle id="u{i}-fp" class="fp" r="{}" fill="{c}" fill-opacity=".12" stroke="{c}" stroke-opacity=".5" stroke-width="1" vector-effect="non-scaling-stroke"/><polyline id="u{i}-ahead" class="ahead" fill="none" stroke="{c}" stroke-width="2" stroke-dasharray="5 5" stroke-opacity=".8" vector-effect="non-scaling-stroke"/><polyline id="u{i}-done" class="done" fill="none" stroke="{c}" stroke-width="3" stroke-linejoin="round" stroke-linecap="round" vector-effect="non-scaling-stroke"/></g>"#,
                num(r)
            );
            let symbol = symbol(u);
            let id = esc(&u.id);
            let _ = write!(
                marks,
                r#"<g id="u{i}-mk" class="mk"><path id="u{i}-burst" class="burst" d="{star}" fill="var(--fight)" stroke="var(--sym)" stroke-width="1" stroke-linejoin="round" visibility="hidden"/><circle id="u{i}-sel" class="sel" r="21" fill="var(--now)" stroke="var(--sym)" stroke-width="1.2" visibility="hidden"/>{symbol}<text x="19" y="5" font-size="13" font-weight="700" fill="var(--sym)" stroke-width="3.5">{id}</text></g>"#
            );
            let pressed = self.selected.as_deref() == Some(u.id.as_str());
            let _ = write!(
                list,
                r#"<li><button type="button" id="ub{i}" data-unit="{i}" aria-pressed="{pressed}"><svg viewBox="-17 -16 34 34" aria-hidden="true">{symbol}</svg><span><b>{id}</b> {}</span><small id="u{i}-st"></small></button></li>"#,
                esc(&u.name)
            );
        }
        if list.is_empty() {
            list = r#"<li class="empty">No units on this side.</li>"#.to_string();
        }

        self.shown_events.clear();
        let mut log = String::new();
        for (i, e) in self.d.events.iter().enumerate() {
            let shown = self
                .side
                .as_deref()
                .is_none_or(|s| e.to == "public" || e.to == s);
            if !shown {
                continue;
            }
            self.shown_events.push(i);
            let mine = e
                .unit
                .as_deref()
                .is_some_and(|u| !u.is_empty() && self.selected.as_deref() == Some(u));
            let to = esc(&e.to);
            let _ = write!(
                log,
                r#"<li id="ev{i}" data-i="{i}" class="{}"><button type="button" class="{to}"><time>{}</time><span><span class="who" title="{to}"></span>{}</span></button></li>"#,
                if mine { "mine" } else { "" },
                esc(undated(&e.time)),
                esc(&e.text)
            );
        }
        self.ops.html("trails", &trails);
        self.ops.html("marks", &marks);
        self.ops.html("unitlist", &list);
        self.ops.html("log", &log);
        self.last_current = -2;
    }

    /// The play button, as play or pause.
    pub(crate) fn icon(&mut self) {
        let playing = self.is_playing();
        self.ops.html("play", if playing { PAUSE } else { PLAY });
        self.ops
            .attr("play", "aria-label", if playing { "Pause" } else { "Play" });
    }
}
