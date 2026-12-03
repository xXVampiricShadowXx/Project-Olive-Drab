// SPDX-License-Identifier: AGPL-3.0-or-later
//! Latitude and longitude to UTM metres and back, and MGRS references.
//!
//! OpenStreetMap gives positions as WGS 84 latitude and longitude. The map
//! grid is laid on the UTM grid instead, in metres, which is the grid MGRS
//! references use. A sector can then be named by a real grid reference.
//!
//! The formulas are Krüger's series to the third order, as given in the
//! Wikipedia article "Universal Transverse Mercator coordinate system".
//! They agree with PROJ to well under a centimetre inside a zone. Only the
//! northern hemisphere is supported.

/// WGS 84 semi-major axis, in metres.
const A: f64 = 6_378_137.0;
/// WGS 84 flattening.
const F: f64 = 1.0 / 298.257_223_563;
/// UTM scale on the central meridian.
const K0: f64 = 0.9996;
/// UTM false easting, in metres.
const E0: f64 = 500_000.0;

/// One UTM zone in the northern hemisphere.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Utm {
    pub zone: u8,
}

/// The series constants, which depend only on the ellipsoid.
struct Series {
    big_a: f64,
    alpha: [f64; 3],
    beta: [f64; 3],
    delta: [f64; 3],
    root: f64,
}

fn series() -> Series {
    let n = F / (2.0 - F);
    let (n2, n3) = (n * n, n * n * n);
    Series {
        big_a: A / (1.0 + n) * (1.0 + n2 / 4.0 + n2 * n2 / 64.0),
        alpha: [
            n / 2.0 - 2.0 * n2 / 3.0 + 5.0 * n3 / 16.0,
            13.0 * n2 / 48.0 - 3.0 * n3 / 5.0,
            61.0 * n3 / 240.0,
        ],
        beta: [
            n / 2.0 - 2.0 * n2 / 3.0 + 37.0 * n3 / 96.0,
            n2 / 48.0 + n3 / 15.0,
            17.0 * n3 / 480.0,
        ],
        delta: [
            2.0 * n - 2.0 * n2 / 3.0 - 2.0 * n3,
            7.0 * n2 / 3.0 - 8.0 * n3 / 5.0,
            56.0 * n3 / 15.0,
        ],
        root: 2.0 * n.sqrt() / (1.0 + n),
    }
}

impl Utm {
    /// The zone's central meridian, in radians.
    fn lon0(self) -> f64 {
        (f64::from(self.zone) * 6.0 - 183.0).to_radians()
    }

    /// Latitude and longitude in degrees to easting and northing in metres.
    pub fn forward(self, lat: f64, lon: f64) -> (f64, f64) {
        let s = series();
        let (phi, dl) = (lat.to_radians(), lon.to_radians() - self.lon0());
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
        (E0 + K0 * s.big_a * e, K0 * s.big_a * n)
    }

    /// Easting and northing in metres to latitude and longitude in degrees.
    pub fn inverse(self, easting: f64, northing: f64) -> (f64, f64) {
        let s = series();
        let xi = northing / (K0 * s.big_a);
        let eta = (easting - E0) / (K0 * s.big_a);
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
        let lon = self.lon0() + (eta1.sinh() / xi1.cos()).atan();
        (phi.to_degrees(), lon.to_degrees())
    }

    /// The MGRS reference of a point, to `digits` digits per axis (3 gives
    /// 100-metre precision), such as `34U FE 547 991`.
    pub fn mgrs(self, easting: f64, northing: f64, digits: u32) -> String {
        let (lat, _) = self.inverse(easting, northing);
        const BANDS: &[u8] = b"CDEFGHJKLMNPQRSTUVWX";
        let band = BANDS[(((lat + 80.0) / 8.0).floor() as usize).min(BANDS.len() - 1)] as char;
        const COLUMNS: [&[u8]; 3] = [b"ABCDEFGH", b"JKLMNPQR", b"STUVWXYZ"];
        let set = COLUMNS[usize::from(self.zone - 1) % 3];
        let column = set[((easting / 100_000.0).floor() as usize).clamp(1, 8) - 1] as char;
        const ROWS: &[u8] = b"ABCDEFGHJKLMNPQRSTUV";
        let shift = if self.zone.is_multiple_of(2) { 5 } else { 0 };
        let row = ROWS[((northing / 100_000.0).floor() as usize + shift) % 20] as char;
        let scale = 10f64.powi(5 - digits as i32);
        let e = ((easting.rem_euclid(100_000.0)) / scale).floor();
        let n = ((northing.rem_euclid(100_000.0)) / scale).floor();
        let w = digits as usize;
        format!("{}{band} {column}{row} {e:0w$} {n:0w$}", self.zone)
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
            assert!((ee - e).abs() < 0.005, "{lat},{lon}: easting {ee} vs {e}");
            assert!((nn - n).abs() < 0.005, "{lat},{lon}: northing {nn} vs {n}");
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
    fn mgrs_matches_the_reference() {
        // The `mgrs` package gives 34UFE5470699129 for 54.117 N, 23.367 E.
        let utm = Utm { zone: 34 };
        assert_eq!(utm.mgrs(654_706.6, 5_999_129.0, 5), "34U FE 54706 99129");
        assert_eq!(utm.mgrs(654_706.6, 5_999_129.0, 3), "34U FE 547 991");
    }
}
