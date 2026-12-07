// SPDX-License-Identifier: AGPL-3.0-or-later
//! A small made-up map for tests, with every kind of crossing on it.
//!
//! A valley 400 m wide and 600 m from south to north, flat at 150 m
//! above sea level, open fields unless said otherwise. Distances are
//! metres east and north of its south-west corner.
//!
//! - The Marycha runs south to north from 200 to 215 m east.
//! - Polna, a local road, runs west to east 50 m north, over a road
//!   bridge.
//! - A footpath crosses the river 150 m north, over a footbridge.
//! - Jezioro Testowe, a lake, lies from 300 to 380 m east and 200 to
//!   280 m north.
//! - Woods cover 40 to 120 m east, 100 to 200 m north, with trees 15 m
//!   tall.
//! - A hedge runs north from the south edge to 120 m north, 300 m east.
//! - A ridge with 58% slopes runs south to north from 300 m north to the
//!   north edge, rising from 120 m east to a crest at 140 m and falling
//!   again by 160 m: too steep for trucks even on the diagonal, not for
//!   tanks.
//! - With [`with_ford`], a ford crosses the river 550 m north.
//! - With [`with_pond`], a pond lies from 255 to 285 m east and 395 to
//!   435 m north: its west shore runs through the middle of 10 m squares.
//! - With [`with_sites`], objectives and protected sites stand on it.

use olive_drab_terrain::{
    Barrier, BarrierKind, Cover, Crossing, CrossingKind, FORMAT, Features, Frame, Grid, Manifest,
    Point, Road, RoadKind, Site, Surface, Terrain, Tier, Water, WaterKind, Watercourse,
    WatercourseKind,
};

use super::scenario::{ContactRules, Scenario};
use super::stats::Stats;
use crate::testutil::{data_dir, judgment, timing};

const WIDTH: usize = 80;
const HEIGHT: usize = 120;

/// A point `x` metres east and `y` metres north of the south-west
/// corner.
pub(crate) fn m(x: f64, y: f64) -> Point {
    [(x * 10.0).round() as i32, (y * 10.0).round() as i32]
}

/// The stats file in `data/rules`.
pub(crate) fn stats() -> Stats {
    Stats::load(&data_dir().join("rules/stats.toml")).expect("the stats file loads")
}

/// A point's grid reference on the valley, to the metre.
pub(crate) fn grid(p: Point) -> String {
    valley().frame().grid_ref(p, 5)
}

/// A unit for a scenario file.
pub(crate) fn unit(id: &str, side: &str, kind: &str, at: Point) -> String {
    format!(
        "[[units]]\nid = \"{id}\"\nname = \"{id} of the test\"\nside = \"{side}\"\ntype = \"{kind}\"\nat = \"{}\"\n",
        grid(at)
    )
}

/// The sector rules that contact on the map keeps, from `data/rules`.
pub(crate) fn contact_rules() -> ContactRules {
    ContactRules {
        judgment: judgment(),
        timing: timing(),
    }
}

/// An hour on the valley from 08:00, with `rest` for its units,
/// weather and orders. With `contact`, units see and fight each other,
/// with the dice's seed 7.
pub(crate) fn valley_scenario(rest: &str, contact: bool, stats: Stats) -> crate::Result<Scenario> {
    scenario_on(valley(), rest, contact, stats)
}

/// An hour from 08:00 on `terrain`, a version of the valley, as
/// [`valley_scenario`] sets it up.
pub(crate) fn scenario_on(
    terrain: Terrain,
    rest: &str,
    contact: bool,
    stats: Stats,
) -> crate::Result<Scenario> {
    scenario_from(terrain, ("08:00", "09:00"), "", rest, contact, stats)
}

/// A scenario on `terrain` from the first time to the second, as
/// [`valley_scenario`] sets it up, with `top` among the entries at the
/// top of the file, such as its `date`.
pub(crate) fn scenario_from(
    terrain: Terrain,
    (start, end): (&str, &str),
    top: &str,
    rest: &str,
    contact: bool,
    stats: Stats,
) -> crate::Result<Scenario> {
    let contact_line = if contact {
        "seed = 7"
    } else {
        "contact = false"
    };
    let text = format!(
        "name = \"Valley test\"\nterrain = \"unused\"\nstats = \"unused\"\nstart = \"{start}\"\nend = \"{end}\"\n{contact_line}\n{top}\n\n[sides.nato]\nname = \"Blue force\"\n\n[sides.russia]\nname = \"Red force\"\n\n{rest}"
    );
    Scenario::parse_on(&text, terrain, stats, contact.then(contact_rules))
}

/// Sets the cover of the cells between the west, south, east and north
/// edges given in metres.
fn paint(t: &mut Terrain, [west, south, east, north]: [usize; 4], cover: Cover) {
    for column in west / 5..east / 5 {
        for from_south in south / 5..north / 5 {
            t.cover.set(column, HEIGHT - 1 - from_south, cover.code());
        }
    }
}

fn road(kind: RoadKind, name: Option<&str>, bridge: bool, from: Point, to: Point) -> Road {
    Road {
        kind,
        surface: Surface::Paved,
        width_dm: None,
        bridge,
        name: name.map(String::from),
        number: None,
        points: vec![from, to],
    }
}

