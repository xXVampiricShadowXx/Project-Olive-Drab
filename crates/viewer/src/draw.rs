// SPDX-License-Identifier: AGPL-3.0-or-later
//! Drawing a moment: where each unit is and what it is doing, who holds
//! the objectives, each side's reports, who sees whom, the contacts, the
//! scale, the clock and the log.

use std::fmt::Write;

use crate::app::App;
use crate::page::{colour, ghost, place_style};
use crate::text::{cap, clock, esc, fixed, num, round, stamp, width};

/// What a report's level reads as, once aged.
const AGED: [&str; 4] = ["too old to trust", "suspected", "reported", "confirmed"];
/// A report fades as it ages.
const FADE: [&str; 4] = ["0.35", "0.55", "0.8", "1"];
/// The scale bar's lengths, in metres.
const NICE: [f64; 9] = [
    50.0, 100.0, 200.0, 250.0, 500.0, 1000.0, 2000.0, 2500.0, 5000.0,
];
const TIERS: [&str; 3] = ["primary", "secondary", "tertiary"];

/// A unit standing still, by its posture; a paused move reads as halted.
fn still(posture: &str) -> Option<&'static str> {
    match posture {
        "holding" => Some("Holding"),
        "probing" => Some("Probing"),
        "attacking" => Some("Attacking"),
        "withdrawing" => Some("Withdrawing"),
        "reorganizing" => Some("Reorganizing"),
        "observing" => Some("Observing"),
        _ => None,
    }
}

/// A sighting's line: solid when confirmed, dashed when reported, dotted
/// when suspected.
fn dash(sight: &str) -> &'static str {
    match sight {
        "reported" => r#" stroke-dasharray="8 5""#,
        "suspected" => r#" stroke-dasharray="1.5 5""#,
        _ => "",
    }
}

impl App {
    /// Draws the moment shown.
    pub(crate) fn draw(&mut self) {
        self.set_view();
        let kk = self.k();
        let geo = self.geo;
        let t = self.t;

        // Names and marks stay the same size on screen.
        for (j, p) in self.d.places.iter().enumerate() {
            if let Some((size, _)) = place_style(&p.kind) {
                let id = format!("pl{j}");
                self.ops.attr(&id, "font-size", &num(size * kk));
                self.ops.attr(&id, "stroke-width", &num(3.5 * kk));
            }
        }
        for (j, s) in self.d.sites.iter().enumerate() {
            let (x, y) = geo.px(s.x, s.y);
            let at = format!("translate({} {}) scale({})", num(x), num(y), num(kk));
            self.ops.attr(&format!("site{j}"), "transform", &at);
        }
        // A way's name shows once the map is drawn at 14 m to a screen
        // pixel or closer: on a phone's whole map they would cover the
        // town.
        let named = kk * geo.mpp <= 14.0;
        for (j, x, y) in &self.shown_ways {
            let at = format!("translate({x} {y}) scale({})", num(kk));
            self.ops.attr(&format!("way{j}"), "transform", &at);
            let shown = if named { "visible" } else { "hidden" };
            self.ops.attr(&format!("wayname{j}"), "visibility", shown);
        }
        if self.d.control.is_some() {
            for &j in &self.objectives {
                let Some(obj) = self.d.sites[j].obj else {
                    continue;
                };
                let (holder, contested) = self.hold_at(obj, t);
                let fill = match holder {
                    "nato" => "var(--nato)",
                    "russia" => "var(--russia)",
                    _ => "",
                };
                self.ops.attr(&format!("obj{j}"), "fill", fill);
                let ring = if contested { "visible" } else { "hidden" };
                self.ops.attr(&format!("ring{j}"), "visibility", ring);
            }
        }
        self.draw_score();
        self.draw_units(kk);
        self.draw_reports(kk);
        self.draw_sight(kk);
        self.draw_contacts(kk);

        let m = 110.0 * kk * geo.mpp;
        let nice = NICE.into_iter().rfind(|n| *n <= m).unwrap_or(50.0);
        let line = format!("{}px", fixed(nice / geo.mpp / kk, 0));
        self.ops.style("scaleline", "width", &line);
        let label = if nice >= 1000.0 {
            format!("{} km", num(nice / 1000.0))
        } else {
            format!("{} m", num(nice))
        };
        self.ops.text("scalelabel", &label);
        self.ops.text("clock", &stamp(t));
        self.ops.value("time", &num(round(t)));
        // The land darkens in twilight, and more at night.
        let dark = self
            .d
            .light
            .iter()
            .find(|c| c.from <= t && t < c.until)
            .map_or("0", |c| if c.kind == "night" { "0.4" } else { "0.2" });
        self.ops.attr("dark", "opacity", dark);

        // The log: lines still to come are faint, and the latest is marked
        // and kept in view.
        let current = self
            .d
            .events
            .iter()
            .rposition(|e| e.t <= t)
            .map_or(-1, |i| i as i64);
        if current != self.last_current {
            self.last_current = current;
            for &i in &self.shown_events {
                let id = format!("ev{i}");
                self.ops.class(&id, "later", self.d.events[i].t > t);
                self.ops.class(&id, "current", i as i64 == current);
            }
            if current >= 0
                && let Ok(i) = usize::try_from(current)
                && self.shown_events.binary_search(&i).is_ok()
            {
                self.ops.keep(&format!("ev{i}"));
            }
        }
    }

