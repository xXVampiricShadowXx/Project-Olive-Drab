// SPDX-License-Identifier: AGPL-3.0-or-later
//! Loads the committed Sejny map, as the engine will, so a change to the
//! terrain format or to the map that breaks one or the other fails here.

use std::path::Path;

use olive_drab_terrain::query::{EYE_M, Obstacle, Thing};
use olive_drab_terrain::{Cover, CrossingKind, PlaceKind, Terrain, Tier};

fn sejny() -> Terrain {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/map/sejny");
    Terrain::load(&dir).unwrap_or_else(|e| panic!("data/map/sejny does not load: {e}"))
}

#[test]
fn the_sejny_map_loads_and_reads_true() {
    let t = sejny();
    let f = *t.frame();
    assert_eq!((f.width_m, f.height_m, f.cell_m), (10_000, 10_000, 5));

    // The town's point lies on built-up land, about 130 m above sea level.
    let town = t
        .features
        .places
        .iter()
        .find(|p| p.kind == PlaceKind::Town)
        .expect("the map has a town");
    assert_eq!(town.name, "Sejny");
    assert_eq!(f.grid_ref(town.at, 2), "34U FE 53 98");
    let (cover, _) = t.cover_at(town.at).expect("on the map");
    assert!(
        matches!(cover, Cover::Built | Cover::Paved | Cover::Building),
        "{cover:?}"
    );
    let ground = t.ground_m(town.at).expect("on the map");
    assert!((120.0..150.0).contains(&ground), "{ground}");

    // Lake Sejny is water.
    let lake = t
        .features
        .waters
        .iter()
        .find(|w| w.name == "Sejny")
        .expect("Lake Sejny is named");
    assert_eq!(t.cover_at(lake.at).map(|(c, _)| c), Some(Cover::Lake));

    // The river Marycha runs through the map, with bridges over it.
    assert!(
        t.features
            .watercourses
            .iter()
            .any(|w| w.name.as_deref() == Some("Marycha"))
    );
    let bridges = t
        .features
        .crossings
        .iter()
        .filter(|c| c.kind == CrossingKind::Bridge)
        .count();
    assert!(bridges >= 5, "{bridges} bridges");

    // Every tier has sites, and each site is on the map.
    for tier in Tier::ALL {
        assert!(t.sites.iter().any(|s| s.tier == tier), "no {tier:?} sites");
    }
    for s in &t.sites {
        let p = f.point_of(&s.grid_ref).expect("checked by load");
        assert!(f.contains(p), "{} is off the map", s.name);
    }
}

#[test]
fn the_sejny_ground_answers_questions() {
    let t = sejny();
    let f = *t.frame();
    let point = |reference: &str| f.point_of(reference).expect("a reference on the map");

    // A point in Lake Sejny is in the lake of that name.
    let lake = t
        .features
        .waters
        .iter()
        .find(|w| w.name == "Sejny")
        .expect("Lake Sejny is named");
    let here = t.here(lake.at).expect("on the map");
    assert_eq!(here.cover, Cover::Lake);
    assert_eq!(here.water.map(|w| w.name.as_str()), Some("Sejny"));

    // The county office is a building, and a primary objective.
    let office = t.here(point("FE 5374 9773")).expect("on the map");
    assert!(office.building.is_some());
    let site = office.sites.first().expect("a site is near");
    assert!(site.distance_m < 10.0, "{}", site.distance_m);
    assert!(
        matches!(site.thing, Thing::Site(s) if s.tier == Tier::Primary && s.kind == "county office")
    );

    // From the hill east of town to the hill south-west of it, the line
    // crosses trunk road 16 and the Marycha, and each hill sees the other
    // across the valley.
    let (hill_166, hill_150) = (point("FE 5771 9728"), point("FE 5281 9574"));
    let line = t.between(hill_166, hill_150).expect("on the map");
    assert!((line.profile.length_m - 5_136.0).abs() < 1.0);
    assert!(
        line.crossed
            .iter()
            .any(|c| matches!(c.thing, Thing::Road(r) if r.number.as_deref() == Some("16")))
    );
    assert!(
        line.crossed.iter().any(
            |c| matches!(c.thing, Thing::Watercourse(w) if w.name.as_deref() == Some("Marycha"))
        )
    );
    assert!(line.profile.sight(EYE_M, EYE_M).is_clear());
    let back = t
        .sight(hill_150, hill_166, EYE_M, EYE_M)
        .expect("on the map");
    assert!(back.is_clear());

    // From the hill into the middle of town, houses are in the way.
    let town = t
        .sight(hill_150, point("FE 5374 9773"), EYE_M, EYE_M)
        .expect("on the map");
    assert!(!town.is_clear());
    assert!(town.blocked.iter().any(|o| o.what == Obstacle::Building));
}
