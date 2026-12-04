// SPDX-License-Identifier: AGPL-3.0-or-later
//! BDOT10k, Poland's 1:10,000 topographic database: the map's land cover,
//! buildings, roads and paths, water, bridges, barriers, power lines,
//! landmarks and named places.
//!
//! GUGiK publishes it per county as a folder of shapefiles on the national
//! grid, PUWG 1992, one shapefile per class of object, such as `OT_BUBD_A`
//! for buildings. Its values are Polish words from the database's schema;
//! the tables below turn each one into the terrain package's terms.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use olive_drab_terrain::geo::{TransverseMercator, Utm};
use olive_drab_terrain::{
    Barrier, BarrierKind, Building, BuildingUse, Cover, Crossing, CrossingKind, EDGE_SLACK_DM,
    Features, Frame, Grid, HeightFrom, Landmark, LandmarkKind, Place, PlaceKind, PowerLine, Road,
    RoadKind, Surface, Voltage, WET, Water, WaterKind, Watercourse, WatercourseKind,
};

use crate::geom::{self, Cells, Pt, Rect};
use crate::shp::{Layer, Record};
use crate::{Error, Result};

/// Turns PUWG 1992 metres into map metres.
pub struct Reproject {
    utm: Utm,
    west: f64,
    south: f64,
}

impl Reproject {
    pub fn new(frame: &Frame) -> Reproject {
        Reproject {
            utm: frame.utm(),
            west: f64::from(frame.west_m),
            south: f64::from(frame.south_m),
        }
    }

    pub fn pt(&self, p: [f64; 2]) -> Pt {
        let (lat, lon) = TransverseMercator::PUWG_1992.inverse(p[0], p[1]);
        let (e, n) = self.utm.forward(lat, lon);
        Pt::new(e - self.west, n - self.south)
    }

    pub fn line(&self, part: &[[f64; 2]]) -> Vec<Pt> {
        part.iter().map(|p| self.pt(*p)).collect()
    }
}

/// A county's folder of BDOT10k shapefiles.
pub struct Package {
    /// Each layer's path without its extension, by layer name.
    files: BTreeMap<String, PathBuf>,
}

impl Package {
    /// Finds the shapefiles in a folder. BDOT10k names them like
    /// `PL.PZGiK.335.BDOT10k.2009__OT_BUBD_A.shp`; the layer's name is the
    /// part after the double underscore.
    pub fn open(dir: &Path) -> Result<Package> {
        let entries = std::fs::read_dir(dir)
            .map_err(|e| Error::new(format!("could not read {}: {e}", dir.display())))?;
        let mut files = BTreeMap::new();
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("shp") {
                continue;
            }
            let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            let name = stem.rsplit_once("__").map_or(stem, |(_, n)| n).to_string();
            files.insert(name, path.with_extension(""));
        }
        if !files.contains_key("OT_BUBD_A") {
            return Err(Error::new(format!(
                "{} holds no BDOT10k shapefiles (no OT_BUBD_A)",
                dir.display()
            )));
        }
        Ok(Package { files })
    }

    /// A layer's records in an area. A county without any object of a
    /// class has no file for it, so a missing layer is empty.
    pub fn layer(&self, name: &str, area: [f64; 4]) -> Result<Layer> {
        match self.files.get(name) {
            Some(path) => Layer::read(path, area),
            None => Ok(Layer {
                fields: Vec::new(),
                records: Vec::new(),
            }),
        }
    }
}

/// What the map builder takes from BDOT10k.
pub struct Topo {
    /// [`Cover`] codes, with [`WET`] on wet ground.
    pub cover: Grid<u8>,
    /// Everything but crossings from OpenStreetMap, and buildings' heights,
    /// which come from the surface model later.
    pub features: Features,
    /// Rivers and streams in map metres with their names, for naming the
    /// water a bridge crosses.
    pub watercourse_lines: Vec<(WatercourseKind, Option<String>, Vec<Pt>)>,
    /// Values the tables below did not know, and other things to check.
    pub notes: Vec<String>,
}

/// The land cover layers and their cover. They divide all the land
/// between them.
const LAND_COVER: [(&str, Cover); 10] = [
    ("OT_PTTR_A", Cover::Open),
    ("OT_PTUT_A", Cover::Orchard),
    ("OT_PTRK_A", Cover::Scrub),
    ("OT_PTLZ_A", Cover::Woods),
    ("OT_PTZB_A", Cover::Built),
    ("OT_PTNZ_A", Cover::Paved),
    ("OT_PTPL_A", Cover::Paved),
    ("OT_PTKM_A", Cover::Paved),
    ("OT_PTSO_A", Cover::Pit),
    ("OT_PTWZ_A", Cover::Pit),
];