    /// The objectives panel: who holds how many of each tier at the moment
    /// shown, and the result at the end.
    fn draw_score(&mut self) {
        let Some(control) = &self.d.control else {
            return;
        };
        let t = self.t;
        let mut tally = String::new();
        for tier in TIERS {
            let (mut nato, mut russia, mut contested, mut total) = (0, 0, 0, 0);
            for &j in &self.objectives {
                let site = &self.d.sites[j];
                let Some(obj) = site.obj.filter(|_| site.tier == tier) else {
                    continue;
                };
                let (holder, fought) = self.hold_at(obj, t);
                total += 1;
                match holder {
                    "nato" => nato += 1,
                    "russia" => russia += 1,
                    _ => {}
                }
                if fought {
                    contested += 1;
                }
            }
            if total == 0 {
                continue;
            }
            let share = |n: i32| fixed(f64::from(n) / f64::from(total) * 100.0, 1);
            let _ = write!(
                tally,
                r#"<span class="tname">{} <small>{total}</small></span><span class="tbar" role="img" aria-label="NATO {nato}, Russia {russia}"><i class="nato" style="width:{}%"></i><i class="russia" style="width:{}%"></i></span><span class="tnum"><b class="nato">{nato}</b> NATO, <b class="russia">{russia}</b> Russia{}</span>"#,
                cap(tier),
                share(nato),
                share(russia),
                if contested > 0 {
                    format!(", <em>{contested} contested</em>")
                } else {
                    String::new()
                }
            );
        }
        let end = control
            .result
            .as_ref()
            .filter(|r| t >= self.d.end && !r.is_empty());
        let result = match end {
            Some(result) => {
                let mut html = esc(result);
                if let Some(secondary) = control.secondary.as_ref().filter(|s| !s.is_empty()) {
                    let _ = write!(html, "<small>{}</small>", esc(secondary));
                }
                html
            }
            None => "A side that holds every primary objective at the end, none of them contested, wins the day.".to_string(),
        };
        let fin = end.is_some();
        self.ops.html("tally", &tally);
        self.ops.html("result", &result);
        self.ops.class("result", "final", fin);
    }

