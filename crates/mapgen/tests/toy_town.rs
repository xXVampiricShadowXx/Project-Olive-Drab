// SPDX-License-Identifier: AGPL-3.0-or-later
//! Builds a whole map from a small, made-up OpenStreetMap answer, so every
//! formula is checked end to end. "Toy Town", its coordinates and every
//! name in it are invented. Nothing here is OpenStreetMap data.
//!
//! The town on a 4-by-4 grid of 500 m sectors, x east and y south in
//! metres from the north-west corner:
//!
//! ```text
//!         A            B             C             D
//!   1  Test Wood    fields      | Mill Lane     one big building
//!   2  wood         Old Quarter | houses        Long Road
//!   3  fields       town hall   | Market Sq.    fields
//!   4  orchard      fields      | fields        Test Lake
//! ```
//!
//! Test River runs south between columns B and C. Long Road (road 99)
//! crosses the whole map along y = 760 and the river in row 2; a
//! footbridge crosses it in row 4.

use olive_drab_mapgen::geo::Utm;
use olive_drab_mapgen::settings::Settings;
use olive_drab_mapgen::{build, overpass_query};
use olive_drab_sim::map::{Map, Terrain};
use serde_json::{Value, json};

const SETTINGS: &str = r#"
name = "Toy Town"

[grid]
utm_zone = 34
west = 400000
north = 5500000
sector_m = 500
columns = 4
rows = 4

[osm]
snapshot = "2026-12-01T00:00:00Z"
margin_m = 200
overpass_url = "https://overpass-api.de/api/interpreter"

[terrain]
sample_m = 5
built_area = 0.4
building_cover = 0.1
woods = 0.5
broken = 0.4
road_m = 400
road_highways = ["trunk", "primary", "secondary", "tertiary"]
water_flag = 0.5

[terrain.classes]
water = ["natural=water", "waterway=riverbank"]
building = ["building=*"]
built = ["landuse=residential", "landuse=commercial"]
woods = ["landuse=forest", "natural=wood"]
broken = ["landuse=orchard", "natural=scrub"]

[river]
name = "Test River"
waterways = ["river"]
crossing_highways = ["secondary", "tertiary", "residential", "footway"]

[approaches]
highways = ["trunk", "primary", "secondary", "tertiary"]
"#;

fn ll(x: f64, y: f64) -> Value {
    let (lat, lon) = Utm { zone: 34 }.inverse(400_000.0 + x, 5_500_000.0 - y);
    json!({ "lat": lat, "lon": lon })
}

fn line(points: &[(f64, f64)]) -> Vec<Value> {
    points.iter().map(|&(x, y)| ll(x, y)).collect()
}