/// Counts values the tables do not know, for the report.
#[derive(Default)]
struct Unknown(BTreeMap<(String, String, String), usize>);

impl Unknown {
    fn add(&mut self, layer: &str, value: &str, taken_as: &str) {
        *self
            .0
            .entry((layer.to_string(), value.to_string(), taken_as.to_string()))
            .or_default() += 1;
    }

    fn notes(self) -> Vec<String> {
        self.0
            .into_iter()
            .map(|((layer, value, taken), n)| {
                format!("{layer}: \"{value}\" is not in the builder's tables ({n} times); taken as {taken}")
            })
            .collect()
    }
}

fn building_use(fobud: &str, unknown: &mut Unknown) -> BuildingUse {
    match fobud {
        "budynki mieszkalne" => BuildingUse::Residential,
        "budynki produkcyjne, usługowe i gospodarcze dla rolnictwa" => BuildingUse::Farm,
        "budynki transportu i łączności" => BuildingUse::Transport,
        "budynki handlowo-usługowe" => BuildingUse::Commercial,
        "budynki przemysłowe" => BuildingUse::Industrial,
        "budynki biurowe" => BuildingUse::Office,
        "zbiorniki, silosy i budynki magazynowe" => BuildingUse::Storage,
        "budynki oświaty, nauki i kultury oraz budynki sportowe" => BuildingUse::Education,
        "budynki szpitali i inne budynki opieki zdrowotnej" => BuildingUse::Health,
        "budynki hotelowe" | "budynki zakwaterowania turystycznego pozostałe" => {
            BuildingUse::Hotel
        }
        "pozostałe budynki niemieszkalne" => BuildingUse::Other,
        other => {
            unknown.add("OT_BUBD_A FOBUD", other, "other");
            BuildingUse::Other
        }
    }
}

fn road_kind(klasa: &str, unknown: &mut Unknown) -> RoadKind {
    match klasa {
        "autostrada" | "droga ekspresowa" | "droga główna ruchu przyśpieszonego" => {
            RoadKind::Trunk
        }
        "droga główna" => RoadKind::Main,
        "droga zbiorcza" => RoadKind::Collector,
        "droga lokalna" => RoadKind::Local,
        "droga dojazdowa" => RoadKind::Access,
        "droga wewnętrzna" => RoadKind::Internal,
        other => {
            unknown.add("OT_SKJZ_L KLASA_DROG", other, "internal");
            RoadKind::Internal
        }
    }
}

fn surface(material: &str, layer: &str, unknown: &mut Unknown) -> Surface {
    match material {
        "masa bitumiczna"
        | "beton"
        | "płyty betonowe"
        | "kostka prefabrykowana"
        | "kostka kamienna"
        | "bruk"
        | "płyty kamienne"
        | "masa bitumiczna i beton" => Surface::Paved,
        "żwir" | "tłuczeń" => Surface::Gravel,
        "grunt naturalny" | "grunt naturalny lub nieulepszony" => Surface::Dirt,
        "" => Surface::Unknown,
        other => {
            unknown.add(layer, other, "unknown surface");
            Surface::Unknown
        }
    }
}

/// True for BDOT10k's "on a bridge" position.
fn on_bridge(polozenie: &str) -> bool {
    polozenie.starts_with("ponad powierzchnią") || polozenie == "nad powierzchnią"
}

/// Metres to decimetres, for a positive width or height.
fn dm(m: Option<f64>) -> Option<u16> {
    m.filter(|v| *v > 0.0)
        .map(|v| (v * 10.0).round().min(f64::from(u16::MAX)) as u16)
}

/// The name of a street: its kind when not a plain street, its first
/// name and its main name, such as `rondo Adama Mickiewicza`.
fn street_name(cecha: &str, main: &str, first: &str, road_name: &str) -> Option<String> {
    if main.is_empty() {
        return (!road_name.is_empty()).then(|| road_name.to_string());
    }
    let parts: Vec<&str> = [cecha, first, main]
        .into_iter()
        .filter(|p| !p.is_empty() && *p != "ul.")
        .collect();
    Some(parts.join(" "))
}

