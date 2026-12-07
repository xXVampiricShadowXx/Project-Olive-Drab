// SPDX-License-Identifier: AGPL-3.0-or-later
//! `preview.svg`: a picture of the map to check it by. Land cover with
//! hill shading, water, roads and bridges, places, the objectives and
//! protected sites, numbered as in the report, and the 1 km grid with its
//! MGRS labels. An inset shows the town, where most sites are, at twice
//! the scale.
//!
//! The map itself is drawn once, as the `land` group in `<defs>`, and
//! used for both the main map and the inset. The engine's replay page
//! (`crates/cli/src/replay.rs`) takes that group whole, from
//! `<g id="land">` to `</g></defs>`, and reads the scale from the width
//! of its first image: keep them so, or change the replay with them.

use std::collections::BTreeMap;
use std::fmt::Write;

use olive_drab_terrain::{
    Cover, CrossingKind, PlaceKind, Point, RoadKind, Terrain, Tier, WET, WaterKind, WatercourseKind,
};

use crate::elevation::Heights;
use crate::geom::{self, Pt};
use crate::{Error, Result};

/// Metres per pixel of the main map.
const M_PER_PX: f64 = 5.0;
/// The main map's top-left corner in the drawing.
const LEFT: f64 = 80.0;
const TOP: f64 = 110.0;
/// The two columns right of the map: the legend and the inset, then the
/// list of sites.
const COLUMN_W: f64 = 800.0;
const GAP: f64 = 90.0;
/// How much larger the inset shows its part of the map.
const ZOOM: f64 = 2.0;

