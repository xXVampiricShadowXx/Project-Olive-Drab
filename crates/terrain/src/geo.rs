// SPDX-License-Identifier: AGPL-3.0-or-later
//! Map projections: latitude and longitude to grid metres and back, and
//! MGRS references.
//!
//! Every map is laid on the UTM grid, in metres, which is the grid MGRS
//! references use. Map data comes in other grids too: OpenStreetMap gives
//! WGS 84 latitude and longitude, and Poland's surveying office (GUGiK)
//! uses the national grid PUWG 1992 (EPSG:2180). Both UTM and PUWG 1992
//! are transverse Mercator projections, so one [`TransverseMercator`]
//! covers them.
//!
//! The formulas are Krüger's series to the fourth order in the third
//! flattening, with the coefficients from C. F. F. Karney, "Transverse
//! Mercator with an accuracy of a few nanometers" (2011). Within 500 km of
//! the central meridian they agree with PROJ to well under a millimetre.
//! Only the northern hemisphere is supported. WGS 84 and the European datum ETRS89
//! that GUGiK uses differ by well under a metre here, which no map data
//! is accurate to, so they are treated as one.

use crate::{Error, Result};

/// The semi-major axis shared by WGS 84 and GRS 80, in metres.
const A: f64 = 6_378_137.0;
/// WGS 84 flattening.
pub const WGS84_FLATTENING: f64 = 1.0 / 298.257_223_563;
/// GRS 80 flattening, the ellipsoid of ETRS89 and PUWG 1992.
pub const GRS80_FLATTENING: f64 = 1.0 / 298.257_222_101;

/// A transverse Mercator projection.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TransverseMercator {
    /// Central meridian, in degrees east.
    pub lon0: f64,
    /// Scale on the central meridian.
    pub k0: f64,
    /// False easting, in metres.
    pub false_easting: f64,
    /// False northing, in metres.
    pub false_northing: f64,
    /// The ellipsoid's flattening.
    pub flattening: f64,
}

/// One UTM zone in the northern hemisphere.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Utm {
    pub zone: u8,
}

/// The series constants, which depend only on the ellipsoid.
struct Series {
    big_a: f64,
    alpha: [f64; 4],
    beta: [f64; 4],
    delta: [f64; 4],
    root: f64,
}

fn series(f: f64) -> Series {
    let n = f / (2.0 - f);
    let (n2, n3, n4) = (n * n, n * n * n, n * n * n * n);
    Series {
        big_a: A / (1.0 + n) * (1.0 + n2 / 4.0 + n4 / 64.0),
        alpha: [
            n / 2.0 - 2.0 * n2 / 3.0 + 5.0 * n3 / 16.0 + 41.0 * n4 / 180.0,
            13.0 * n2 / 48.0 - 3.0 * n3 / 5.0 + 557.0 * n4 / 1440.0,
            61.0 * n3 / 240.0 - 103.0 * n4 / 140.0,
            49_561.0 * n4 / 161_280.0,
        ],
        beta: [
            n / 2.0 - 2.0 * n2 / 3.0 + 37.0 * n3 / 96.0 - n4 / 360.0,
            n2 / 48.0 + n3 / 15.0 - 437.0 * n4 / 1440.0,
            17.0 * n3 / 480.0 - 37.0 * n4 / 840.0,
            4397.0 * n4 / 161_280.0,
        ],
        delta: [
            2.0 * n - 2.0 * n2 / 3.0 - 2.0 * n3 + 116.0 * n4 / 45.0,
            7.0 * n2 / 3.0 - 8.0 * n3 / 5.0 - 227.0 * n4 / 45.0,
            56.0 * n3 / 15.0 - 136.0 * n4 / 35.0,
            4279.0 * n4 / 630.0,
        ],
        root: 2.0 * n.sqrt() / (1.0 + n),
    }
}

impl TransverseMercator {
    /// PUWG 1992 (EPSG:2180), the Polish national grid.
    pub const PUWG_1992: TransverseMercator = TransverseMercator {
        lon0: 19.0,
        k0: 0.9993,
        false_easting: 500_000.0,
        false_northing: -5_300_000.0,
        flattening: GRS80_FLATTENING,
    };

