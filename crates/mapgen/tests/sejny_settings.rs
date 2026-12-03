// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Sejny settings file loads, and its grid covers the town.

use std::path::Path;

use olive_drab_mapgen::overpass_query;
use olive_drab_mapgen::settings::Settings;

#[test]
fn the_sejny_settings_load_and_cover_the_town() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/map/sejny/settings.toml");
    let settings = Settings::load(&path).expect("data/map/sejny/settings.toml loads");
    let g = &settings.grid;
    let (width, height) = settings.size_m();
    // Sejny's point in OpenStreetMap (node 31519394): 54.105725 N,
    // 23.3496591 E. It lies within one sector of the grid's middle.
    let (e, n) = settings.utm().forward(54.105725, 23.3496591);
    let (mid_e, mid_n) = (g.west + width / 2.0, g.north - height / 2.0);
    assert!((e - mid_e).abs() < g.sector_m, "easting {e}");
    assert!((n - mid_n).abs() < g.sector_m, "northing {n}");
    assert!(overpass_query(&settings).contains("[date:\"2026-12-01T00:00:00Z\"]"));
}
