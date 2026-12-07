// SPDX-License-Identifier: AGPL-3.0-or-later
//! The committed Sejny map's `preview.svg` must be well-formed XML. A
//! browser shows only an error in place of an SVG that isn't, and the
//! engine's replay page draws its map from this file's `land` group.

use std::path::Path;

#[test]
fn the_sejny_preview_is_well_formed_xml() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/map/sejny/preview.svg");
    let svg = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("data/map/sejny/preview.svg does not read: {e}"));
    let doc = roxmltree::Document::parse(&svg)
        .unwrap_or_else(|e| panic!("data/map/sejny/preview.svg is not well-formed XML: {e}"));
    assert_eq!(doc.root_element().tag_name().name(), "svg");
    assert!(
        doc.descendants().any(|n| n.attribute("id") == Some("land")),
        "the preview has no land group for the replay page to draw"
    );
}