/// The valley.
pub(crate) fn valley() -> Terrain {
    let frame = Frame {
        utm_zone: 34,
        west_m: 648_000,
        south_m: 5_993_000,
        width_m: (WIDTH * 5) as u32,
        height_m: (HEIGHT * 5) as u32,
        cell_m: 5,
    };
    let mut t = Terrain {
        manifest: Manifest {
            format: FORMAT,
            name: "Valley".into(),
            built_by: "a test".into(),
            frame,
            sources: vec![],
        },
        ground: Grid::filled(WIDTH, HEIGHT, 1_500),
        surface: Grid::filled(WIDTH, HEIGHT, 0),
        cover: Grid::filled(WIDTH, HEIGHT, Cover::Open.code()),
        features: Features::default(),
        sites: vec![],
    };
    paint(&mut t, [200, 0, 215, 600], Cover::River);
    paint(&mut t, [300, 200, 380, 280], Cover::Lake);
    paint(&mut t, [40, 100, 120, 200], Cover::Woods);
    for column in 40 / 5..120 / 5 {
        for from_south in 100 / 5..200 / 5 {
            t.surface.set(column, HEIGHT - 1 - from_south, 150);
        }
    }
    // The ridge: from one 5 m column to the next it climbs or falls
    // 2.9 m, a 58% grade.
    for column in 24..32 {
        let middle = column as f64 * 5.0 + 2.5;
        let rise_m = (20.0 - (middle - 140.0).abs()).max(0.0) * 0.58;
        for from_south in 60..HEIGHT {
            let height_dm = 1_500 + (rise_m * 10.0).round() as u16;
            t.ground.set(column, HEIGHT - 1 - from_south, height_dm);
        }
    }

    let f = &mut t.features;
    f.watercourses.push(Watercourse {
        kind: WatercourseKind::River,
        name: Some("Marycha".into()),
        width_dm: Some(150),
        underground: false,
        points: vec![m(207.5, 0.0), m(207.5, 599.9)],
    });
    f.waters.push(Water {
        name: "Marycha".into(),
        kind: WaterKind::River,
        at: m(207.5, 300.0),
        area_m2: 9_000,
    });
    f.waters.push(Water {
        name: "Jezioro Testowe".into(),
        kind: WaterKind::Lake,
        at: m(340.0, 240.0),
        area_m2: 6_400,
    });
    let polna = Some("Polna");
    f.roads.push(road(
        RoadKind::Local,
        polna,
        false,
        m(0.0, 50.0),
        m(195.0, 50.0),
    ));
    f.roads.push(road(
        RoadKind::Local,
        polna,
        true,
        m(195.0, 50.0),
        m(220.0, 50.0),
    ));
    f.roads.push(road(
        RoadKind::Local,
        polna,
        false,
        m(220.0, 50.0),
        m(399.9, 50.0),
    ));
    f.roads.push(road(
        RoadKind::Path,
        None,
        false,
        m(150.0, 150.0),
        m(195.0, 150.0),
    ));
    f.roads.push(road(
        RoadKind::Path,
        None,
        true,
        m(195.0, 150.0),
        m(220.0, 150.0),
    ));
    f.roads.push(road(
        RoadKind::Path,
        None,
        false,
        m(220.0, 150.0),
        m(260.0, 150.0),
    ));
    f.barriers.push(Barrier {
        kind: BarrierKind::Hedge,
        height_dm: None,
        points: vec![m(300.0, 0.0), m(300.0, 120.0)],
    });
    t
}

/// The valley with a ford across the river 550 m north.
pub(crate) fn with_ford() -> Terrain {
    let mut t = valley();
    t.features.crossings.push(Crossing {
        kind: CrossingKind::Ford,
        capacity_t: None,
        width_dm: None,
        name: None,
        points: vec![m(195.0, 550.0), m(220.0, 550.0)],
        source: "a test".into(),
    });
    t
}

/// The valley with a pond from 255 to 285 m east and 395 to 435 m north.
pub(crate) fn with_pond() -> Terrain {
    let mut t = valley();
    paint(&mut t, [255, 395, 285, 435], Cover::Lake);
    t
}

/// The valley with sites on it: each a name, a kind, a tier and a place.
pub(crate) fn with_sites(sites: &[(&str, &str, Tier, Point)]) -> Terrain {
    let mut t = valley();
    let frame = *t.frame();
    t.sites = sites
        .iter()
        .map(|(name, kind, tier, at)| Site {
            name: (*name).into(),
            kind: (*kind).into(),
            tier: *tier,
            grid_ref: frame.grid_ref(*at, 5),
            sources: vec![],
        })
        .collect();
    t
}

/// NATO's ways on and off the valley, for a scenario file: Polna, where
/// it leaves the valley to the east, and a stretch of the north edge.
pub(crate) fn nato_ways() -> String {
    format!(
        "\n[[sides.nato.ways]]\nname = \"Polna east\"\nat = \"{}\"\n\n[[sides.nato.ways]]\nname = \"the north edge\"\nfrom = \"{}\"\nto = \"{}\"\n",
        grid(m(399.0, 50.0)),
        grid(m(230.0, 599.0)),
        grid(m(399.0, 599.0)),
    )
}
