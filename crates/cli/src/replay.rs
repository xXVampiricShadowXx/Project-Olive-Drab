// SPDX-License-Identifier: AGPL-3.0-or-later
//! The replay: a run on a terrain map as one web page that plays it back
//! on the map.
//!
//! The page is a single file with everything in it, so it opens from a
//! folder with no server and no network. Its map is the `land` drawing of
//! the terrain package's `preview.svg`, which `olive-drab-mapgen` draws
//! at 5 m to a pixel; the units, their tracks and the log come from the
//! run. The template is `replay.html`, beside this file. The page plays
//! the run with the replay viewer, crates/viewer, which `build.rs` builds
//! for WebAssembly and the page carries in base64.

use std::path::Path;

use olive_drab_sim::clock::Time;
use olive_drab_sim::field::World;
use olive_drab_sim::field::control::HOLDS_AT_START;
use olive_drab_sim::field::light::Light;
use olive_drab_sim::field::log::{Event, outcome_text};
use olive_drab_sim::field::picture::Sighting;
use olive_drab_sim::field::world::Unit;
use olive_drab_sim::judgment::{Judgment, Sight};
use olive_drab_sim::units::Side;
use olive_drab_terrain::{DM_PER_M, Point};
use serde_json::{Value, json};

use crate::Failure;

const TEMPLATE: &str = include_str!("replay.html");
/// The replay viewer, built for WebAssembly by `build.rs`.
const VIEWER: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/viewer.wasm"));
/// Metres to a pixel of the map when there is no map picture.
const PLAIN_M_PER_PX: f64 = 5.0;

/// Writes the replay of a run, from its start to the world's clock: the
/// run's end, or now for a world still running. With a side, it holds
/// only what that side's commander may see: their own units and their
/// own view of the log.
pub fn write(world: &World, side: Option<Side>, path: &Path) -> Result<(), Failure> {
    let page = page(world, side)?;
    std::fs::write(path, page)
        .map_err(|e| Failure::Other(format!("could not write {}: {e}", path.display())))
}

/// The replay page's HTML.
pub fn page(world: &World, side: Option<Side>) -> Result<String, Failure> {
    let preview = world.scenario().terrain_dir.join("preview.svg");
    let land = std::fs::read_to_string(&preview)
        .ok()
        .and_then(|svg| land_group(&svg));
    let (land, px) = match land {
        Some((group, width_px)) => (group, Some(width_px)),
        // With no map picture, plain ground the size of the map.
        None => {
            let frame = world.scenario().terrain.frame();
            let ground = format!(
                r#"<rect width="{}" height="{}" fill="var(--panel)"/>"#,
                f64::from(frame.width_m) / PLAIN_M_PER_PX,
                f64::from(frame.height_m) / PLAIN_M_PER_PX
            );
            (ground, None)
        }
    };
    let data = data(world, side, px);
    // Inside a script element, "</" must not appear as it is.
    let data = serde_json::to_string(&data)
        .map_err(|e| Failure::Other(e.to_string()))?
        .replace("</", "<\\/");
    let title = format!("{} replay", world.name());
    Ok(TEMPLATE
        .replace("{{VIEWER}}", &base64(VIEWER))
        .replace("{{TITLE}}", &escape(&title))
        .replace("{{LAND}}", &land)
        .replace("{{DATA}}", &data))
}