fn xml(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Base64, for embedding the raster in the SVG.
fn base64(bytes: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(A[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// A cover's colour on the preview.
pub fn colour(cover: Cover) -> [u8; 3] {
    match cover {
        Cover::None => [255, 255, 255],
        Cover::Open => [240, 240, 212],
        Cover::Orchard => [214, 230, 168],
        Cover::Scrub => [196, 220, 158],
        Cover::Woods => [146, 192, 126],
        Cover::Built => [234, 222, 208],
        Cover::Paved => [214, 210, 204],
        Cover::Building => [104, 92, 86],
        Cover::River => [116, 172, 222],
        Cover::Lake => [148, 196, 236],
        Cover::Pit => [222, 204, 168],
    }
}

const WET_TINT: [u8; 3] = [150, 200, 190];

/// Light from the north-west on the terrain model, from 0 (in shadow) to
/// 1 (facing the light), by Horn's method. Slopes are doubled so the low
/// hills show.
fn hillshade(h: &Heights) -> Vec<f32> {
    let (cols, rows) = (h.cells.columns, h.cells.rows);
    let cell = h.cells.cell as f32;
    let at = |c: usize, r: usize| h.ground[r * cols + c];
    let (lx, ly, lz) = (-0.5f32, 0.5f32, std::f32::consts::FRAC_1_SQRT_2);
    let mut out = vec![lz; cols * rows];
    for r in 1..rows.saturating_sub(1) {
        for c in 1..cols.saturating_sub(1) {
            let east = at(c + 1, r - 1) + 2.0 * at(c + 1, r) + at(c + 1, r + 1);
            let west = at(c - 1, r - 1) + 2.0 * at(c - 1, r) + at(c - 1, r + 1);
            let north = at(c - 1, r - 1) + 2.0 * at(c, r - 1) + at(c + 1, r - 1);
            let south = at(c - 1, r + 1) + 2.0 * at(c, r + 1) + at(c + 1, r + 1);
            let dx = 2.0 * (east - west) / (8.0 * cell);
            let dy = 2.0 * (north - south) / (8.0 * cell);
            let norm = (dx * dx + dy * dy + 1.0).sqrt();
            out[r * cols + c] = ((-dx * lx - dy * ly + lz) / norm).max(0.0);
        }
    }
    out
}

/// The land cover with hill shading, as an indexed PNG, one pixel per
/// cell.
fn raster(t: &Terrain, h: &Heights) -> Result<Vec<u8>> {
    let shade = hillshade(h);
    let (cols, rows) = (t.cover.columns, t.cover.rows);
    let mut palette: Vec<[u8; 3]> = Vec::new();
    let mut index: BTreeMap<[u8; 3], u8> = BTreeMap::new();
    let mut pixels = Vec::with_capacity(cols * rows);
    const LEVELS: f32 = 16.0;
    for (i, code) in t.cover.cells.iter().enumerate() {
        let cover = Cover::from_code(*code).unwrap_or(Cover::None);
        let mut rgb = colour(cover);
        if code & WET != 0 {
            for k in 0..3 {
                rgb[k] = ((u16::from(rgb[k]) + u16::from(WET_TINT[k])) / 2) as u8;
            }
        }
        if !cover.is_water() && cover != Cover::Building && cover != Cover::None {
            // Flat ground (shade 0.71) keeps its colour.
            let s = ((shade[i] / std::f32::consts::FRAC_1_SQRT_2).clamp(0.4, 1.4) * LEVELS).round()
                / LEVELS;
            for v in &mut rgb {
                *v = (f32::from(*v) * (0.35 + 0.65 * s)).clamp(0.0, 255.0) as u8;
            }
        }
        let next = palette.len();
        let k = *index.entry(rgb).or_insert_with(|| {
            palette.push(rgb);
            next as u8
        });
        if palette.len() > 256 {
            return Err(Error::new("the preview needs more than 256 colours"));
        }
        pixels.push(k);
    }
    let mut png_bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut png_bytes, cols as u32, rows as u32);
        encoder.set_color(png::ColorType::Indexed);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_palette(palette.concat());
        encoder.set_compression(png::Compression::High);
        let fail = |e: png::EncodingError| Error::new(format!("could not draw the preview: {e}"));
        let mut writer = encoder.write_header().map_err(fail)?;
        writer.write_image_data(&pixels).map_err(fail)?;
        writer.finish().map_err(fail)?;
    }
    Ok(png_bytes)
}

/// Main-map pixels of a map point, from the map's top-left corner.
struct Draw {
    height_m: f64,
}

impl Draw {
    fn xy(&self, p: Pt) -> (f64, f64) {
        (p.x / M_PER_PX, (self.height_m - p.y) / M_PER_PX)
    }

    /// An SVG path for lines, simplified to a fraction of a pixel.
    fn path<'a>(&self, lines: impl Iterator<Item = &'a Vec<Point>>) -> String {
        let mut d = String::new();
        for line in lines {
            let pts: Vec<Pt> = line.iter().map(|p| Pt::from_dm(*p)).collect();
            let pts = geom::simplify(&pts, M_PER_PX * 0.3);
            for (i, p) in pts.iter().enumerate() {
                let (x, y) = self.xy(*p);
                let _ = write!(d, "{}{x:.1} {y:.1}", if i == 0 { "M" } else { "L" });
            }
        }
        d
    }
}

/// Where one view of the map sits in the drawing: the main map, or the
/// inset, which shows a square of the main map larger.
#[derive(Clone, Copy)]
struct View {
    /// The view's top-left corner in the drawing.
    left: f64,
    top: f64,
    /// The part of the main map it shows, in main-map pixels.
    x0: f64,
    y0: f64,
    side_x: f64,
    side_y: f64,
    zoom: f64,
}

impl View {
    /// Drawing coordinates of a main-map pixel, if the view shows it.
    fn at(&self, (x, y): (f64, f64)) -> Option<(f64, f64)> {
        let inside = (self.x0..=self.x0 + self.side_x).contains(&x)
            && (self.y0..=self.y0 + self.side_y).contains(&y);
        inside.then_some((
            self.left + (x - self.x0) * self.zoom,
            self.top + (y - self.y0) * self.zoom,
        ))
    }
}

/// A line with round ends, as most of the map's lines have.
fn stroke(w: &mut String, d: &str, colour: &str, width: f64, extra: &str) {
    stroke_ends(w, d, colour, width, "round", extra);
}

/// A line with the ends given: `round`, or `butt` for a line that stops
/// square at its last point, as a bridge's deck does. Each attribute is
/// written once: an SVG with one given twice is not well-formed XML, and a
/// browser shows only an error in its place.
fn stroke_ends(w: &mut String, d: &str, colour: &str, width: f64, ends: &str, extra: &str) {
    if !d.is_empty() {
        let _ = writeln!(
            w,
            r#"<path d="{d}" fill="none" stroke="{colour}" stroke-width="{width}" stroke-linecap="{ends}" stroke-linejoin="round"{extra}/>"#
        );
    }
}

/// A marker's look for each tier: fill, text colour, square or round.
fn marker(tier: Tier) -> (&'static str, &'static str, bool) {
    match tier {
        Tier::Primary => ("#c62828", "#ffffff", false),
        Tier::Secondary => ("#ef6c00", "#ffffff", false),
        Tier::Tertiary => ("#f9c74f", "#3a2a00", false),
        Tier::Protected => ("#1565c0", "#ffffff", true),
    }
}

/// A marker of radius `r`, numbered with `label` unless it is empty.
fn draw_marker(w: &mut String, x: f64, y: f64, r: f64, tier: Tier, label: &str) {
    let (fill, ink, square) = marker(tier);
    let edge = if r >= 8.0 { 2.0 } else { 1.5 };
    if square {
        let _ = writeln!(
            w,
            r##"<rect x="{:.1}" y="{:.1}" width="{:.1}" height="{:.1}" rx="{:.1}" fill="{fill}" stroke="#ffffff" stroke-width="{edge}"/>"##,
            x - r + 1.0,
            y - r + 1.0,
            2.0 * r - 2.0,
            2.0 * r - 2.0,
            r / 3.0
        );
    } else {
        let _ = writeln!(
            w,
            r##"<circle cx="{x:.1}" cy="{y:.1}" r="{r}" fill="{fill}" stroke="#ffffff" stroke-width="{edge}"/>"##
        );
    }
    if !label.is_empty() {
        let _ = writeln!(
            w,
            r#"<text x="{x:.1}" y="{:.1}" font-size="12" font-weight="bold" fill="{ink}" text-anchor="middle">{label}</text>"#,
            y + 4.2
        );
    }
}

/// Breaks text into lines of at most `width` characters.
fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines = vec![String::new()];
    for word in text.split(' ') {
        let line = lines.last_mut().expect("never empty");
        if !line.is_empty() && line.chars().count() + 1 + word.chars().count() > width {
            lines.push(word.to_string());
        } else {
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(word);
        }
    }
    lines
}

