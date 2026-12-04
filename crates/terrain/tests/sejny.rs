// SPDX-License-Identifier: AGPL-3.0-or-later
//! Loads the committed Sejny map, as the engine will, so a change to the
//! terrain format or to the map that breaks one or the other fails here.

use std::path::Path;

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