fn nonempty(s: &str) -> Option<String> {
    (!s.is_empty()).then(|| s.to_string())
}

/// A stretch's road numbers. BDOT10k joins the numbers of roads sharing a
/// stretch with `|`; the package lists them most important first, joined
/// with `;` as OpenStreetMap does: `16;653`.
fn road_numbers(s: &str) -> Option<String> {
    let mut numbers: Vec<&str> = s
        .split('|')
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .collect();
    numbers.sort_by_key(|n| (crate::sites::road_rank(n), n.len(), *n));
    numbers.dedup();
    (!numbers.is_empty()).then(|| numbers.join(";"))
}

/// Reads every layer the map uses.
pub fn read(dir: &Path, frame: &Frame, national_bbox: [f64; 4]) -> Result<Topo> {
    let package = Package::open(dir)?;
    let b = national_bbox;
    let area = [b[0] - 200.0, b[1] - 200.0, b[2] + 200.0, b[3] + 200.0];
    let rp = Reproject::new(frame);
    let cells = Cells {
        columns: frame.columns(),
        rows: frame.rows(),
        cell: f64::from(frame.cell_m),
    };
    let rect = Rect {
        x0: 0.0,
        y0: 0.0,
        x1: f64::from(frame.width_m),
        y1: f64::from(frame.height_m),
    };
    let slack = f64::from(EDGE_SLACK_DM) / 10.0;
    let near = Rect {
        x0: -slack,
        y0: -slack,
        x1: rect.x1 + slack,
        y1: rect.y1 + slack,
    };
    let mut cover = Grid::filled(cells.columns, cells.rows, Cover::None.code());
    let mut unknown = Unknown::default();
    let mut notes = Vec::new();
    let mut f = Features::default();
    let rings = |r: &Record| -> Vec<Vec<Pt>> { r.parts.iter().map(|p| rp.line(p)).collect() };
    let lines = |r: &Record| -> Vec<Vec<olive_drab_terrain::Point>> {
        r.parts
            .iter()
            .flat_map(|p| geom::clip_line(&rp.line(p), rect))
            .map(|l| geom::dm_line(&l))
            .filter(|l| l.len() >= 2)
            .collect()
    };
    let point = |r: &Record| -> Option<Pt> {
        let p = rp.pt(*r.parts.first()?.first()?);
        rect.contains(p).then_some(p)
    };

    // Land cover. The layers divide the land, so their order does not
    // matter.
    for (name, c) in LAND_COVER {
        let layer = package.layer(name, area)?;
        for r in &layer.records {
            cells.fill(&rings(r), |col, row| cover.set(col, row, c.code()));
        }
    }

    // Water areas, and the named ones' labels.
    let water = package.layer("OT_PTWP_A", area)?;
    let (kind_f, name_f) = (water.field("RODZAJ")?, water.field("NAZWA")?);
    // For each name: total cells, and the largest area's cells.
    type Filled = Vec<(usize, usize)>;
    let mut named: BTreeMap<(String, WaterKind), (usize, Filled)> = BTreeMap::new();
    for r in &water.records {
        let (c, kind) = match r.get(kind_f) {
            "woda płynąca" => (Cover::River, WaterKind::River),
            "woda stojąca" => (Cover::Lake, WaterKind::Lake),
            other => {
                unknown.add("OT_PTWP_A RODZAJ", other, "a lake");
                (Cover::Lake, WaterKind::Lake)
            }
        };
        let mut filled = Vec::new();
        cells.fill(&rings(r), |col, row| {
            cover.set(col, row, c.code());
            filled.push((col, row));
        });
        let name = r.get(name_f);
        if !name.is_empty() && !filled.is_empty() {
            let entry = named.entry((name.to_string(), kind)).or_default();
            entry.0 += filled.len();
            if filled.len() > entry.1.len() {
                entry.1 = filled;
            }
        }
    }
    for ((name, kind), (count, largest)) in named {
        let n = largest.len() as f64;
        let mean = largest.iter().fold(Pt::default(), |m, (c, r)| {
            let p = cells.center(*c, *r);
            Pt::new(m.x + p.x / n, m.y + p.y / n)
        });
        let label = largest
            .iter()
            .map(|(c, r)| cells.center(*c, *r))
            .min_by(|a, b| a.dist(mean).total_cmp(&b.dist(mean)))
            .unwrap_or(mean);
        f.waters.push(Water {
            name,
            kind,
            at: label.dm(),
            area_m2: (count as f64 * cells.cell * cells.cell) as u32,
        });
    }

    // Rivers and streams as lines, and drainage ditches.
    let mut watercourse_lines = Vec::new();
    let courses = package.layer("OT_SWRS_L", area)?;
    let (kind_f, name_f, width_f, pos_f, geom_f) = (
        courses.field("RODZAJ")?,
        courses.field("NAZWA")?,
        courses.field("SZEROKOSC")?,
        courses.field("POLOZENIE")?,
        courses.field("CECHA_GEOM")?,
    );
    for r in &courses.records {
        // Lines BDOT10k draws through lakes to join up its river network.
        if r.get(geom_f) == "sztuczny łącznik" {
            continue;
        }
        let kind = match r.get(kind_f) {
            "rzeka" => WatercourseKind::River,
            "strumień, potok lub struga" => WatercourseKind::Stream,
            other => {
                unknown.add("OT_SWRS_L RODZAJ", other, "a stream");
                WatercourseKind::Stream
            }
        };
        let underground = r.get(pos_f) == "pod powierzchnią";
        let name = nonempty(r.get(name_f));
        for part in &r.parts {
            let line = rp.line(part);
            // A river too narrow to be drawn as an area still blocks the
            // way: trace it into the cover raster.
            if kind == WatercourseKind::River && !underground {
                cells.trace(&line, |col, row| {
                    if Cover::from_code(cover.get(col, row)) != Some(Cover::Lake) {
                        cover.set(col, row, Cover::River.code());
                    }
                });
            }
            watercourse_lines.push((kind, name.clone(), line));
        }
        for points in lines(r) {
            f.watercourses.push(Watercourse {
                kind,
                name: name.clone(),
                width_dm: dm(r.number(width_f)),
                underground,
                points,
            });
        }
    }
    let ditches = package.layer("OT_SWRM_L", area)?;
    let (width_f, pos_f) = (ditches.field("SZEROKOSC")?, ditches.field("POLOZENIE")?);
    for r in &ditches.records {
        for points in lines(r) {
            f.watercourses.push(Watercourse {
                kind: WatercourseKind::Ditch,
                name: None,
                width_dm: dm(r.number(width_f)),
                underground: r.get(pos_f) == "pod powierzchnią",
                points,
            });
        }
    }

    // Buildings, drawn over the land cover.
    let buildings = package.layer("OT_BUBD_A", area)?;
    let (use_f, storeys_f, name_f) = (
        buildings.field("FOBUD")?,
        buildings.field("LICZ_KONDY")?,
        buildings.field("NAZWA")?,
    );
    for r in &buildings.records {
        let outline = rings(r);
        cells.fill(&outline, |col, row| {
            cover.set(col, row, Cover::Building.code())
        });
        let keep = rect.contains(geom::center(&outline))
            && outline.iter().flatten().all(|p| near.contains(*p));
        if !keep {
            continue;
        }
        f.buildings.push(Building {
            rings: outline.iter().map(|ring| geom::dm_line(ring)).collect(),
            usage: building_use(r.get(use_f), &mut unknown),
            storeys: r
                .number(storeys_f)
                .filter(|n| *n >= 1.0)
                .map(|n| n.min(255.0) as u8),
            // Set from the surface model once the heights are read.
            height_dm: 0,
            height_from: HeightFrom::Storeys,
            name: nonempty(r.get(name_f)),
        });
    }

    // Marsh, bog and reeds wet the ground under whatever covers it.
    for name in ["OT_OIMK_A", "OT_OISZ_A"] {
        let layer = package.layer(name, area)?;
        for r in &layer.records {
            cells.fill(&rings(r), |col, row| {
                let code = cover.get(col, row);
                let dry =
                    Cover::from_code(code).is_some_and(|c| !c.is_water() && c != Cover::Building);
                if dry {
                    cover.set(col, row, code | WET);
                }
            });
        }
    }

    // Roads: each carriageway as BDOT10k draws it.
    let roads = package.layer("OT_SKJZ_L", area)?;
    let fields = [
        "KLASA_DROG",
        "MATE_NAWIE",
        "SZER_NAWIE",
        "POLOZENIE",
        "NUMER_DROG",
    ]
    .map(|n| roads.field(n));
    let [klasa_f, mat_f, width_f, pos_f, number_f] = fields;
    let (klasa_f, mat_f, width_f, pos_f, number_f) =
        (klasa_f?, mat_f?, width_f?, pos_f?, number_f?);
    let (cecha_f, main_f, first_f, road_name_f) = (
        roads.field("ULI_CECHA")?,
        roads.field("ULI_NAZW_1")?,
        roads.field("ULI_NAZW_2")?,
        roads.field("NAZWA_DROG")?,
    );
    for r in &roads.records {
        let kind = road_kind(r.get(klasa_f), &mut unknown);
        let surface = surface(r.get(mat_f), "OT_SKJZ_L MATE_NAWIE", &mut unknown);
        let name = street_name(
            r.get(cecha_f),
            r.get(main_f),
            r.get(first_f),
            r.get(road_name_f),
        );
        for points in lines(r) {
            f.roads.push(Road {
                kind,
                surface,
                width_dm: dm(r.number(width_f)),
                bridge: on_bridge(r.get(pos_f)),
                name: name.clone(),
                number: road_numbers(r.get(number_f)),
                points,
            });
        }
    }
    // Paths, alleys and cycle paths.
    let paths = package.layer("OT_SKRP_L", area)?;
    let (kind_f, mat_f, width_f, pos_f) = (
        paths.field("RODZAJ")?,
        paths.field("MATE_NAWIE")?,
        paths.field("SZEROKOSC")?,
        paths.field("POLOZENIE")?,
    );
    for r in &paths.records {
        let kind = match r.get(kind_f) {
            "aleja lub pasaż" => RoadKind::Alley,
            "droga dla rowerów" => RoadKind::Cycleway,
            "ścieżka" => RoadKind::Path,
            other => {
                unknown.add("OT_SKRP_L RODZAJ", other, "a path");
                RoadKind::Path
            }
        };
        let surface = surface(r.get(mat_f), "OT_SKRP_L MATE_NAWIE", &mut unknown);
        for points in lines(r) {
            f.roads.push(Road {
                kind,
                surface,
                width_dm: dm(r.number(width_f)),
                bridge: on_bridge(r.get(pos_f)),
                name: None,
                number: None,
                points,
            });
        }
    }

    // Lines of plants: forest rides, tree rows and hedges.
    let plants = package.layer("OT_OIPR_L", area)?;
    let kind_f = plants.field("RODZAJ")?;
    for r in &plants.records {
        let barrier = match r.get(kind_f) {
            "linia oddziałowa" => None,
            "rząd drzew" => Some(BarrierKind::TreeRow),
            "pas krzewów lub żywopłot" => Some(BarrierKind::Hedge),
            other => {
                unknown.add("OT_OIPR_L RODZAJ", other, "left out");
                continue;
            }
        };
        for points in lines(r) {
            match barrier {
                Some(kind) => f.barriers.push(Barrier {
                    kind,
                    height_dm: None,
                    points,
                }),
                None => f.roads.push(Road {
                    kind: RoadKind::Ride,
                    surface: Surface::Dirt,
                    width_dm: None,
                    bridge: false,
                    name: None,
                    number: None,
                    points,
                }),
            }
        }
    }
    // Walls, banks and cuttings.
    for (name, height_field) in [
        ("OT_BUUO_L", None),
        ("OT_BUZM_L", Some("WYSOKOSC")),
        ("OT_RTLW_L", None),
        ("OT_OIOR_L", None),
    ] {
        let layer = package.layer(name, area)?;
        if layer.records.is_empty() {
            continue;
        }
        let kind_f = layer.field("RODZAJ")?;
        let height_f = height_field.map(|h| layer.field(h)).transpose()?;
        for r in &layer.records {
            let kind = match (name, r.get(kind_f)) {
                ("OT_BUUO_L", "ściana oporowa") | ("OT_OIOR_L", "mur historyczny") => {
                    BarrierKind::Wall
                }
                ("OT_BUZM_L", "nasyp") => BarrierKind::Embankment,
                ("OT_BUZM_L", "fosa sucha lub wykop") => BarrierKind::Cutting,
                ("OT_BUZM_L", "wał przeciwpowodziowy lub grobla") => BarrierKind::Levee,
                ("OT_RTLW_L", "skarpa") => BarrierKind::Escarpment,
                // Contour lines, groynes and piers.
                ("OT_RTLW_L", "poziomica")
                | ("OT_BUUO_L", "ostroga")
                | ("OT_OIOR_L", "pomost lub molo") => continue,
                (layer, other) => {
                    unknown.add(&format!("{layer} RODZAJ"), other, "left out");
                    continue;
                }
            };
            for points in lines(r) {
                f.barriers.push(Barrier {
                    kind,
                    height_dm: height_f.and_then(|h| dm(r.number(h))),
                    points,
                });
            }
        }
    }

    // Power lines.
    let power = package.layer("OT_SULN_L", area)?;
    let kind_f = power.field("RODZAJ")?;
    for r in &power.records {
        let voltage = match r.get(kind_f) {
            "linia elektroenergetyczna średniego napięcia" => Voltage::Medium,
            "linia elektroenergetyczna wysokiego napięcia"
            | "linia elektroenergetyczna najwyższego napięcia" => Voltage::High,
            other => {
                unknown.add("OT_SULN_L RODZAJ", other, "medium voltage");
                Voltage::Medium
            }
        };
        for points in lines(r) {
            f.power_lines.push(PowerLine { voltage, points });
        }
    }

    // Towers, masts and chimneys; shrines, monuments, graves and wells.
    let towers = package.layer("OT_BUWT_P", area)?;
    let (kind_f, height_f) = (towers.field("RODZAJ")?, towers.field("WYSOKOSC")?);
    for r in &towers.records {
        let kind = match r.get(kind_f) {
            "słup energetyczny" => LandmarkKind::Pylon,
            "maszt lub wieża telekomunikacyjna" => LandmarkKind::Mast,
            "komin" => LandmarkKind::Chimney,
            "wieża obserwacyjna" => LandmarkKind::Tower,
            other => {
                unknown.add("OT_BUWT_P RODZAJ", other, "left out");
                continue;
            }
        };
        if let Some(p) = point(r) {
            f.landmarks.push(Landmark {
                kind,
                height_dm: dm(r.number(height_f)),
                name: None,
                at: p.dm(),
            });
        }
    }
    let objects = package.layer("OT_OIOR_P", area)?;
    let (kind_f, name_f) = (objects.field("RODZAJ")?, objects.field("NAZWA")?);
    for r in &objects.records {
        let kind = match r.get(kind_f) {
            "figura, kapliczka lub krzyż" => LandmarkKind::Shrine,
            "pomnik" => LandmarkKind::Monument,
            "odosobniona mogiła" => LandmarkKind::Grave,
            "studnia głębinowa" => LandmarkKind::Well,
            "fontanna" => LandmarkKind::Fountain,
            "wodowskaz" => continue,
            other => {
                unknown.add("OT_OIOR_P RODZAJ", other, "left out");
                continue;
            }
        };
        if let Some(p) = point(r) {
            f.landmarks.push(Landmark {
                kind,
                height_dm: None,
                name: nonempty(r.get(name_f)),
                at: p.dm(),
            });
        }
    }

    // Bridges and footbridges.
    let crossings = package.layer("OT_BUIN_L", area)?;
    let (kind_f, load_f, width_f, name_f, id_f) = (
        crossings.field("RODZAJ")?,
        crossings.field("NOSNOSC")?,
        crossings.field("SZEROKOSC")?,
        crossings.field("NAZWA")?,
        crossings.field("LOKALNYID")?,
    );
    for r in &crossings.records {
        let kind = match r.get(kind_f) {
            "most" => CrossingKind::Bridge,
            "kładka" => CrossingKind::Footbridge,
            // Crossings for animals over or under a road.
            "przejście dla zwierząt" => continue,
            other => {
                unknown.add("OT_BUIN_L RODZAJ", other, "left out");
                continue;
            }
        };
        for points in lines(r) {
            f.crossings.push(Crossing {
                kind,
                capacity_t: r
                    .number(load_f)
                    .filter(|t| *t > 0.0)
                    .map(|t| t.round() as u16),
                width_dm: dm(r.number(width_f)),
                name: nonempty(r.get(name_f)),
                points,
                source: format!("BDOT10k OT_BUIN_L {}", r.get(id_f)),
            });
        }
    }

    // Named places.
    let places = package.layer("OT_ADMS_P", area)?;
    let (name_f, kind_f, people_f) = (
        places.field("NAZWA")?,
        places.field("RODZAJ")?,
        places.field("LICZ_MIESZ")?,
    );
    for r in &places.records {
        let kind = match r.get(kind_f) {
            "miasto" => PlaceKind::Town,
            "część miasta" => PlaceKind::TownPart,
            "wieś" => PlaceKind::Village,
            "część wsi" | "przysiółek" | "przysiółek wsi" => PlaceKind::VillagePart,
            "kolonia" | "kolonia wsi" => PlaceKind::Colony,
            "osada" | "osada leśna" | "osada wsi" | "osada leśna wsi" | "osiedle"
            | "osiedle wsi" | "leśniczówka" | "gajówka" => PlaceKind::Settlement,
            other => {
                unknown.add("OT_ADMS_P RODZAJ", other, "a settlement");
                PlaceKind::Settlement
            }
        };
        if let Some(p) = point(r) {
            f.places.push(Place {
                name: r.get(name_f).to_string(),
                kind,
                population: r.number(people_f).filter(|n| *n > 0.0).map(|n| n as u32),
                at: p.dm(),
            });
        }
    }

    // Railways are not mapped yet; say so if the map has any.
    let rail = package.layer("OT_SKTR_L", area)?;
    let rail_m: f64 = rail
        .records
        .iter()
        .flat_map(|r| r.parts.iter())
        .flat_map(|p| geom::clip_line(&rp.line(p), rect))
        .map(|l| geom::length(&l))
        .sum();
    if rail_m > 0.0 {
        notes.push(format!(
            "The map has {:.1} km of railway track, which the terrain package does not hold yet.",
            rail_m / 1000.0
        ));
    }

    let none = cover
        .cells
        .iter()
        .filter(|c| **c == Cover::None.code())
        .count();
    if none > 0 {
        notes.push(format!(
            "{none} cells ({:.2} square km) have no land cover: the county's package does not reach them.",
            none as f64 * cells.cell * cells.cell / 1e6
        ));
    }
    notes.extend(unknown.notes());
    Ok(Topo {
        cover,
        features: f,
        watercourse_lines,
        notes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_turn_into_terms() {
        let mut unknown = Unknown::default();
        assert_eq!(
            building_use("budynki mieszkalne", &mut unknown),
            BuildingUse::Residential
        );
        assert_eq!(
            road_kind("droga zbiorcza", &mut unknown),
            RoadKind::Collector
        );
        assert_eq!(
            surface("kostka kamienna", "t", &mut unknown),
            Surface::Paved
        );
        assert_eq!(surface("", "t", &mut unknown), Surface::Unknown);
        assert!(unknown.0.is_empty());
        assert_eq!(
            building_use("budynki nowe", &mut unknown),
            BuildingUse::Other
        );
        assert_eq!(unknown.notes().len(), 1);
        assert!(on_bridge("ponad powierzchnią gruntu poziom 1"));
        assert!(!on_bridge("na powierzchni gruntu"));
        assert_eq!(dm(Some(3.5)), Some(35));
        assert_eq!(dm(Some(0.0)), None);
    }

    #[test]
    fn streets_are_named_as_people_say_them() {
        assert_eq!(
            street_name("ul.", "Mickiewicza", "Adama", ""),
            Some("Adama Mickiewicza".into())
        );
        assert_eq!(street_name("ul.", "Maja", "1", ""), Some("1 Maja".into()));
        assert_eq!(
            street_name("rondo", "Papieża", "", ""),
            Some("rondo Papieża".into())
        );
        assert_eq!(
            street_name("", "", "", "Leśna Droga"),
            Some("Leśna Droga".into())
        );
        assert_eq!(street_name("", "", "", ""), None);
        assert_eq!(
            road_numbers("102245B|1176B|16|653"),
            Some("16;653;1176B;102245B".into())
        );
        assert_eq!(road_numbers("653"), Some("653".into()));
        assert_eq!(road_numbers(""), None);
    }

    #[test]
    fn the_national_grid_lands_on_the_map() {
        let frame = Frame {
            utm_zone: 34,
            west_m: 648_000,
            south_m: 5_993_000,
            width_m: 10_000,
            height_m: 10_000,
            cell_m: 5,
        };
        // Sejny's town point: PUWG 1992 784225.0, 702232.4 is UTM 34
        // 653615.6, 5997837.1.
        let p = Reproject::new(&frame).pt([784_225.0, 702_232.4]);
        assert!(p.dist(Pt::new(5_615.6, 4_837.1)) < 0.5, "{p:?}");
    }
}