/// A white outline behind text, so it reads over the map.
const HALO: &str =
    r##" stroke="#ffffff" stroke-width="4" paint-order="stroke" stroke-linejoin="round""##;

/// Place and water names in a view, in sizes that do not grow with it.
fn names(w: &mut String, t: &Terrain, draw: &Draw, view: &View) {
    for p in &t.features.places {
        let (size, weight, fill) = match p.kind {
            PlaceKind::Town => (30, "bold", "#111111"),
            PlaceKind::Village => (17, "bold", "#222222"),
            PlaceKind::TownPart => (14, "normal", "#333333"),
            _ => (12, "normal", "#555555"),
        };
        if let Some((x, y)) = view.at(draw.xy(Pt::from_dm(p.at))) {
            let _ = writeln!(
                w,
                r#"<text x="{x:.1}" y="{y:.1}" font-size="{size}" font-weight="{weight}" fill="{fill}" text-anchor="middle"{HALO}>{}</text>"#,
                xml(&p.name)
            );
        }
    }
    for wa in &t.features.waters {
        if wa.kind != WaterKind::Lake || wa.area_m2 < 50_000 {
            continue;
        }
        if let Some((x, y)) = view.at(draw.xy(Pt::from_dm(wa.at))) {
            let _ = writeln!(
                w,
                r##"<text x="{x:.1}" y="{y:.1}" font-size="15" font-style="italic" fill="#1d5fa3" text-anchor="middle"{HALO}>{}</text>"##,
                xml(&wa.name)
            );
        }
    }
}

/// The main roads: kinds, casing, fill and width.
const MAJOR: [(&[RoadKind], &str, &str, f64); 5] = [
    (&[RoadKind::Access], "#6b6b6b", "#ffffff", 1.6),
    (&[RoadKind::Local], "#5a5a5a", "#ffffff", 2.4),
    (&[RoadKind::Collector], "#7d6a1c", "#f7dc6f", 3.2),
    (&[RoadKind::Main], "#8a4a10", "#f2a541", 4.0),
    (&[RoadKind::Trunk], "#7a2e12", "#e8743b", 4.8),
];