    /// Latitude and longitude in degrees to easting and northing in metres.
    pub fn forward(&self, lat: f64, lon: f64) -> (f64, f64) {
        let s = series(self.flattening);
        let (phi, dl) = (lat.to_radians(), (lon - self.lon0).to_radians());
        let sin = phi.sin();
        let t = (sin.atanh() - s.root * (s.root * sin).atanh()).sinh();
        let xi = (t / dl.cos()).atan();
        let eta = (dl.sin() / (1.0 + t * t).sqrt()).atanh();
        let (mut e, mut n) = (eta, xi);
        for (j, a) in s.alpha.iter().enumerate() {
            let k = 2.0 * (j as f64 + 1.0);
            e += a * (k * xi).cos() * (k * eta).sinh();
            n += a * (k * xi).sin() * (k * eta).cosh();
        }
        (
            self.false_easting + self.k0 * s.big_a * e,
            self.false_northing + self.k0 * s.big_a * n,
        )
    }

    /// Easting and northing in metres to latitude and longitude in degrees.
    pub fn inverse(&self, easting: f64, northing: f64) -> (f64, f64) {
        let s = series(self.flattening);
        let xi = (northing - self.false_northing) / (self.k0 * s.big_a);
        let eta = (easting - self.false_easting) / (self.k0 * s.big_a);
        let (mut xi1, mut eta1) = (xi, eta);
        for (j, b) in s.beta.iter().enumerate() {
            let k = 2.0 * (j as f64 + 1.0);
            xi1 -= b * (k * xi).sin() * (k * eta).cosh();
            eta1 -= b * (k * xi).cos() * (k * eta).sinh();
        }
        let chi = (xi1.sin() / eta1.cosh()).asin();
        let mut phi = chi;
        for (j, d) in s.delta.iter().enumerate() {
            phi += d * (2.0 * (j as f64 + 1.0) * chi).sin();
        }
        let lon = self.lon0 + (eta1.sinh() / xi1.cos()).atan().to_degrees();
        (phi.to_degrees(), lon)
    }
}

impl Utm {
    /// The zone as a transverse Mercator projection on WGS 84.
    pub fn projection(self) -> TransverseMercator {
        TransverseMercator {
            lon0: f64::from(self.zone) * 6.0 - 183.0,
            k0: 0.9996,
            false_easting: 500_000.0,
            false_northing: 0.0,
            flattening: WGS84_FLATTENING,
        }
    }

    /// Latitude and longitude in degrees to easting and northing in metres.
    pub fn forward(self, lat: f64, lon: f64) -> (f64, f64) {
        self.projection().forward(lat, lon)
    }

    /// Easting and northing in metres to latitude and longitude in degrees.
    pub fn inverse(self, easting: f64, northing: f64) -> (f64, f64) {
        self.projection().inverse(easting, northing)
    }

    /// The MGRS reference of a point, to `digits` digits per axis (3 gives
    /// 100-metre precision, 4 gives 10 metres), such as `34U FE 547 991`.
    /// Digits are cut, not rounded, as MGRS requires: a reference names
    /// the square the point lies in.
    pub fn mgrs(self, easting: f64, northing: f64, digits: u32) -> String {
        let band = self.band(easting, northing);
        let (column, row) = self.square_letters(easting, northing);
        let scale = 10f64.powi(5 - digits as i32);
        let e = ((easting.rem_euclid(100_000.0)) / scale).floor();
        let n = ((northing.rem_euclid(100_000.0)) / scale).floor();
        let w = digits as usize;
        format!("{}{band} {column}{row} {e:0w$} {n:0w$}", self.zone)
    }

    /// The letter of the 8-degree latitude band a point lies in, such as
    /// `U` for 48 to 56 degrees north.
    pub fn band(self, easting: f64, northing: f64) -> char {
        let (lat, _) = self.inverse(easting, northing);
        BANDS[(((lat + 80.0) / 8.0).floor().max(0.0) as usize).min(BANDS.len() - 1)] as char
    }

    /// The two letters of the 100 km square a point lies in, such as
    /// `('F', 'E')`.
    pub fn square_letters(self, easting: f64, northing: f64) -> (char, char) {
        let set = COLUMNS[usize::from(self.zone - 1) % 3];
        let column = set[((easting / 100_000.0).floor() as usize).clamp(1, 8) - 1] as char;
        let row = ROWS[((northing / 100_000.0).floor() as usize + self.row_shift()) % 20] as char;
        (column, row)
    }

    /// Even zones start their row letters five letters on.
    fn row_shift(self) -> usize {
        if self.zone.is_multiple_of(2) { 5 } else { 0 }
    }

    /// Reads an MGRS reference in this zone, such as `34U FE 5361 9783`,
    /// with or without spaces, and gives the square it names.
    pub fn parse_mgrs(self, reference: &str) -> Result<GridSquare> {
        self.read_mgrs(reference, None)
    }

