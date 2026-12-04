// SPDX-License-Identifier: AGPL-3.0-or-later
//! `report.md`: what went into the map, in numbers, and the list of
//! objectives and protected sites.

use std::collections::BTreeMap;
use std::fmt::Write;

use olive_drab_terrain::{Cover, Frame, Point, Site, Terrain, Tier, WET};

use crate::elevation::Heights;
use crate::geom::{self, Pt};
use crate::sites::Found;
use crate::{MEASURED_FLOOR_M, ROOF_M, STOREY_M};

/// A name for a value of a serde enum, such as `tree_row` for
/// `BarrierKind::TreeRow`, with the underscore turned into a space.
fn label<T: serde::Serialize>(value: &T) -> String {
    serde_json::to_value(value)
        .ok()
        .and_then(|v| v.as_str().map(|s| s.replace('_', " ")))
        .unwrap_or_default()
}

fn km(points: &[Point]) -> f64 {
    let line: Vec<Pt> = points.iter().map(|p| Pt::from_dm(*p)).collect();
    geom::length(&line) / 1000.0
}

/// A number with thousands separated by commas.
fn count(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

fn md(s: &str) -> String {
    s.replace('|', "\\|")
}

/// The map's south-west and north-east corners as MGRS references to
/// 1 km: the grid lines that meet there.
pub fn corners(f: &Frame) -> (String, String) {
    let utm = f.utm();
    let (west, south) = (f64::from(f.west_m), f64::from(f.south_m));
    (
        utm.mgrs(west, south, 2),
        utm.mgrs(
            west + f64::from(f.width_m),
            south + f64::from(f.height_m),
            2,
        ),
    )
}

/// An area in hectares, to a tenth below 10 ha.
fn hectares(m2: u32) -> String {
    let ha = f64::from(m2) / 10_000.0;
    if ha < 10.0 {
        format!("{ha:.1} ha")
    } else {
        format!("{ha:.0} ha")
    }
}

/// How the builder's own list of sites differs from `sites.toml`, which
/// its owner may have changed: sites only one of them holds, and tiers
/// they disagree on. A site is the same in both when its name and grid
/// reference are.
fn compare_sites(w: &mut String, t: &Terrain, found: &[Found]) {
    let f = t.frame();
    let key = |s: &Site| (s.name.clone(), s.grid_ref.clone());
    let kept: BTreeMap<_, &Site> = t.sites.iter().map(|s| (key(s), s)).collect();
    let built: Vec<Site> = found.iter().map(|s| s.site(f)).collect();
    let built_keys: BTreeMap<_, &Site> = built.iter().map(|s| (key(s), s)).collect();
    let line = |s: &Site| format!("{}, {}, {}, {}", s.name, s.kind, s.tier.label(), s.grid_ref);
    let only_built: Vec<String> = built
        .iter()
        .filter(|s| !kept.contains_key(&key(s)))
        .map(line)
        .collect();
    let only_kept: Vec<String> = t
        .sites
        .iter()
        .filter(|s| !built_keys.contains_key(&key(s)))
        .map(line)
        .collect();
    let retiered: Vec<String> = t
        .sites
        .iter()
        .filter_map(|s| {
            let b = built_keys.get(&key(s))?;
            (b.tier != s.tier).then(|| {
                format!(
                    "{}: {} in `sites.toml`, {} by the builder's rules",
                    s.name,
                    s.tier.label(),
                    b.tier.label()
                )
            })
        })
        .collect();
    if only_built.is_empty() && only_kept.is_empty() && retiered.is_empty() {
        let _ = writeln!(w, "The builder's own list is the same as `sites.toml`.\n");
        return;
    }
    for (heading, items) in [
        (
            "The builder finds these sites, which `sites.toml` does not hold:",
            only_built,
        ),
        (
            "`sites.toml` holds these sites, which the builder does not find:",
            only_kept,
        ),
        (
            "`sites.toml` and the builder's rules give these sites different tiers:",
            retiered,
        ),
    ] {
        if !items.is_empty() {
            let _ = writeln!(w, "{heading}\n");
            for item in items {
                let _ = writeln!(w, "- {}", md(&item));
            }
            let _ = writeln!(w);
        }
    }
}

/// Writes the report.
pub fn write(t: &Terrain, found: &[Found], h: &Heights, notes: &[String], kept: bool) -> String {
    let f = t.frame();
    let m = &t.manifest;
    let mut w = String::new();
    let (sw, ne) = corners(f);
    let _ = writeln!(w, "# {}: terrain map report\n", m.name);
    let _ = writeln!(
        w,
        "The map builder wrote this report with the terrain package in this folder. \
         It holds OpenStreetMap data, so it is under the Open Database License 1.0 \
         (ODbL), as LICENSING.md explains: {}. It also holds data from {}.\n",
        crate::OSM_TERMS,
        crate::GUGIK_TERMS
    );
    let _ = writeln!(
        w,
        "The map is a square of {} by {} km on UTM zone {}, from {sw} in the south-west \
         corner to {ne} in the north-east, in {} by {} cells of {} m. Built by {}.\n",
        f.width_m / 1000,
        f.height_m / 1000,
        f.utm_zone,
        count(f.columns()),
        count(f.rows()),
        f.cell_m,
        m.built_by
    );

    let _ = writeln!(w, "## Sources\n");
    let _ = writeln!(w, "| Source | Used for | Date | Terms |\n|---|---|---|---|");
    for s in &m.sources {
        let _ = writeln!(
            w,
            "| [{}]({}) | {} | {} | {} |",
            md(&s.name),
            s.url,
            md(&s.used_for),
            md(&s.date),
            md(&s.licence)
        );
    }

    // The ground.
    let _ = writeln!(w, "\n## The ground\n");
    let cells = h.cells;
    let (mut lo, mut hi, mut sum) = ((f32::INFINITY, 0), (f32::NEG_INFINITY, 0), 0.0f64);
    for (i, g) in h.ground.iter().enumerate() {
        if *g < lo.0 {
            lo = (*g, i);
        }
        if *g > hi.0 {
            hi = (*g, i);
        }
        sum += f64::from(*g);
    }
    let at = |i: usize| f.grid_ref(cells.center(i % cells.columns, i / cells.columns).dm(), 4);
    let _ = writeln!(
        w,
        "The ground lies from {:.1} m above sea level, at {}, to {:.1} m, at {}, and \
         {:.1} m on average (EVRF2007 heights).\n",
        lo.0,
        at(lo.1),
        hi.0,
        at(hi.1),
        sum / h.ground.len() as f64
    );
    let area = f64::from(f.cell_m * f.cell_m) / 1e6;
    let mut by_cover: BTreeMap<u8, usize> = BTreeMap::new();
    let mut wet = 0;
    for code in &t.cover.cells {
        *by_cover.entry(code & !WET).or_default() += 1;
        if code & WET != 0 {
            wet += 1;
        }
    }
    let total = t.cover.cells.len() as f64;
    let _ = writeln!(w, "| Land cover | Square km | Share |\n|---|---:|---:|");
    for (code, n) in &by_cover {
        let name = Cover::from_code(*code).map_or("?", Cover::label);
        let _ = writeln!(
            w,
            "| {name} | {:.2} | {:.1}% |",
            *n as f64 * area,
            *n as f64 / total * 100.0
        );
    }
    let tall = t.surface.cells.iter().filter(|s| **s >= 20).count();
    let _ = writeln!(
        w,
        "\nWet ground (marsh, bog and reeds) covers {:.2} square km under the cover above. \
         Something at least 2 m tall, trees or buildings, stands on {:.1}% of the map.",
        wet as f64 * area,
        tall as f64 / total * 100.0
    );

    // Features.
    let x = &t.features;
    let _ = writeln!(w, "\n## Features\n");
    let measured = x
        .buildings
        .iter()
        .filter(|b| b.height_from == olive_drab_terrain::HeightFrom::Surface)
        .count();
    let _ = writeln!(
        w,
        "**Buildings:** {}, of which {} have their height from the surface model and the \
         rest from their floors (placeholder T1).\n",
        count(x.buildings.len()),
        count(measured)
    );
    let mut uses: BTreeMap<String, usize> = BTreeMap::new();
    for b in &x.buildings {
        *uses.entry(label(&b.usage)).or_default() += 1;
    }
    let _ = writeln!(w, "| Use | Buildings |\n|---|---:|");
    for (u, n) in &uses {
        let _ = writeln!(w, "| {u} | {} |", count(*n));
    }
    let mut tallest: Vec<_> = x.buildings.iter().collect();
    tallest.sort_by_key(|b| std::cmp::Reverse(b.height_dm));
    let _ = writeln!(w, "\nThe tallest buildings:\n");
    for b in tallest.iter().take(5) {
        let rings: Vec<Vec<Pt>> = b
            .rings
            .iter()
            .map(|r| r.iter().map(|p| Pt::from_dm(*p)).collect())
            .collect();
        let _ = writeln!(
            w,
            "- {:.1} m, {} at {}{}",
            f64::from(b.height_dm) / 10.0,
            label(&b.usage),
            f.grid_ref(geom::center(&rings).dm(), 4),
            b.name.as_ref().map_or(String::new(), |n| format!(", {n}"))
        );
    }

    let mut lines: BTreeMap<(&str, String), (usize, f64)> = BTreeMap::new();
    let mut add = |layer: &'static str, kind: String, points: &[Point]| {
        let e = lines.entry((layer, kind)).or_default();
        e.0 += 1;
        e.1 += km(points);
    };
    for r in &x.roads {
        add("Roads and paths", label(&r.kind), &r.points);
    }
    for c in &x.watercourses {
        let kind = if c.underground {
            format!("{} (underground)", label(&c.kind))
        } else {
            label(&c.kind)
        };
        add("Rivers, streams and ditches", kind, &c.points);
    }
    for b in &x.barriers {
        add("Barriers", label(&b.kind), &b.points);
    }
    for p in &x.power_lines {
        add(
            "Power lines",
            format!("{} voltage", label(&p.voltage)),
            &p.points,
        );
    }
    let _ = writeln!(w, "\n| Lines | Kind | Pieces | Km |\n|---|---|---:|---:|");
    for ((layer, kind), (n, length)) in &lines {
        let _ = writeln!(w, "| {layer} | {kind} | {} | {length:.1} |", count(*n));
    }
    let on_bridges = x.roads.iter().filter(|r| r.bridge).count();
    let _ = writeln!(
        w,
        "\n{} pieces of road and path run on bridges.",
        count(on_bridges)
    );

    let mut crossings: BTreeMap<(String, &str), usize> = BTreeMap::new();
    for c in &x.crossings {
        let from = if c.source.starts_with("BDOT10k") {
            "BDOT10k"
        } else {
            "OpenStreetMap"
        };
        *crossings.entry((label(&c.kind), from)).or_default() += 1;
    }
    let _ = writeln!(w, "\n| Crossings | From | Count |\n|---|---|---:|");
    for ((kind, from), n) in &crossings {
        let _ = writeln!(w, "| {kind} | {from} | {n} |");
    }
    let mut marks: BTreeMap<String, usize> = BTreeMap::new();
    for l in &x.landmarks {
        *marks.entry(label(&l.kind)).or_default() += 1;
    }
    let _ = writeln!(w, "\n| Landmarks | Count |\n|---|---:|");
    for (kind, n) in &marks {
        let _ = writeln!(w, "| {kind} | {n} |");
    }
    let mut places = x.places.clone();
    places.sort_by(|a, b| (a.kind, &a.name).cmp(&(b.kind, &b.name)));
    let _ = writeln!(w, "\n**Places:** {}.\n", count(places.len()));
    // Each kind's names, with how many places share each name.
    let mut by_kind: BTreeMap<String, Vec<(String, usize)>> = BTreeMap::new();
    for p in &places {
        let names = by_kind.entry(label(&p.kind)).or_default();
        match names.last_mut() {
            Some((name, n)) if *name == p.name => *n += 1,
            _ => names.push((p.name.clone(), 1)),
        }
    }
    for (kind, names) in &by_kind {
        let names: Vec<String> = names
            .iter()
            .map(|(name, n)| {
                if *n > 1 {
                    format!("{name} ({n})")
                } else {
                    name.clone()
                }
            })
            .collect();
        let _ = writeln!(w, "- {kind}: {}", names.join(", "));
    }
    let mut waters = x.waters.clone();
    waters.sort_by_key(|w| std::cmp::Reverse(w.area_m2));
    let _ = writeln!(w, "\n**Named water:**\n");
    for wa in &waters {
        let _ = writeln!(
            w,
            "- {}, {}, {} on the map, labelled at {}",
            wa.name,
            label(&wa.kind),
            hectares(wa.area_m2),
            f.grid_ref(wa.at, 4)
        );
    }

    // Sites.
    let _ = writeln!(w, "\n## Objectives and protected sites\n");
    if kept {
        let _ = writeln!(
            w,
            "These are the sites in `sites.toml`, which the builder left as it was. \
             The numbers match the preview. How the builder's own list differs is at \
             the end of this section.\n"
        );
    } else {
        let _ = writeln!(
            w,
            "The builder wrote these sites into `sites.toml`, which is now the rule \
             owner's to edit. Every tier is a placeholder from rules T2 to T4. The \
             numbers match the preview.\n"
        );
    }
    let mut number = 0;
    for tier in Tier::ALL {
        let of_tier: Vec<_> = t.sites.iter().filter(|s| s.tier == tier).collect();
        if of_tier.is_empty() {
            continue;
        }
        let _ = writeln!(
            w,
            "### {} ({})\n\n| # | Site | Kind | Grid reference | From |\n|---:|---|---|---|---|",
            match tier {
                Tier::Primary => "Primary objectives",
                Tier::Secondary => "Secondary objectives",
                Tier::Tertiary => "Tertiary objectives",
                Tier::Protected => "Protected sites",
            },
            of_tier.len()
        );
        for s in of_tier {
            number += 1;
            let _ = writeln!(
                w,
                "| {number} | {} | {} | {} | {} |",
                md(&s.name),
                md(&s.kind),
                s.grid_ref,
                md(&s.sources.join("; "))
            );
        }
        let _ = writeln!(w);
    }
    if kept {
        compare_sites(&mut w, t, found);
    }

    let _ = writeln!(w, "## Placeholders\n");
    let _ = writeln!(
        w,
        "- **T1, buildings' heights.** Where the middle of at least one {cell} m cell lies \
         inside a building and the surface model rises at least {MEASURED_FLOOR_M} m there, the \
         highest such cell gives the height. Otherwise each floor counts {STOREY_M} m and the \
         roof {ROOF_M} m.",
        cell = f.cell_m
    );
    let _ = writeln!(
        w,
        "- **T2, tiers by kind of site.** County, town and commune offices, the county police \
         and fire service headquarters, the 110 kV substation, bridges on main roads and road \
         bridges over a river on secondary and tertiary roads are primary. Road bridges over a \
         river on lesser roads, masts, fuel stations, the post office and the roads authority \
         are secondary. Volunteer fire stations, footbridges over a river and fords are \
         tertiary. Hospitals, places of worship, schools, kindergartens, museums, cemeteries, \
         memorials, monuments, monasteries and historic buildings are protected. Sites of one \
         tier within 60 m of each other are one site."
    );
    let _ = writeln!(
        w,
        "- **T3, high ground.** The {} hills that rise most above the lowest ground joining \
         them to higher ground, if they rise at least {} m, are tertiary objectives.",
        crate::sites::HILL_COUNT,
        crate::sites::HILL_PROMINENCE_M
    );
    let _ = writeln!(
        w,
        "- **T4, road junctions.** Where a national or voivodeship road meets another national, \
         voivodeship or county road is an objective: secondary when both are national or \
         voivodeship roads, else tertiary. Meeting points within 150 m are one junction."
    );
    if !notes.is_empty() {
        let _ = writeln!(w, "\n## Notes\n");
        for n in notes {
            let _ = writeln!(w, "- {n}");
        }
    }
    w
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_and_labels_read_well() {
        assert_eq!(count(1_234_567), "1,234,567");
        assert_eq!(count(12), "12");
        assert_eq!(label(&olive_drab_terrain::BarrierKind::TreeRow), "tree row");
        assert_eq!(md("a|b"), "a\\|b");
    }

    #[test]
    fn kept_sites_are_compared_with_the_builders() {
        let frame = Frame {
            utm_zone: 34,
            west_m: 648_000,
            south_m: 5_993_000,
            width_m: 1_000,
            height_m: 1_000,
            cell_m: 500,
        };
        let grid = || olive_drab_terrain::Grid {
            columns: 2,
            rows: 2,
            cells: vec![0u16; 4],
        };
        let found = |name: &str, tier: Tier, x: f64| Found {
            name: name.into(),
            kind: "test".into(),
            tier,
            at: Pt::new(x, 100.0),
            sources: Vec::new(),
        };
        let builder = vec![
            found("Bridge", Tier::Primary, 100.0),
            found("Mast", Tier::Secondary, 300.0),
            found("Ford", Tier::Tertiary, 500.0),
        ];
        // The owner made the bridge secondary, dropped the ford and added a
        // hill.
        let mut sites: Vec<Site> = builder.iter().map(|s| s.site(&frame)).collect();
        sites[0].tier = Tier::Secondary;
        sites.pop();
        sites.push(found("Hill", Tier::Tertiary, 700.0).site(&frame));
        let mut t = Terrain {
            manifest: olive_drab_terrain::Manifest {
                format: olive_drab_terrain::FORMAT,
                name: "Test".into(),
                built_by: "test".into(),
                frame,
                sources: Vec::new(),
            },
            ground: grid(),
            surface: grid(),
            cover: olive_drab_terrain::Grid {
                columns: 2,
                rows: 2,
                cells: vec![1u8; 4],
            },
            features: olive_drab_terrain::Features::default(),
            sites,
        };
        let mut w = String::new();
        compare_sites(&mut w, &t, &builder);
        assert!(
            w.contains("- Ford, test, tertiary, 34U FE 4850 9310"),
            "{w}"
        );
        assert!(
            w.contains("- Hill, test, tertiary, 34U FE 4870 9310"),
            "{w}"
        );
        assert!(
            w.contains("- Bridge: secondary in `sites.toml`, primary by"),
            "{w}"
        );
        assert!(!w.contains("Mast"), "{w}");

        t.sites = builder.iter().map(|s| s.site(&frame)).collect();
        let mut w = String::new();
        compare_sites(&mut w, &t, &builder);
        assert_eq!(w, "The builder's own list is the same as `sites.toml`.\n\n");
    }
}