/// The land: cover, water, roads, bridges and the 1 km grid, in main-map
/// pixels, drawn once for both views to show.
fn land(w: &mut String, t: &Terrain, h: &Heights, draw: &Draw) -> Result<()> {
    let f = t.frame();
    let map_w = f64::from(f.width_m) / M_PER_PX;
    let map_h = f64::from(f.height_m) / M_PER_PX;
    let png = base64(&raster(t, h)?);
    let _ = writeln!(
        w,
        r#"<image width="{map_w}" height="{map_h}" xlink:href="data:image/png;base64,{png}"/>"#
    );
    let x = &t.features;
    let courses = |kind: WatercourseKind| {
        x.watercourses
            .iter()
            .filter(move |c| c.kind == kind && !c.underground)
            .map(|c| &c.points)
    };
    stroke(
        w,
        &draw.path(courses(WatercourseKind::Ditch)),
        "#7fb0dc",
        0.7,
        r#" opacity="0.8""#,
    );
    stroke(
        w,
        &draw.path(courses(WatercourseKind::Stream)),
        "#4f93d2",
        1.4,
        "",
    );
    stroke(
        w,
        &draw.path(courses(WatercourseKind::River)),
        "#2f78c4",
        2.4,
        "",
    );
    let roads = |kinds: &'static [RoadKind]| {
        x.roads
            .iter()
            .filter(move |r| kinds.contains(&r.kind))
            .map(|r| &r.points)
    };
    stroke(
        w,
        &draw.path(roads(&[RoadKind::Ride])),
        "#7d8f5d",
        0.8,
        r#" stroke-dasharray="3 3""#,
    );
    stroke(
        w,
        &draw.path(roads(&[
            RoadKind::Path,
            RoadKind::Alley,
            RoadKind::Cycleway,
        ])),
        "#6f5f50",
        0.9,
        r#" stroke-dasharray="2.5 2""#,
    );
    stroke(
        w,
        &draw.path(roads(&[RoadKind::Internal])),
        "#8c7764",
        1.1,
        "",
    );
    for (kinds, casing, _, wd) in MAJOR {
        stroke(w, &draw.path(roads(kinds)), casing, wd + 2.0, "");
    }
    let crossings = |kind: CrossingKind| {
        x.crossings
            .iter()
            .filter(move |c| c.kind == kind && c.points.len() >= 2)
            .map(|c| &c.points)
    };
    stroke_ends(
        w,
        &draw.path(crossings(CrossingKind::Bridge)),
        "#111111",
        9.0,
        "butt",
        "",
    );
    stroke_ends(
        w,
        &draw.path(crossings(CrossingKind::Footbridge)),
        "#111111",
        4.0,
        "butt",
        "",
    );
    for (kinds, _, fill, wd) in MAJOR {
        stroke(w, &draw.path(roads(kinds)), fill, wd, "");
    }
    // A footbridge's deck, where no path is drawn over it.
    stroke_ends(
        w,
        &draw.path(crossings(CrossingKind::Footbridge)),
        "#ffffff",
        1.4,
        "butt",
        "",
    );
    for c in x.crossings.iter().filter(|c| c.kind == CrossingKind::Ford) {
        let p = geom::midpoint(&c.points.iter().map(|p| Pt::from_dm(*p)).collect::<Vec<_>>());
        let (cx, cy) = draw.xy(p);
        let _ = writeln!(
            w,
            r##"<circle cx="{cx:.1}" cy="{cy:.1}" r="4" fill="#ffffff" stroke="#2f78c4" stroke-width="2"/>"##
        );
    }

    // The grid, and the edge between 100 km squares if the map crosses one.
    let km_px = 1000.0 / M_PER_PX;
    let mut d = String::new();
    for k in 0..=(f.width_m / 1000) {
        let gx = f64::from(k) * km_px;
        let _ = write!(d, "M{gx:.1} 0V{map_h:.1}");
    }
    for k in 0..=(f.height_m / 1000) {
        let gy = map_h - f64::from(k) * km_px;
        let _ = write!(d, "M0 {gy:.1}H{map_w:.1}");
    }
    stroke(w, &d, "#1f2a44", 1.2, r#" opacity="0.55""#);
    for k in 1..(f.height_m / 1000) {
        if (f.south_m + k as i32 * 1000).rem_euclid(100_000) == 0 {
            let gy = map_h - f64::from(k) * km_px;
            stroke(
                w,
                &format!("M0 {gy:.1}H{map_w:.1}"),
                "#1f2a44",
                3.0,
                r#" opacity="0.8""#,
            );
        }
    }
    Ok(())
}

/// The inset's square, in main-map pixels: `side` across, around the
/// middle of the sites within 1.5 km of the town, kept on the map.
fn inset_square(t: &Terrain, draw: &Draw, sites: &[(f64, f64)], side: f64) -> (f64, f64) {
    let f = t.frame();
    let (map_w, map_h) = (
        f64::from(f.width_m) / M_PER_PX,
        f64::from(f.height_m) / M_PER_PX,
    );
    let town = t
        .features
        .places
        .iter()
        .find(|p| p.kind == PlaceKind::Town)
        .map_or((map_w / 2.0, map_h / 2.0), |p| draw.xy(Pt::from_dm(p.at)));
    let near: Vec<&(f64, f64)> = sites
        .iter()
        .filter(|(x, y)| (x - town.0).hypot(y - town.1) <= 1500.0 / M_PER_PX)
        .collect();
    let (cx, cy) = if near.is_empty() {
        town
    } else {
        let n = near.len() as f64;
        (
            near.iter().map(|p| p.0).sum::<f64>() / n,
            near.iter().map(|p| p.1).sum::<f64>() / n,
        )
    };
    (
        (cx - side / 2.0).clamp(0.0, map_w - side).round(),
        (cy - side / 2.0).clamp(0.0, map_h - side).round(),
    )
}

/// A grid line's label: its kilometre in two digits, as on military maps.
fn km(v: i32) -> String {
    format!("{:02}", v.div_euclid(1000).rem_euclid(100))
}