    /// Reads an MGRS reference as [`Utm::parse_mgrs`] does, but also one
    /// that leaves out the zone and band, as people do inside one map:
    /// `FE 5361 9783` is read in this zone and in `band`.
    pub fn parse_mgrs_in_band(self, reference: &str, band: char) -> Result<GridSquare> {
        self.read_mgrs(reference, Some(band))
    }

    fn read_mgrs(self, reference: &str, band: Option<char>) -> Result<GridSquare> {
        let bad = |why: &str| Error::new(format!("\"{reference}\" is not a grid reference: {why}"));
        let mut s: String = reference
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect::<String>()
            .to_ascii_uppercase();
        if let Some(band) = band
            && s.starts_with(|c: char| c.is_ascii_alphabetic())
        {
            s = format!("{}{band}{s}", self.zone);
        }
        if !s.is_ascii() {
            return Err(bad("it has letters MGRS does not use"));
        }
        let zone_end = s
            .find(|c: char| !c.is_ascii_digit())
            .ok_or_else(|| bad("it has no letters"))?;
        let zone: u8 = s[..zone_end]
            .parse()
            .map_err(|_| bad("it starts with no zone number"))?;
        if zone != self.zone {
            return Err(bad(&format!("it is in zone {zone}, not {}", self.zone)));
        }
        let letters = &s.as_bytes()[zone_end..];
        if letters.len() < 3 {
            return Err(bad("it needs a band letter and two square letters"));
        }
        let band = BANDS
            .iter()
            .position(|b| *b == letters[0])
            .ok_or_else(|| bad("its band letter is not one MGRS uses"))?;
        if band < 10 {
            return Err(bad("only the northern hemisphere is supported"));
        }
        let column = COLUMNS[usize::from(zone - 1) % 3]
            .iter()
            .position(|b| *b == letters[1])
            .ok_or_else(|| bad("its first square letter is not used in this zone"))?;
        let row = ROWS
            .iter()
            .position(|b| *b == letters[2])
            .ok_or_else(|| bad("its second square letter is not one MGRS uses"))?;
        let numbers = &s[zone_end + 3..];
        if !numbers.len().is_multiple_of(2)
            || numbers.len() > 10
            || !numbers.bytes().all(|b| b.is_ascii_digit())
        {
            return Err(bad(
                "it needs the same number of digits, up to 5, for east and north",
            ));
        }
        let digits = numbers.len() / 2;
        let side = 10f64.powi(5 - digits as i32);
        let read = |text: &str| text.parse::<f64>().map(|v| v * side).unwrap_or(0.0);
        let easting = (column + 1) as f64 * 100_000.0 + read(&numbers[..digits]);
        let mut northing =
            ((row + 20 - self.row_shift()) % 20) as f64 * 100_000.0 + read(&numbers[digits..]);
        // Row letters repeat every 2,000 km. The band says which round.
        let band_south = -80.0 + 8.0 * band as f64;
        let (_, south) = self.forward(band_south, self.projection().lon0);
        while northing < south - 500_000.0 {
            northing += 2_000_000.0;
        }
        Ok(GridSquare {
            easting,
            northing,
            side,
        })
    }
}

/// Latitude bands, 8 degrees each from 80 S.
const BANDS: &[u8] = b"CDEFGHJKLMNPQRSTUVWX";
/// Column letters of the 100 km squares, in three sets that zones take
/// in turn.
const COLUMNS: [&[u8]; 3] = [b"ABCDEFGH", b"JKLMNPQR", b"STUVWXYZ"];
/// Row letters of the 100 km squares.
const ROWS: &[u8] = b"ABCDEFGHJKLMNPQRSTUV";

/// The square an MGRS reference names.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GridSquare {
    /// The south-west corner, in UTM metres.
    pub easting: f64,
    pub northing: f64,
    /// The side, in metres: 10 for a reference with 4 digits each way.
    pub side: f64,
}

impl GridSquare {
    /// How many digits each way the reference had: 5 for a 1 m square,
    /// 4 for 10 m, 3 for 100 m.
    pub fn digits(self) -> u32 {
        5 - self.side.log10().round() as u32
    }