    /// Each unit shown: where it is, its trail and the way ahead, whether
    /// it is followed or in a contact, and what it is doing.
    fn draw_units(&mut self, kk: f64) {
        let geo = self.geo;
        let t = self.t;
        let frame = &self.d.frame;
        for i in 0..self.d.units.len() {
            if self.parts[i].is_none() {
                continue;
            }
            let u = &self.d.units[i];
            let track = &self.tracks[i];
            let (x, y, reached) = track.at(t);
            let (sx, sy) = geo.px(x, y);
            let state = self.state_at(&u.id, t).map(|s| &self.d.states[s]);
            let leg = track.leg_at(u, t);
            let before = u.arrives.as_ref().is_some_and(|a| t < a.t);
            let gone = u.left.as_ref().is_some_and(|l| t >= l.t);
            let shown = if before || gone { "hidden" } else { "visible" };
            let mark = format!("u{i}-mk");
            self.ops.attr(&mark, "visibility", shown);
            self.ops.attr(&format!("u{i}-fp"), "visibility", shown);
            let at = format!(
                "translate({} {}) scale({})",
                fixed(sx, 2),
                fixed(sy, 2),
                num(kk)
            );
            self.ops.attr(&mark, "transform", &at);
            let selected = self.selected.as_deref() == Some(u.id.as_str());
            self.ops.attr(
                &format!("u{i}-sel"),
                "visibility",
                if selected { "visible" } else { "hidden" },
            );
            let fighting = state.is_some_and(|s| s.contact.is_some());
            self.ops.attr(
                &format!("u{i}-burst"),
                "visibility",
                if fighting { "visible" } else { "hidden" },
            );
            self.ops.attr(&format!("u{i}-fp"), "cx", &num(sx));
            self.ops.attr(&format!("u{i}-fp"), "cy", &num(sy));

            // Where it has been: its track to the last point it reached,
            // then on to where it is.
            let Some(part) = self.parts[i].as_mut() else {
                continue;
            };
            if part.reached != Some(reached) {
                part.reached = Some(reached);
                part.trail = (0..=reached)
                    .map(|j| {
                        let (a, b) = geo.px(track.x[j], track.y[j]);
                        format!("{},{}", fixed(a, 1), fixed(b, 1))
                    })
                    .collect::<Vec<_>>()
                    .join(" ");
            }
            let done = format!("{} {},{}", part.trail, fixed(sx, 1), fixed(sy, 1));
            self.ops.attr(&format!("u{i}-done"), "points", &done);
            // Where its order takes it next.
            let ahead = leg.map_or(String::new(), |l| {
                let rest: Vec<String> = u.legs[l]
                    .plan()
                    .iter()
                    .filter(|q| q[0] > t)
                    .map(|q| {
                        let (a, b) = geo.px(q[1], q[2]);
                        format!("{},{}", fixed(a, 1), fixed(b, 1))
                    })
                    .collect();
                format!("{},{} {}", fixed(sx, 1), fixed(sy, 1), rest.join(" "))
            });
            self.ops.attr(&format!("u{i}-ahead"), "points", &ahead);

            let here = frame.grid(x, y);
            let mut text = match leg {
                Some(l) => {
                    let plan = u.legs[l].plan();
                    let last = plan[plan.len() - 1];
                    let verb = if state.is_some_and(|s| s.posture == "withdrawing") {
                        "Falling back"
                    } else {
                        "Moving"
                    };
                    format!(
                        "{verb} to {}, due {}. Now {here}",
                        frame.grid(last[1], last[2]),
                        clock(last[0].ceil())
                    )
                }
                None => {
                    let still = state
                        .filter(|_| self.d.contact)
                        .and_then(|s| still(&s.posture));
                    let what = still.unwrap_or(if u.legs.iter().any(|l| l.start <= t) {
                        "Halted"
                    } else {
                        "Waiting"
                    });
                    format!("{what} at {here}")
                }
            };
            if self.d.contact
                && let Some(s) = state
            {
                let _ = write!(
                    text,
                    ". {}, {}, {}",
                    cap(&s.strength),
                    s.readiness,
                    s.preparation
                );
                if let Some(c) = s.contact {
                    let _ = write!(text, "; in contact {}", num(c));
                }
            }
            if let Some(a) = u.arrives.as_ref().filter(|_| before) {
                text = format!("Comes onto the map at {}", clock(a.t));
                if let Some(way) = a.way.as_ref().filter(|w| !w.is_empty()) {
                    let _ = write!(text, " by {way}");
                }
            }
            if let Some(l) = u.left.as_ref().filter(|_| gone) {
                text = format!("Left the map by {} at {}", l.way, clock(l.t));
            }
            self.ops.text(&format!("u{i}-st"), &text);
        }
    }