/// Draws the preview.
pub fn svg(t: &Terrain, h: &Heights) -> Result<String> {
    let f = t.frame();
    let map_w = f64::from(f.width_m) / M_PER_PX;
    let map_h = f64::from(f.height_m) / M_PER_PX;
    let km_px = 1000.0 / M_PER_PX;
    let draw = Draw {
        height_m: f64::from(f.height_m),
    };
    let main = View {
        left: LEFT,
        top: TOP,
        x0: 0.0,
        y0: 0.0,
        side_x: map_w,
        side_y: map_h,
        zoom: 1.0,
    };

    // The sites, numbered by tier in the list's order.
    let mut listed = Vec::new();
    for tier in Tier::ALL {
        for s in t.sites.iter().filter(|s| s.tier == tier) {
            listed.push((s, draw.xy(Pt::from_dm(f.point_of(&s.grid_ref)?))));
        }
    }
    let positions: Vec<(f64, f64)> = listed.iter().map(|(_, p)| *p).collect();
    let inset_side = COLUMN_W / ZOOM;
    let (ix0, iy0) = inset_square(t, &draw, &positions, inset_side);
    let col2 = LEFT + map_w + GAP;
    let col3 = col2 + COLUMN_W + GAP;
    // The inset's top is set once the legend above it is drawn.
    let mut inset = View {
        left: col2,
        top: 0.0,
        x0: ix0,
        y0: iy0,
        side_x: inset_side,
        side_y: inset_side,
        zoom: ZOOM,
    };

    let mut w = String::new();
    let m = &t.manifest;
    let (sw, ne) = crate::report::corners(f);
    let _ = writeln!(
        w,
        r#"<text x="{LEFT}" y="44" font-size="30" font-weight="bold">{}: terrain map, {} by {} km</text>"#,
        xml(&m.name),
        f.width_m / 1000,
        f.height_m / 1000
    );
    let _ = writeln!(
        w,
        r##"<text x="{LEFT}" y="76" font-size="17" fill="#444">From {sw} to {ne}. 1 km grid, UTM zone {} north, labelled as MGRS. Up is grid north. Every tier is a placeholder until the rule owner sets it.</text>"##,
        f.utm_zone
    );
    let _ = writeln!(w, r#"<defs><g id="land">"#);
    land(&mut w, t, h, &draw)?;
    let _ = writeln!(w, "</g></defs>");

    // The main map. Sites inside the inset are dots here, numbered there.
    let _ = writeln!(
        w,
        r##"<g transform="translate({LEFT} {TOP})"><use xlink:href="#land"/></g>"##
    );
    let _ = writeln!(
        w,
        r##"<rect x="{:.1}" y="{:.1}" width="{inset_side}" height="{inset_side}" fill="none" stroke="#1f2a44" stroke-width="2.5" stroke-dasharray="10 6"/>"##,
        LEFT + ix0,
        TOP + iy0
    );
    let _ = writeln!(
        w,
        r##"<text x="{:.1}" y="{:.1}" font-size="15" font-weight="bold" fill="#1f2a44"{HALO}>inset</text>"##,
        LEFT + ix0 + 6.0,
        TOP + iy0 - 8.0
    );
    names(&mut w, t, &draw, &main);
    // Drawn last to first, so higher tiers lie on top.
    for (i, (s, p)) in listed.iter().enumerate().rev() {
        let (x, y) = (LEFT + p.0, TOP + p.1);
        if inset.at(*p).is_some() {
            draw_marker(&mut w, x, y, 5.0, s.tier, "");
        } else {
            draw_marker(&mut w, x, y, 12.0, s.tier, &(i + 1).to_string());
        }
    }
    let _ = writeln!(
        w,
        r##"<rect x="{LEFT}" y="{TOP}" width="{map_w}" height="{map_h}" fill="none" stroke="#1f2a44" stroke-width="2.5"/>"##
    );

    // Grid labels.
    for k in 0..=(f.width_m / 1000) {
        let gx = LEFT + f64::from(k) * km_px;
        let label = km(f.west_m + k as i32 * 1000);
        for gy in [TOP - 10.0, TOP + map_h + 24.0] {
            let _ = writeln!(
                w,
                r#"<text x="{gx:.1}" y="{gy:.1}" font-size="17" text-anchor="middle">{label}</text>"#
            );
        }
    }
    for k in 0..=(f.height_m / 1000) {
        let gy = TOP + map_h - f64::from(k) * km_px + 6.0;
        let label = km(f.south_m + k as i32 * 1000);
        let _ = writeln!(
            w,
            r#"<text x="{:.1}" y="{gy:.1}" font-size="17" text-anchor="end">{label}</text>"#,
            LEFT - 10.0
        );
        let _ = writeln!(
            w,
            r#"<text x="{:.1}" y="{gy:.1}" font-size="17">{label}</text>"#,
            LEFT + map_w + 10.0
        );
    }
    // The 100 km squares' names, along the west edge.
    let mut squares: Vec<(f64, String)> = Vec::new();
    for k in 0..(f.height_m / 1000) {
        let reference = f.grid_ref([0, (k as i32 * 1000 + 500) * 10], 0);
        let label = reference.split(' ').take(2).collect::<Vec<_>>().join(" ");
        let gy = TOP + map_h - (f64::from(k) + 0.5) * km_px;
        match squares.last_mut() {
            Some((at, l)) if *l == label => *at = (*at + gy) / 2.0,
            _ => squares.push((gy, label)),
        }
    }
    for (gy, label) in squares {
        let gx = LEFT - 52.0;
        let _ = writeln!(
            w,
            r##"<text x="{gx:.1}" y="{gy:.1}" font-size="18" font-weight="bold" fill="#1f2a44" text-anchor="middle" transform="rotate(-90 {gx:.1} {gy:.1})">{label}</text>"##
        );
    }

    // Scale bar and credits.
    let sy = TOP + map_h + 62.0;
    scale_bar(&mut w, LEFT, sy, km_px, "1 km");
    let credits: Vec<String> = m
        .sources
        .iter()
        .map(|s| format!("{} ({})", s.name, s.date))
        .collect();
    let _ = writeln!(
        w,
        r##"<text x="{:.1}" y="{:.1}" font-size="14" fill="#444">Built from {}.</text>"##,
        LEFT + km_px + 60.0,
        sy + 8.0,
        xml(&credits.join(", "))
    );
    let _ = writeln!(
        w,
        r##"<text x="{:.1}" y="{:.1}" font-size="14" fill="#444">BDOT10k, NMT and NMPT: {}. OpenStreetMap data: {}.</text>"##,
        LEFT + km_px + 60.0,
        sy + 30.0,
        xml(crate::GUGIK_TERMS),
        xml(crate::OSM_TERMS)
    );

    // Second column: the legend, then the inset.
    inset.top = legend(&mut w, col2, TOP + 10.0) + 50.0;
    let _ = writeln!(
        w,
        r#"<text x="{col2}" y="{:.1}" font-size="22" font-weight="bold">Inset: the town at twice the scale</text>"#,
        inset.top - 14.0
    );
    let _ = writeln!(
        w,
        r##"<svg x="{col2}" y="{:.1}" width="{COLUMN_W}" height="{COLUMN_W}" viewBox="{ix0} {iy0} {inset_side} {inset_side}" overflow="hidden"><use xlink:href="#land"/></svg>"##,
        inset.top
    );
    names(&mut w, t, &draw, &inset);
    for (i, (s, p)) in listed.iter().enumerate().rev() {
        if let Some((x, y)) = inset.at(*p) {
            draw_marker(&mut w, x, y, 12.0, s.tier, &(i + 1).to_string());
        }
    }
    // The grid lines' labels, inside the inset's edges.
    for k in 0..=(f.width_m / 1000) {
        if let Some((x, _)) = inset.at((f64::from(k) * km_px, iy0)) {
            let _ = writeln!(
                w,
                r#"<text x="{x:.1}" y="{:.1}" font-size="16" font-weight="bold" text-anchor="middle"{HALO}>{}</text>"#,
                inset.top + 20.0,
                km(f.west_m + k as i32 * 1000)
            );
        }
    }
    for k in 0..=(f.height_m / 1000) {
        if let Some((_, y)) = inset.at((ix0, map_h - f64::from(k) * km_px)) {
            let _ = writeln!(
                w,
                r#"<text x="{:.1}" y="{:.1}" font-size="16" font-weight="bold"{HALO}>{}</text>"#,
                col2 + 6.0,
                y - 6.0,
                km(f.south_m + k as i32 * 1000)
            );
        }
    }
    let _ = writeln!(
        w,
        r##"<rect x="{col2}" y="{:.1}" width="{COLUMN_W}" height="{COLUMN_W}" fill="none" stroke="#1f2a44" stroke-width="2.5"/>"##,
        inset.top
    );
    let inset_bottom = inset.top + COLUMN_W;
    scale_bar(
        &mut w,
        col2,
        inset_bottom + 30.0,
        km_px * ZOOM / 2.0,
        "500 m",
    );

    // Third column: the list of sites.
    let y = site_list(&mut w, col3, TOP + 10.0, f.utm_zone, &listed);

    let width = col3 + COLUMN_W + 40.0;
    let height = (TOP + map_h + 150.0)
        .max(y + 50.0)
        .max(inset_bottom + 100.0);
    Ok(format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" \
         width=\"{width:.0}\" height=\"{height:.0}\" viewBox=\"0 0 {width:.0} {height:.0}\" \
         font-family=\"Helvetica, Arial, sans-serif\">\n\
         <rect width=\"100%\" height=\"100%\" fill=\"#ffffff\"/>\n{w}</svg>\n"
    ))
}