    /// The middle of the square.
    pub fn center(self) -> (f64, f64) {
        (
            self.easting + self.side / 2.0,
            self.northing + self.side / 2.0,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Reference values from PROJ 9 (pyproj), EPSG:4326 to EPSG:32634.
    const POINTS: [(f64, f64, f64, f64); 4] = [
        (54.117, 23.367, 654706.6247, 5999129.0267),
        (54.0, 21.0, 500000.0, 5983521.6620),
        (54.1, 23.35, 653658.5713, 5997200.9893),
        (56.0, 23.9, 680837.7546, 6209875.0072),
    ];

    #[test]
    fn forward_matches_proj() {
        let utm = Utm { zone: 34 };
        for (lat, lon, e, n) in POINTS {
            let (ee, nn) = utm.forward(lat, lon);
            assert!((ee - e).abs() < 0.001, "{lat},{lon}: easting {ee} vs {e}");
            assert!((nn - n).abs() < 0.001, "{lat},{lon}: northing {nn} vs {n}");
        }
    }

    #[test]
    fn inverse_undoes_forward() {
        let utm = Utm { zone: 34 };
        for (lat, lon, e, n) in POINTS {
            let (la, lo) = utm.inverse(e, n);
            assert!((la - lat).abs() < 1e-8, "{la} vs {lat}");
            assert!((lo - lon).abs() < 1e-8, "{lo} vs {lon}");
        }
    }

    #[test]
    fn puwg_1992_agrees_with_utm_on_its_central_meridian() {
        // On a central meridian both grids measure the meridian arc, each
        // with its own scale, so PUWG 1992 at 19 E must equal UTM zone 34
        // at 21 E rescaled from 0.9996 to 0.9993, less 5,300 km. GRS 80
        // and WGS 84 change the arc by well under a millimetre.
        let pl = TransverseMercator::PUWG_1992;
        let utm = Utm { zone: 34 };
        for lat in [49.0, 52.0, 54.1] {
            let (e, n) = pl.forward(lat, 19.0);
            let (_, arc) = utm.forward(lat, 21.0);
            assert!((e - 500_000.0).abs() < 1e-6, "{e}");
            let expected = arc / 0.9996 * 0.9993 - 5_300_000.0;
            assert!((n - expected).abs() < 0.001, "{lat}: {n} vs {expected}");
        }
        let (lat, lon) = pl.inverse(784_225.0, 702_232.4);
        let (e2, n2) = pl.forward(lat, lon);
        assert!((e2 - 784_225.0).abs() < 1e-5, "{e2}");
        assert!((n2 - 702_232.4).abs() < 1e-5, "{n2}");
    }

    #[test]
    fn mgrs_matches_the_reference() {
        // The `mgrs` package gives 34UFE5470699129 for 54.117 N, 23.367 E.
        let utm = Utm { zone: 34 };
        assert_eq!(utm.mgrs(654_706.6, 5_999_129.0, 5), "34U FE 54706 99129");
        assert_eq!(utm.mgrs(654_706.6, 5_999_129.0, 3), "34U FE 547 991");
        // North of northing 6,000,000 the square is FF.
        assert_eq!(utm.mgrs(649_870.0, 6_001_078.0, 4), "34U FF 4987 0107");
    }

    #[test]
    fn references_read_back_to_their_squares() {
        let utm = Utm { zone: 34 };
        let square = utm.parse_mgrs("34U FF 4987 0107").expect("reads");
        assert_eq!(
            (square.easting, square.northing, square.side),
            (649_870.0, 6_001_070.0, 10.0)
        );
        assert_eq!(square.center(), (649_875.0, 6_001_075.0));
        assert_eq!(square.digits(), 4);
        let square = utm
            .parse_mgrs("34ufe5470699129")
            .expect("spaces and case do not matter");
        assert_eq!(
            (square.easting, square.northing, square.side),
            (654_706.0, 5_999_129.0, 1.0)
        );
        let square = utm.parse_mgrs("34U FE").expect("a 100 km square");
        assert_eq!(
            (square.easting, square.northing, square.side),
            (600_000.0, 5_900_000.0, 100_000.0)
        );
        assert_eq!(square.digits(), 0);
        assert_eq!(utm.band(653_615.6, 5_997_837.1), 'U');
        for (e, n) in [
            (648_000.0, 5_993_000.0),
            (657_999.9, 6_002_999.9),
            (653_615.6, 5_997_837.1),
        ] {
            let back = utm
                .parse_mgrs(&utm.mgrs(e, n, 4))
                .expect("reads its own references");
            assert_eq!(
                (back.easting, back.northing),
                ((e / 10.0).floor() * 10.0, (n / 10.0).floor() * 10.0)
            );
        }
        assert!(
            utm.parse_mgrs("33U FE 5361 9783")
                .unwrap_err()
                .0
                .contains("zone 33")
        );
        assert!(utm.parse_mgrs("34U FE 536 9783").is_err(), "uneven digits");
        assert!(utm.parse_mgrs("34U IE 5361 9783").is_err(), "no I in MGRS");
        assert!(
            utm.parse_mgrs("34C FE 5361 9783").is_err(),
            "southern hemisphere"
        );
    }
}