    /// One side's picture of the enemy: a report's square, as wide as the
    /// report is precise, and the enemy's frame where it puts the unit,
    /// with its label and how sure it is now.
    fn draw_reports(&mut self, kk: f64) {
        let geo = self.geo;
        let t = self.t;
        let viewer = self.viewer().map(str::to_string);
        let side = viewer.as_deref().and_then(|v| {
            let pictures = self.d.pictures.iter().position(|(s, _)| s == v)?;
            let by_label = self.reports_of.iter().position(|(s, _)| s == v)?;
            Some((pictures, by_label))
        });
        let Some((pictures, by_label)) = side else {
            self.ops.html("reports", "");
            return;
        };
        let enemy = if viewer.as_deref() == Some("nato") {
            "russia"
        } else {
            "nato"
        };
        let c = colour(enemy);
        let reports = &self.d.pictures[pictures].1;

        struct Item<'a> {
            name: &'a str,
            r: usize,
            level: usize,
            now: String,
            cx: f64,
            cy: f64,
            sx: f64,
            sy: f64,
            dy: f64,
        }
        let mut items = Vec::new();
        for (name, history) in &self.reports_of[by_label].1 {
            let n = history.partition_point(|&h| reports[h].t <= t);
            let Some(n) = n.checked_sub(1) else {
                continue;
            };
            let r = &reports[history[n]];
            let level = r.level_at(t).min(3);
            let now = format!(
                "{}{}{}",
                AGED[level],
                if r.moving { ", moving" } else { "" },
                if r.in_view { "" } else { ", out of view" }
            );
            let (cx, cy) = geo.px(r.x, r.y);
            items.push(Item {
                name,
                r: history[n],
                level,
                now,
                cx,
                cy,
                sx: cx / kk,
                sy: cy / kk,
                dy: 0.0,
            });
        }
        // Each label sits left of its report; one that would cover another
        // label or report moves down or up, with a line back to it.
        let mut taken: Vec<[f64; 4]> = items
            .iter()
            .map(|o| [o.sx - 15.0, o.sx + 15.0, o.sy - 15.0, o.sy + 15.0])
            .collect();
        items.sort_by(|a, b| a.sy.partial_cmp(&b.sy).unwrap_or(std::cmp::Ordering::Equal));
        for o in &mut items {
            let (sy, right) = (o.sy, o.sx - 19.0);
            let left = right - (width(o.name) as f64 * 8.0).max(width(&o.now) as f64 * 6.5);
            let free = |dy: f64| {
                !taken.iter().any(|q| {
                    left < q[1] && q[0] < right && sy + dy - 13.0 < q[3] && q[2] < sy + dy + 19.0
                })
            };
            o.dy = [0.0, 34.0, -34.0, 68.0, -68.0, 102.0, -102.0]
                .into_iter()
                .find(|dy| free(*dy))
                .unwrap_or(0.0);
            taken.push([left, right, sy + o.dy - 13.0, sy + o.dy + 19.0]);
        }
        let mut out = String::new();
        for o in &items {
            let r = &reports[o.r];
            let half = r.sq / 2.0;
            let w = fixed(r.sq / geo.mpp, 1);
            let (x0, y0) = geo.px(r.x - half, r.y + half);
            let lead = if o.dy == 0.0 {
                String::new()
            } else {
                format!(
                    r#"<line x1="-13" y1="0" x2="-18" y2="{}" stroke="var(--sym)" stroke-width="1.2"/>"#,
                    num(if o.dy > 0.0 { o.dy - 12.0 } else { o.dy + 18.0 })
                )
            };
            let _ = write!(
                out,
                r#"<g opacity="{}"><title>{}: {} at {}, {}; now {}</title><rect x="{}" y="{}" width="{w}" height="{w}" fill="{c}" fill-opacity=".08" stroke="{c}" stroke-width="1.6" vector-effect="non-scaling-stroke"{}/><g transform="translate({} {}) scale({})">{}{lead}<text x="-19" y="{}" font-size="13" font-weight="700" fill="var(--sym)" stroke-width="3.5" text-anchor="end">{}</text><text x="-19" y="{}" font-size="12" fill="var(--sym)" stroke-width="3.5" text-anchor="end">{}</text></g></g>"#,
                FADE[o.level],
                esc(o.name),
                esc(&r.sight),
                esc(&r.grid),
                esc(&stamp(r.reported)),
                esc(&o.now),
                fixed(x0, 1),
                fixed(y0, 1),
                if r.in_view {
                    ""
                } else {
                    r#" stroke-dasharray="7 5""#
                },
                fixed(o.cx, 1),
                fixed(o.cy, 1),
                num(kk),
                ghost(enemy, o.level),
                num(o.dy),
                esc(o.name),
                num(o.dy + 15.0),
                esc(&o.now)
            );
        }
        self.ops.html("reports", &out);
    }

    /// With both sides shown, a line from each unit to every enemy unit it
    /// sees, in the watcher's colour.
    fn draw_sight(&mut self, kk: f64) {
        if self.viewer().is_some() || self.d.sight.is_empty() {
            self.ops.html("sightlines", "");
            return;
        }
        let geo = self.geo;
        let t = self.t;
        let mut out = String::new();
        for s in &self.d.sight {
            if s.from > t || s.until.is_some_and(|u| u <= t) {
                continue;
            }
            let (Some(&w), Some(&u)) = (
                self.unit_by_id.get(&s.watcher),
                self.unit_by_id.get(&s.target),
            ) else {
                continue;
            };
            let (wx, wy, _) = self.tracks[w].at(t);
            let (ux, uy, _) = self.tracks[u].at(t);
            let (ax, ay) = geo.px(wx, wy);
            let (bx, by) = geo.px(ux, uy);
            // Two units that see each other show two lines, side by side.
            let len = match (bx - ax).hypot(by - ay) {
                l if l > 0.0 => l,
                _ => 1.0,
            };
            let (ox, oy) = (-(by - ay) / len * 2.5 * kk, (bx - ax) / len * 2.5 * kk);
            let _ = write!(
                out,
                r#"<line x1="{}" y1="{}" x2="{}" y2="{}" stroke="{}" stroke-width="1.8" stroke-linecap="round" vector-effect="non-scaling-stroke"{}><title>{} sees {}: {}</title></line>"#,
                fixed(ax + ox, 1),
                fixed(ay + oy, 1),
                fixed(bx + ox, 1),
                fixed(by + oy, 1),
                colour(&self.d.units[w].side),
                dash(&s.sight),
                esc(&s.watcher),
                esc(&s.target),
                esc(&s.sight)
            );
        }
        self.ops.html("sightlines", &out);
    }

    /// With both sides shown, each open contact's number, between its
    /// units when they stand apart on screen and above them when they are
    /// close together.
    fn draw_contacts(&mut self, kk: f64) {
        if self.viewer().is_some() || self.d.contacts.is_empty() {
            self.ops.html("contacts", "");
            return;
        }
        let geo = self.geo;
        let t = self.t;
        let mut out = String::new();
        for c in &self.d.contacts {
            if c.from > t || c.until.is_some_and(|u| u <= t) {
                continue;
            }
            let mut here = Vec::new();
            for id in &c.units {
                let (Some(&u), Some(s)) = (self.unit_by_id.get(id), self.state_at(id, t)) else {
                    continue;
                };
                if self.d.states[s].contact == Some(c.id) {
                    let (x, y, _) = self.tracks[u].at(t);
                    here.push(geo.px(x, y));
                }
            }
            if here.is_empty() {
                here.push(geo.px(c.x, c.y));
            }
            let n = here.len() as f64;
            let x = here.iter().map(|p| p.0).sum::<f64>() / n;
            let y = here.iter().map(|p| p.1).sum::<f64>() / n;
            let spread = here
                .iter()
                .map(|p| (p.0 - x).hypot(p.1 - y))
                .fold(f64::NEG_INFINITY, f64::max);
            let apart = spread / kk > 60.0;
            let _ = write!(
                out,
                r#"<text x="{}" y="{}" font-size="{}" font-weight="750" fill="var(--sym)" stroke-width="{}" text-anchor="middle">Contact {}</text>"#,
                fixed(x, 1),
                fixed(y - if apart { 0.0 } else { 34.0 } * kk, 1),
                fixed(14.0 * kk, 2),
                fixed(4.0 * kk, 2),
                esc(&num(c.id))
            );
        }
        self.ops.html("contacts", &out);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::level;

    #[test]
    fn levels_read_as_the_page_says_them() {
        assert_eq!(AGED[level("confirmed")], "confirmed");
        assert_eq!(AGED[level("none")], "too old to trust");
        assert_eq!(still("holding"), Some("Holding"));
        assert_eq!(still("observing"), Some("Observing"));
        assert_eq!(still("reorganizing"), Some("Reorganizing"));
        assert_eq!(still("moving"), None);
        assert_eq!(dash("confirmed"), "");
    }
}
