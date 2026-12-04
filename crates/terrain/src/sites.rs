// SPDX-License-Identifier: AGPL-3.0-or-later
//! Objectives and protected sites: `sites.toml`.
//!
//! The map builder writes the first list. After that the file belongs to
//! the rule owner, who can change a tier, remove a site or add one, and
//! the builder never overwrites it. A site's position is its MGRS grid
//! reference, so a site can be added by reading the reference off the
//! preview.

use serde::{Deserialize, Serialize};

use crate::{Error, Frame, Point, Result};

/// An objective, or a protected site that must be marked.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Site {
    pub name: String,
    /// What kind of site it is, such as `police station` or
    /// `road bridge over the Marycha`.
    pub kind: String,
    pub tier: Tier,
    /// Its MGRS reference, such as `34U FE 5374 9773`. The site stands in
    /// the middle of the square the reference names.
    pub grid_ref: String,
    /// Where it came from, such as `OpenStreetMap way 260509800`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<String>,
}

/// How much a site matters. Protected sites are never objectives.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tier {
    Primary,
    Secondary,
    Tertiary,
    /// Hospitals, places of worship, schools, cemeteries, memorials and
    /// the like: marked on every map, never objectives.
    Protected,
}

impl Tier {
    pub const ALL: [Tier; 4] = [
        Tier::Primary,
        Tier::Secondary,
        Tier::Tertiary,
        Tier::Protected,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Tier::Primary => "primary",
            Tier::Secondary => "secondary",
            Tier::Tertiary => "tertiary",
            Tier::Protected => "protected",
        }
    }
}

/// The file as TOML sees it: a list of `[[site]]` tables.
#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    #[serde(default)]
    site: Vec<Site>,
}

/// Reads `sites.toml`.
pub fn parse(text: &str) -> Result<Vec<Site>> {
    let file: File = toml::from_str(text).map_err(|e| Error::new(e.to_string()))?;
    Ok(file.site)
}

/// Writes `sites.toml`: the header, then the sites tier by tier, each
/// tier under a comment.
pub fn to_toml(header: &str, sites: &[Site]) -> String {
    let mut out = String::from(header);
    for tier in Tier::ALL {
        let of_tier: Vec<&Site> = sites.iter().filter(|s| s.tier == tier).collect();
        if of_tier.is_empty() {
            continue;
        }
        out.push_str(&format!("\n# {} ({})\n", tier_heading(tier), of_tier.len()));
        for site in of_tier {
            let file = File {
                site: vec![site.clone()],
            };
            out.push('\n');
            out.push_str(&toml::to_string(&file).expect("a site serializes"));
        }
    }
    out
}

fn tier_heading(tier: Tier) -> &'static str {
    match tier {
        Tier::Primary => "Primary objectives",
        Tier::Secondary => "Secondary objectives",
        Tier::Tertiary => "Tertiary objectives",
        Tier::Protected => "Protected sites: marked, never objectives",
    }
}

impl Frame {
    /// The point in the middle of the square a grid reference names. The
    /// reference may leave out the zone and band: see
    /// [`Frame::grid_square`].
    pub fn point_of(&self, grid_ref: &str) -> Result<Point> {
        let (e, n) = self.grid_square(grid_ref)?.center();
        Ok(self.from_utm(e, n))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sites_round_trip_grouped_by_tier() {
        let sites = vec![
            Site {
                name: "Szpital Powiatowy w Sejnach".into(),
                kind: "hospital".into(),
                tier: Tier::Protected,
                grid_ref: "34U FE 5370 9883".into(),
                sources: vec!["OpenStreetMap way 1".into()],
            },
            Site {
                name: "Urząd Miasta Sejny".into(),
                kind: "town hall".into(),
                tier: Tier::Primary,
                grid_ref: "34U FE 5359 9834".into(),
                sources: vec![],
            },
        ];
        let text = to_toml("# Sites.\n", &sites);
        assert!(text.starts_with(
            "# Sites.\n\n# Primary objectives (1)\n\n[[site]]\nname = \"Urząd Miasta Sejny\"\n"
        ));
        assert!(text.contains("# Protected sites: marked, never objectives (1)"));
        let back = parse(&text).expect("parses");
        assert_eq!(back, vec![sites[1].clone(), sites[0].clone()]);
        assert!(
            parse("[[site]]\nname = \"x\"\n").is_err(),
            "a site needs every field"
        );
    }

    #[test]
    fn grid_references_give_points() {
        let frame = Frame {
            utm_zone: 34,
            west_m: 648_000,
            south_m: 5_993_000,
            width_m: 10_000,
            height_m: 10_000,
            cell_m: 5,
        };
        assert_eq!(frame.point_of("34U FE 4800 9300").unwrap(), [50, 50]);
        assert_eq!(
            frame.point_of("34U FF 4987 0107").unwrap(),
            [18_750, 80_750]
        );
        assert!(frame.point_of("34U FE 4893 0").is_err());
    }
}