/// Bytes as base64 text, with padding.
fn base64(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = |i: usize| u32::from(chunk.get(i).copied().unwrap_or(0));
        let n = (b(0) << 16) | (b(1) << 8) | b(2);
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(char::from(DIGITS[(n >> (18 - 6 * i) & 63) as usize]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// The `land` group of a map preview, and its width in pixels.
fn land_group(svg: &str) -> Option<(String, f64)> {
    let start = svg.find(r#"<g id="land">"#)?;
    let end = start + svg[start..].find("</g></defs>")? + "</g>".len();
    let group = &svg[start..end];
    let image = &group[group.find("<image ")?..];
    let width = image
        .split_once(r#"width=""#)?
        .1
        .split_once('"')?
        .0
        .parse()
        .ok()?;
    Some((group.to_string(), width))
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Metres east and north of the map's south-west corner, to the
/// decimetre.
fn metres(p: Point) -> [f64; 2] {
    let d = f64::from(DM_PER_M);
    [f64::from(p[0]) / d, f64::from(p[1]) / d]
}

fn tenths(x: f64) -> f64 {
    (x * 10.0).round() / 10.0
}

fn data(world: &World, side: Option<Side>, width_px: Option<f64>) -> Value {
    let scenario = world.scenario();
    let terrain = &scenario.terrain;
    let frame = *terrain.frame();
    let shown = |s: Side| side.is_none_or(|v| v == s);
    // The replay ends at the world's clock: the scenario's end, earlier
    // for a day that ended because a side could no longer field a force,
    // or now for a world still running.
    let end = world.now();

    let units: Vec<Value> = world
        .units()
        .filter(|u| shown(u.side))
        .map(|u| unit(world, u))
        .collect();
    let events: Vec<Value> = world
        .view(side)
        .iter()
        .map(|e| {
            json!({
                "t": e.at.seconds(),
                "time": e.time,
                "to": e.to.label(),
                "text": e.text,
                "unit": e.event.unit(),
            })
        })
        .collect();
    // The map's sites: its objectives, each with its place in the
    // control record, then its protected sites.
    let control = world.control();
    let mut sites: Vec<Value> = control
        .objectives
        .iter()
        .enumerate()
        .map(|(i, o)| {
            let [x, y] = metres(o.at);
            json!({
                "name": o.name,
                "kind": o.kind,
                "tier": o.tier,
                "ref": world.grid(o.at),
                "x": tenths(x),
                "y": tenths(y),
                "obj": i,
            })
        })
        .collect();
    sites.extend(control.protected.iter().map(|p| {
        let [x, y] = metres(p.at);
        json!({
            "name": p.name,
            "kind": p.kind,
            "tier": "protected",
            "ref": world.grid(p.at),
            "x": tenths(x),
            "y": tenths(y),
        })
    }));
    // Who holds the objectives, as the day goes: public, as control
    // changes are in the rules. The result comes from the log.
    let control_data = world.objectives_in_play().then(|| {
        let changes: Vec<Value> = control
            .changes
            .iter()
            .map(|c| {
                json!({
                    "t": c.at.seconds(),
                    "i": c.objective,
                    "holder": c.hold.holder.label().to_lowercase(),
                    "contested": c.hold.contested,
                })
            })
            .collect();
        let text = |wanted: fn(&Event) -> bool| {
            world
                .events()
                .iter()
                .rev()
                .find(|e| wanted(&e.event))
                .map(|e| e.text.clone())
        };
        let result = control
            .result
            .as_ref()
            .map(|r| outcome_text(r.outcome, r.unable, &r.tally, r.decided_by));
        json!({
            "start": HOLDS_AT_START.label().to_lowercase(),
            "changes": changes,
            "result": result,
            "secondary": text(|e| matches!(e, Event::SecondaryConditions { .. })),
        })
    });
    // Each side's ways on and off the map.
    let ways: Vec<Value> = scenario
        .ways
        .iter()
        .filter(|(s, _)| shown(**s))
        .flat_map(|(s, list)| {
            list.iter().map(move |w| {
                let ([x0, y0], [x1, y1]) = (metres(w.from), metres(w.to));
                json!({
                    "side": s.label().to_lowercase(),
                    "name": w.name,
                    "from": [tenths(x0), tenths(y0)],
                    "to": [tenths(x1), tenths(y1)],
                })
            })
        })
        .collect();
    let places: Vec<Value> = terrain
        .features
        .places
        .iter()
        .filter(|p| frame.contains(p.at))
        .map(|p| {
            let [x, y] = metres(p.at);
            json!({ "name": p.name, "kind": p.kind, "x": tenths(x), "y": tenths(y) })
        })
        .collect();
    let conditions: Vec<Value> = scenario
        .conditions
        .iter()
        .filter(|c| c.until > scenario.start && c.from < scenario.end)
        .map(|c| {
            json!({
                "kind": c.kind.label(),
                "from": c.from.max(scenario.start).seconds(),
                "until": c.until.min(scenario.end).seconds(),
            })
        })
        .collect();
    // Twilight and night, each from when it falls until the next change
    // of the light, or the end.
    let light: Vec<Value> = scenario
        .light
        .iter()
        .enumerate()
        .filter(|(_, c)| c.light != Light::Day && c.at < end)
        .map(|(i, c)| {
            let until = scenario.light.get(i + 1).map_or(end, |n| n.at.min(end));
            json!({
                "kind": c.light.label(),
                "from": c.at.seconds(),
                "until": until.seconds(),
            })
        })
        .collect();
    let sides: serde_json::Map<String, Value> = scenario
        .sides
        .iter()
        .filter(|(s, _)| shown(**s))
        .map(|(s, name)| (s.label().to_lowercase(), json!(name)))
        .collect();

    // Sight and contact. Who saw whom, and the contacts, are the master
    // record's; each side's picture of the enemy is its own.
    let point = |p: Point| {
        let [x, y] = metres(p);
        (tenths(x), tenths(y))
    };
    let sight: Vec<Value> = if side.is_none() {
        world
            .sight_spans()
            .iter()
            .map(|s| {
                json!({
                    "w": s.watcher,
                    "u": s.target,
                    "sight": s.sight.label(),
                    "from": s.from.seconds(),
                    "until": s.until.map(|u| u.seconds()),
                })
            })
            .collect()
    } else {
        Vec::new()
    };
    let contacts: Vec<Value> = if side.is_none() {
        world
            .contacts()
            .map(|c| {
                let (x, y) = point(c.at);
                json!({
                    "id": c.id,
                    "from": c.opened_at.seconds(),
                    "until": c.ended_at.map(|t| t.seconds()),
                    "units": c.units,
                    "x": x,
                    "y": y,
                })
            })
            .collect()
    } else {
        Vec::new()
    };
    // Each entry of a side's picture holds until the next one for the same
    // enemy, and loses confidence as it ages by the engine's rule (J2).
    let judgment = scenario.contact.as_ref().map(|r| &r.judgment);
    let pictures: serde_json::Map<String, Value> = Side::BOTH
        .into_iter()
        .filter(|s| shown(*s))
        .map(|s| {
            let entries = &world.picture(s).history;
            let history: Vec<Value> = entries
                .iter()
                .enumerate()
                .map(|(i, (t, r))| {
                    let (x, y) = point(r.at);
                    let until = entries[i + 1..]
                        .iter()
                        .find(|(_, next)| next.label == r.label)
                        .map_or(end, |(t, _)| *t);
                    json!({
                        "t": t.seconds(),
                        "label": r.label,
                        "x": x,
                        "y": y,
                        "sq": r.square_m,
                        "grid": r.grid,
                        "sight": r.sight.label(),
                        "reported": r.reported_at.seconds(),
                        "moving": r.moving,
                        "in_view": r.in_view,
                        "aged": aging(judgment, r, *t, until),
                    })
                })
                .collect();
            (s.label().to_lowercase(), json!(history))
        })
        .collect();
    let states: Vec<Value> = world
        .states()
        .iter()
        .filter(|c| world.unit(&c.unit).is_some_and(|u| shown(u.side)))
        .map(|c| {
            json!({
                "t": c.at.seconds(),
                "unit": c.unit,
                "strength": c.strength.label(),
                "readiness": c.readiness.label(),
                "preparation": c.preparation.label(),
                "posture": c.posture.label(),
                "contact": c.contact,
            })
        })
        .collect();

    json!({
        "name": world.name(),
        "map": terrain.manifest.name,
        "view": side.map_or("master".to_string(), |s| s.label().to_lowercase()),
        "start": scenario.start.seconds(),
        "end": end.seconds(),
        "frame": grid_frame(world, width_px),
        "sides": sides,
        "units": units,
        "events": events,
        "sites": sites,
        "control": control_data,
        "ways": ways,
        "places": places,
        "conditions": conditions,
        "light": light,
        "credits": credits(&terrain.manifest.sources),
        "contact": world.has_contact(),
        "seed": world.has_contact().then(|| world.seed()),
        "sight": sight,
        "contacts": contacts,
        "pictures": pictures,
        "states": states,
    })
}

/// How sure a report is as it ages, by the engine's rule (J2), from `from`
/// until `until`: the level at `from`, then each moment it changes, as
/// `[seconds, level]`. The rule counts whole minutes since the report, so
/// the level can change only on those. With no contact rules, a report
/// never ages.
fn aging(judgment: Option<&Judgment>, r: &Sighting, from: Time, until: Time) -> Vec<Value> {
    let at =
        |t: Time| judgment.map_or(r.sight, |j| j.aged(r.sight, t.minutes_since(r.reported_at)));
    let mut level = at(from);
    let mut steps = vec![json!([from.seconds(), level.label()])];
    if judgment.is_none() {
        return steps;
    }
    let mut minute = from.minutes_since(r.reported_at) + 1;
    loop {
        // A report that has lost all confidence can lose no more.
        if level == Sight::Nothing {
            return steps;
        }
        let t = r.reported_at.plus_minutes(minute);
        if t >= until {
            return steps;
        }
        let now = at(t);
        if now != level {
            steps.push(json!([t.seconds(), now.label()]));
            level = now;
        }
        minute += 1;
    }
}

/// The credits the map's sources ask for, one for each set of terms: the
/// sources it covers, then the terms, such as `BDOT10k, NMT and NMPT:
/// Główny Urząd Geodezji i Kartografii (GUGiK), ...`. The page shows
/// them beside the map, as the preview does.
fn credits(sources: &[olive_drab_terrain::Source]) -> Vec<String> {
    let mut terms: Vec<(&str, Vec<&str>)> = Vec::new();
    for s in sources {
        // "NMT, the terrain model" is NMT.
        let name = s.name.split(',').next().unwrap_or(&s.name).trim();
        match terms.iter_mut().find(|(t, _)| *t == s.licence) {
            Some((_, names)) => names.push(name),
            None => terms.push((&s.licence, vec![name])),
        }
    }
    terms
        .into_iter()
        .map(|(licence, names)| {
            let names = match names.split_last() {
                Some((last, [])) => last.to_string(),
                Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
                None => String::new(),
            };
            format!("{names}: {}.", licence.trim_end_matches('.'))
        })
        .collect()
}

/// What the page needs to draw the map and read grid references off it.
fn grid_frame(world: &World, width_px: Option<f64>) -> Value {
    let frame = *world.scenario().terrain.frame();
    let (w, h) = (f64::from(frame.width_m), f64::from(frame.height_m));
    // The 100 km squares the map touches, with their letters.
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
            let letters = words.next().unwrap_or_default();
            squares.push(json!({ "letters": letters, "e0": e0, "n0": n0 }));
            n0 += 100_000;
        }
        e0 += 100_000;
    }
    json!({
        "west_m": frame.west_m,
        "south_m": frame.south_m,
        "width_m": w,
        "height_m": h,
        "m_per_px": width_px.map_or(5.0, |px| w / px),
        "zone_band": zone_band,
        "squares": squares,
    })
}

fn unit(world: &World, u: &Unit) -> Value {
    let stats = &world.scenario().stats;
    let kind = stats.unit_type(&u.kind);
    let point = |t: f64, p: Point| {
        let [x, y] = metres(p);
        json!([tenths(t), tenths(x), tenths(y)])
    };
    let legs: Vec<Value> = u
        .legs
        .iter()
        .map(|leg| {
            let t0 = f64::from(leg.start.seconds());
            let along = |r: &olive_drab_sim::field::route::Route| -> Vec<Value> {
                r.points
                    .iter()
                    .zip(&r.times)
                    .map(|(p, t)| point(t0 + t, *p))
                    .collect()
            };
            let mut v = json!({
                "order": leg.order,
                "start": leg.start.seconds(),
                "points": along(&leg.route),
            });
            if leg.planned != leg.route {
                v["planned"] = json!(along(&leg.planned));
            }
            v
        })
        .collect();
    let [x, y] = metres(u.start);
    // When it comes onto the map, and by which way, if it is not there
    // from the start; and when and how it left.
    let scenario = world.scenario();
    let arrives = scenario
        .units
        .iter()
        .find(|s| s.id == u.id)
        .and_then(|s| s.arrives)
        .map(|t| {
            json!({
                "t": t.seconds(),
                "way": scenario.nearest_way(u.side, u.start).map(|w| w.name.clone()),
            })
        });
    let left = u
        .left
        .as_ref()
        .map(|d| json!({ "t": d.at.seconds(), "way": d.way }));
    json!({
        "id": u.id,
        "name": u.name,
        "side": u.side.label().to_lowercase(),
        "arrives": arrives,
        "left": left,
        "type": u.kind,
        "type_name": kind.map(|k| k.name.clone()),
        "moves": kind.map(|k| k.moves.label()),
        "water": kind.map(|k| !matches!(k.water, olive_drab_sim::field::stats::Water::None)),
        "footprint_m": kind.map(|k| k.footprint_m),
        "start": [tenths(x), tenths(y)],
        "legs": legs,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_land_group_comes_out_whole() {
        let svg = r##"<svg><defs><g id="land">
<image width="2000" height="2000" xlink:href="data:x"/>
<path d="M0 0H1"/>
</g></defs><g transform="translate(80 110)"><use xlink:href="#land"/></g></svg>"##;
        let (group, width) = land_group(svg).expect("a land group");
        assert!(group.starts_with(r#"<g id="land">"#));
        assert!(group.ends_with("<path d=\"M0 0H1\"/>\n</g>"));
        assert_eq!(width, 2000.0);
        assert_eq!(land_group("<svg></svg>"), None);
    }

    #[test]
    fn base64_reads_back() {
        for (bytes, text) in [
            (&b""[..], ""),
            (b"f", "Zg=="),
            (b"fo", "Zm8="),
            (b"foo", "Zm9v"),
            (b"foob", "Zm9vYg=="),
            (b"fooba", "Zm9vYmE="),
            (b"foobar", "Zm9vYmFy"),
            (b"\0asm\xff", "AGFzbf8="),
        ] {
            assert_eq!(base64(bytes), text);
        }
        // The viewer is WebAssembly: "\0asm" first.
        assert!(base64(VIEWER).starts_with("AGFzbQ"));
    }

    #[test]
    fn the_viewer_does_not_name_the_folder_it_was_built_in() {
        // Replay pages get shared, so the viewer in them must not say where
        // the repository sits on the computer that built it.
        let folder = env!("CARGO_MANIFEST_DIR").as_bytes();
        assert!(!VIEWER.windows(folder.len()).any(|bytes| bytes == folder));
    }

    #[test]
    fn sources_with_the_same_terms_share_one_credit() {
        let source = |name: &str, licence: &str| olive_drab_terrain::Source {
            name: name.into(),
            used_for: String::new(),
            date: String::new(),
            url: String::new(),
            licence: licence.into(),
        };
        let credits = credits(&[
            source("BDOT10k", "Free to use"),
            source("NMT, the terrain model", "Free to use"),
            source("NMPT, the surface model", "Free to use"),
            source("OpenStreetMap", "© OpenStreetMap contributors, ODbL 1.0."),
        ]);
        assert_eq!(
            credits,
            [
                "BDOT10k, NMT and NMPT: Free to use.",
                "OpenStreetMap: © OpenStreetMap contributors, ODbL 1.0.",
            ]
        );
    }
}