fn ring(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<Value> {
    line(&[(x0, y0), (x1, y0), (x1, y1), (x0, y1), (x0, y0)])
}

fn way(id: i64, geometry: Vec<Value>, tags: Value) -> Value {
    json!({ "type": "way", "id": id, "geometry": geometry, "tags": tags })
}

fn node(id: i64, x: f64, y: f64, tags: Value) -> Value {
    let p = ll(x, y);
    json!({ "type": "node", "id": id, "lat": p["lat"], "lon": p["lon"], "tags": tags })
}

fn toy_town() -> String {
    let elements = vec![
        // A wood over A1 and A2 with a clearing in A1. Its outline comes
        // in two pieces, as multipolygons often do.
        json!({
            "type": "relation", "id": 1,
            "tags": { "type": "multipolygon", "landuse": "forest", "name": "Test Wood" },
            "members": [
                { "type": "way", "ref": 101, "role": "outer",
                  "geometry": line(&[(-20.0, -20.0), (500.0, -20.0), (500.0, 1000.0)]) },
                { "type": "way", "ref": 102, "role": "outer",
                  "geometry": line(&[(500.0, 1000.0), (-20.0, 1000.0), (-20.0, -20.0)]) },
                { "type": "way", "ref": 103, "role": "inner",
                  "geometry": ring(100.0, 100.0, 300.0, 300.0) },
            ]
        }),
        way(
            10,
            ring(500.0, 500.0, 1500.0, 1500.0),
            json!({ "landuse": "residential" }),
        ),
        // A 200 m square building: 16% of D1.
        way(
            11,
            ring(1600.0, 100.0, 1800.0, 300.0),
            json!({ "building": "yes" }),
        ),
        way(
            12,
            ring(1520.0, 1520.0, 2020.0, 2020.0),
            json!({ "natural": "water", "name": "Test Lake" }),
        ),
        way(
            13,
            ring(0.0, 1500.0, 300.0, 2000.0),
            json!({ "landuse": "orchard" }),
        ),
        way(
            20,
            line(&[(980.0, -100.0), (1000.0, 1000.0), (1020.0, 2100.0)]),
            json!({ "waterway": "river", "name": "Test River" }),
        ),
        // A stream with another name is not the river.
        way(
            21,
            line(&[(1700.0, -100.0), (1700.0, 2100.0)]),
            json!({ "waterway": "river", "name": "Other Brook" }),
        ),
        way(
            30,
            line(&[(-100.0, 760.0), (2100.0, 760.0)]),
            json!({ "highway": "secondary", "ref": "99", "name": "Long Road" }),
        ),
        way(
            31,
            line(&[(1250.0, -100.0), (1250.0, 760.0)]),
            json!({ "highway": "tertiary", "name": "Mill Lane" }),
        ),
        way(
            32,
            line(&[(900.0, 1800.0), (1100.0, 1800.0)]),
            json!({ "highway": "footway", "bridge": "yes" }),
        ),
        node(
            40,
            1300.0,
            1100.0,
            json!({ "place": "town", "name": "Toy Town" }),
        ),
        node(
            41,
            1200.0,
            1200.0,
            json!({ "place": "square", "name": "Market Square" }),
        ),
        node(
            42,
            800.0,
            1300.0,
            json!({ "amenity": "townhall", "name": "Town Hall" }),
        ),
        node(
            43,
            700.0,
            600.0,
            json!({ "place": "neighbourhood", "name": "Old Quarter" }),
        ),
        // Would name C2 if places of worship were not left out.
        node(
            44,
            1200.0,
            600.0,
            json!({ "amenity": "place_of_worship", "place": "locality", "name": "Church Hill" }),
        ),
    ];
    json!({ "osm3s": { "timestamp_osm_base": "2026-12-01T00:00:00Z" }, "elements": elements })
        .to_string()
}

fn settings() -> Settings {
    Settings::parse(SETTINGS).expect("test settings load")
}

#[test]
fn every_formula_runs_end_to_end() {
    let built = build(&settings(), &toy_town()).expect("the map builds");
    let plan = &built.plan;
    let terrain: Vec<(&str, Terrain)> = plan
        .sectors
        .iter()
        .map(|s| (s.id.as_str(), s.terrain))
        .collect();
    use Terrain::*;
    #[rustfmt::skip]
    let expected = [
        ("A1", Woods), ("B1", Open), ("C1", Road), ("D1", Built),
        ("A2", Woods), ("B2", Built), ("C2", Built), ("D2", Road),
        ("A3", Open), ("B3", Built), ("C3", Built), ("D3", Open),
        ("A4", Broken), ("B4", Open), ("C4", Open), ("D4", Open),
    ];
    assert_eq!(terrain, expected);

    let a1 = &plan.sectors[0].cover;
    assert!((a1.woods - 0.84).abs() < 0.005, "A1 woods {}", a1.woods);
    assert!((plan.sectors[3].cover.building - 0.16).abs() < 0.005);
    assert!((plan.sectors[15].cover.water - 0.9216).abs() < 0.005);
    assert_eq!(plan.sectors[0].labels, [Woods, Broken]);
    assert_eq!(plan.sectors[4].labels, [Woods, Broken, Road]);

    assert_eq!(plan.river_edges, ["B1-C1", "B2-C2", "B3-C3", "B4-C4"]);
    assert_eq!(plan.crossings, ["B2-C2", "B4-C4"]);

    let names: Vec<&str> = plan.sectors.iter().map(|s| s.name.as_str()).collect();
    #[rustfmt::skip]
    assert_eq!(names, [
        "Test Wood", "Fields B1", "Mill Lane", "Houses D1",
        "Long Road", "Old Quarter", "Long Road", "Long Road",
        "Fields A3", "Houses B3", "Market Square", "Fields D3",
        "Rough ground A4", "Fields B4", "Fields C4", "Test Lake",
    ]);

    let approaches: Vec<(&str, &str, Vec<&str>)> = plan
        .approaches
        .iter()
        .map(|a| {
            (
                a.name.as_str(),
                a.edge.as_str(),
                a.sectors.iter().map(String::as_str).collect(),
            )
        })
        .collect();
    assert_eq!(
        approaches,
        [
            ("Mill Lane (N)", "north", vec!["C1"]),
            ("Road 99 (E)", "east", vec!["D2"]),
            ("South edge (S)", "south", vec!["A4", "B4", "C4", "D4"]),
            ("Road 99 (W)", "west", vec!["A2"]),
        ]
    );

    let pairs: Vec<(&str, Vec<&str>)> = plan
        .control_pairs
        .iter()
        .map(|p| {
            (
                p.name.as_str(),
                p.sectors.iter().map(String::as_str).collect(),
            )
        })
        .collect();
    assert_eq!(
        pairs,
        [
            ("Town centre", vec!["C2", "C3"]),
            ("Town hall", vec!["B2", "B3"])
        ]
    );
    assert!(
        plan.notes.iter().any(|n| n.starts_with("D4 is 92% water")),
        "{:?}",
        plan.notes
    );

    // The engine reads the map, river edges and crossings included.
    let map = Map::from_toml(&built.map).expect("the engine loads the map");
    assert!(map.link("B2", "C2").is_some_and(|l| l.crossing));
    assert_eq!(map.link("B3", "C3"), None);
    assert_eq!(map.link("C2", "C3").map(|l| l.crossing), Some(false));
    assert!(built.map.contains("Map data from OpenStreetMap"));
    assert!(built.svg.contains("Map data from OpenStreetMap"));
    // The map and report name the ODbL, as LICENSING.md says they do.
    let odbl = "https://opendatacommons.org/licenses/odbl/1-0/";
    assert!(built.map.lines().take(20).any(|l| l.contains(odbl)));
    assert!(built.report.lines().take(5).any(|l| l.contains(odbl)));
    assert!(
        built
            .report
            .contains("| C3 | Market Square | square (node 41) | built |")
    );
}

#[test]
fn the_rule_owners_choices_replace_the_formulas() {
    let text = format!(
        r#"{SETTINGS}
[choices]
crossings = ["B4-C4"]
control_pairs = [{{ name = "Square", sectors = ["C3", "D3"] }}]

[choices.sectors]
C3 = {{ name = "Rynek", terrain = "built" }}
D3 = {{ terrain = "broken" }}
"#
    );
    let settings = Settings::parse(&text).expect("settings with choices load");
    let built = build(&settings, &toy_town()).expect("the map builds");
    let plan = &built.plan;
    assert_eq!(plan.crossings, ["B4-C4"]);
    assert_eq!(plan.sectors[10].name, "Rynek");
    assert_eq!(plan.sectors[11].terrain, Terrain::Broken);
    assert!(plan.sectors[11].terrain_chosen);
    assert_eq!(plan.control_pairs.len(), 1);
    assert!(
        built
            .map
            .contains("# chosen by the rule owner.\n[[control_pairs]]")
    );
    let map = Map::from_toml(&built.map).expect("the engine loads the map");
    assert_eq!(
        map.link("B2", "C2"),
        None,
        "the chosen crossings replace M3's"
    );
}

#[test]
fn crossings_follow_the_chosen_river_edges() {
    // The rule owner ends the river after row 2, so the footbridge in row 4
    // no longer crosses it there. Either order of a pair works.
    let text = format!("{SETTINGS}\n[choices]\nriver_edges = [\"B1-C1\", \"C2-B2\"]\n");
    let settings = Settings::parse(&text).expect("settings with choices load");
    let built = build(&settings, &toy_town()).expect("the map builds");
    assert_eq!(built.plan.crossings, ["B2-C2"]);
    let map = Map::from_toml(&built.map).expect("the engine loads the map");
    assert_eq!(map.link("B4", "C4").map(|l| l.crossing), Some(false));
    assert!(map.link("B2", "C2").is_some_and(|l| l.crossing));
    assert_eq!(map.link("B1", "C1"), None);
}

#[test]
fn a_wrong_choice_is_reported_as_one() {
    let text = format!("{SETTINGS}\n[choices]\ncrossings = [\"A1-A2\"]\n");
    let settings = Settings::parse(&text).expect("settings with choices load");
    let err = build(&settings, &toy_town()).unwrap_err().to_string();
    assert!(
        err.contains("crossing A1-A2 does not cross the river"),
        "{err}"
    );
    assert!(err.contains("check them"), "{err}");
}

#[test]
fn choices_must_name_sectors_on_the_grid() {
    let text = format!("{SETTINGS}\n[choices.sectors]\nE9 = {{ name = \"Nowhere\" }}\n");
    let err = Settings::parse(&text).unwrap_err().to_string();
    assert!(err.contains("E9, which is not on the grid"), "{err}");
}

#[test]
fn the_query_asks_for_the_snapshot_and_the_area() {
    let q = overpass_query(&settings());
    assert!(q.starts_with("[out:json][timeout:300][date:\"2026-12-01T00:00:00Z\"][bbox:"));
    assert!(q.contains("way[highway];") && q.ends_with("out geom;\n"));
    // The box reaches past every corner of the grid by the margin.
    let [s, w, n, e] = settings().bbox();
    let utm = Utm { zone: 34 };
    for (x, y) in [(0.0, 0.0), (2000.0, 0.0), (0.0, 2000.0), (2000.0, 2000.0)] {
        let (lat, lon) = utm.inverse(400_000.0 + x, 5_500_000.0 - y);
        assert!(s < lat && lat < n && w < lon && lon < e);
    }
}