/// A scale bar of two halves, `length` pixels long in all.
fn scale_bar(w: &mut String, x: f64, y: f64, length: f64, label: &str) {
    let half = length / 2.0;
    let _ = writeln!(
        w,
        r##"<rect x="{x}" y="{y}" width="{half:.1}" height="8" fill="#1f2a44"/><rect x="{:.1}" y="{y}" width="{half:.1}" height="8" fill="#ffffff" stroke="#1f2a44"/>"##,
        x + half
    );
    let _ = writeln!(
        w,
        r#"<text x="{x}" y="{:.1}" font-size="15" text-anchor="middle">0</text><text x="{:.1}" y="{:.1}" font-size="15" text-anchor="middle">{label}</text>"#,
        y + 28.0,
        x + length,
        y + 28.0
    );
}

/// Draws the legend from `y` down, and gives the y below it.
fn legend(w: &mut String, x: f64, mut y: f64) -> f64 {
    let col = COLUMN_W / 2.0;
    let _ = writeln!(
        w,
        r#"<text x="{x}" y="{y}" font-size="22" font-weight="bold">Legend</text>"#
    );
    y += 34.0;
    let covers = [
        Cover::Open,
        Cover::Orchard,
        Cover::Scrub,
        Cover::Woods,
        Cover::Built,
        Cover::Paved,
        Cover::Building,
        Cover::River,
        Cover::Lake,
        Cover::Pit,
    ];
    for (i, c) in covers.iter().enumerate() {
        let (cx, cy) = (x + (i % 2) as f64 * col, y + (i / 2) as f64 * 30.0);
        let [r, g, b] = colour(*c);
        let _ = writeln!(
            w,
            r##"<rect x="{cx}" y="{:.1}" width="26" height="20" fill="rgb({r},{g},{b})" stroke="#888"/><text x="{:.1}" y="{:.1}" font-size="16">{}</text>"##,
            cy - 15.0,
            cx + 36.0,
            cy,
            c.label()
        );
    }
    y += 5.0 * 30.0;
    let [r, g, b] = WET_TINT;
    let _ = writeln!(
        w,
        r##"<rect x="{x}" y="{:.1}" width="26" height="20" fill="rgb({r},{g},{b})" stroke="#888"/><text x="{:.1}" y="{y}" font-size="16">wet ground: marsh, bog, reeds (tints the cover)</text>"##,
        y - 15.0,
        x + 36.0
    );
    y += 40.0;
    let lines: [(&str, &str, f64, &str, Option<&str>); 9] = [
        ("national road (DK16)", "#e8743b", 4.8, "#7a2e12", None),
        ("main road", "#f2a541", 4.0, "#8a4a10", None),
        ("collector road", "#f7dc6f", 3.2, "#7d6a1c", None),
        ("local and access roads", "#ffffff", 2.4, "#5a5a5a", None),
        ("tracks and internal roads", "#8c7764", 1.1, "", None),
        (
            "paths, alleys, cycle paths",
            "#6f5f50",
            0.9,
            "",
            Some("2.5 2"),
        ),
        ("river", "#2f78c4", 2.4, "", None),
        ("stream", "#4f93d2", 1.4, "", None),
        ("drainage ditch", "#7fb0dc", 0.7, "", None),
    ];
    for (i, (name, colour, wd, casing, dash)) in lines.iter().enumerate() {
        let (cx, cy) = (x + (i % 2) as f64 * col, y + (i / 2) as f64 * 30.0);
        let seg = format!("M{cx} {:.1}H{:.1}", cy - 5.0, cx + 26.0);
        if !casing.is_empty() {
            stroke(w, &seg, casing, wd + 2.0, "");
        }
        let extra = dash
            .map(|d| format!(r#" stroke-dasharray="{d}""#))
            .unwrap_or_default();
        stroke(w, &seg, colour, *wd, &extra);
        let _ = writeln!(
            w,
            r#"<text x="{:.1}" y="{cy:.1}" font-size="16">{name}</text>"#,
            cx + 36.0
        );
    }
    y += 5.0 * 30.0;
    let seg = format!("M{x} {:.1}H{:.1}", y - 5.0, x + 26.0);
    stroke_ends(w, &seg, "#111111", 9.0, "butt", "");
    stroke(w, &seg, "#ffffff", 2.4, "");
    let _ = writeln!(
        w,
        r#"<text x="{:.1}" y="{y}" font-size="16">bridge</text>"#,
        x + 36.0
    );
    let _ = writeln!(
        w,
        r##"<circle cx="{:.1}" cy="{:.1}" r="4" fill="#ffffff" stroke="#2f78c4" stroke-width="2"/><text x="{:.1}" y="{y}" font-size="16">ford</text>"##,
        x + col + 13.0,
        y - 5.0,
        x + col + 36.0
    );
    y += 40.0;
    for (i, tier) in Tier::ALL.iter().enumerate() {
        let (cx, cy) = (x + (i % 2) as f64 * col, y + (i / 2) as f64 * 34.0);
        draw_marker(w, cx + 12.0, cy - 5.0, 12.0, *tier, "");
        let name = match tier {
            Tier::Protected => "protected site".to_string(),
            t => format!("{} objective", t.label()),
        };
        let _ = writeln!(
            w,
            r#"<text x="{:.1}" y="{cy:.1}" font-size="16">{name}</text>"#,
            cx + 36.0
        );
    }
    y += 2.0 * 34.0;
    draw_marker(w, x + 12.0, y - 5.0, 5.0, Tier::Primary, "");
    let _ = writeln!(
        w,
        r#"<text x="{:.1}" y="{y}" font-size="16">a site inside the inset, numbered there</text>"#,
        x + 36.0
    );
    y + 10.0
}

/// Writes the numbered list of sites from `y` down, and gives the y of
/// its last line.
fn site_list(
    w: &mut String,
    x: f64,
    mut y: f64,
    zone: u8,
    listed: &[(&olive_drab_terrain::Site, (f64, f64))],
) -> f64 {
    let _ = writeln!(
        w,
        r#"<text x="{x}" y="{y}" font-size="22" font-weight="bold">Objectives and protected sites</text>"#
    );
    y += 26.0;
    let _ = writeln!(
        w,
        r##"<text x="{x}" y="{y}" font-size="14" fill="#444">As in sites.toml: grid references in zone {zone}U, to 10 m.</text>"##
    );
    y += 12.0;
    let mut tier_shown = None;
    for (i, (s, _)) in listed.iter().enumerate() {
        if tier_shown != Some(s.tier) {
            tier_shown = Some(s.tier);
            y += 30.0;
            let heading = match s.tier {
                Tier::Primary => "Primary",
                Tier::Secondary => "Secondary",
                Tier::Tertiary => "Tertiary",
                Tier::Protected => "Protected",
            };
            let _ = writeln!(
                w,
                r#"<text x="{x}" y="{y}" font-size="17" font-weight="bold">{heading}</text>"#
            );
            y += 6.0;
        }
        y += 22.0;
        let reference = s
            .grid_ref
            .split_once(' ')
            .map_or(s.grid_ref.as_str(), |(_, r)| r);
        let wrapped = wrap(&format!("{}, {}: {}", s.name, s.kind, reference), 74);
        let _ = write!(
            w,
            r#"<text x="{:.1}" y="{y}" font-size="15" text-anchor="end" font-weight="bold">{}</text><text x="{:.1}" y="{y}" font-size="15">"#,
            x + 30.0,
            i + 1,
            x + 40.0
        );
        for (k, line) in wrapped.iter().enumerate() {
            if k == 0 {
                let _ = write!(w, "{}", xml(line));
            } else {
                let _ = write!(
                    w,
                    r#"<tspan x="{:.1}" dy="19">{}</tspan>"#,
                    x + 40.0,
                    xml(line)
                );
            }
        }
        let _ = writeln!(w, "</text>");
        y += 19.0 * (wrapped.len() - 1) as f64;
    }
    y
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_matches_the_standard() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn a_line_names_its_ends_once() {
        let mut w = String::new();
        stroke_ends(&mut w, "M0 0H10", "#111111", 9.0, "butt", "");
        stroke(
            &mut w,
            "M0 0H10",
            "#ffffff",
            2.4,
            r#" stroke-dasharray="4 4""#,
        );
        let lines: Vec<&str> = w.lines().collect();
        assert_eq!(lines.len(), 2);
        for line in &lines {
            assert_eq!(line.matches("stroke-linecap=").count(), 1, "{line}");
        }
        assert!(
            lines[0].contains(r#"stroke-linecap="butt""#),
            "{}",
            lines[0]
        );
        assert!(
            lines[1].contains(r#"stroke-linecap="round""#),
            "{}",
            lines[1]
        );
    }

    #[test]
    fn labels_read_as_on_a_map() {
        assert_eq!(wrap("one two three", 7), vec!["one two", "three"]);
        assert_eq!(xml("A & <B>"), "A &amp; &lt;B&gt;");
        assert_eq!(km(5_998_000), "98");
        assert_eq!(km(6_003_000), "03");
    }
}
