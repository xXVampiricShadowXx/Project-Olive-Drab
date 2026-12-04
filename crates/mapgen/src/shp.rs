// SPDX-License-Identifier: AGPL-3.0-or-later
//! Reading ESRI shapefiles: the geometry in `.shp` and the attributes in
//! `.dbf`, the form in which GUGiK publishes BDOT10k.
//!
//! Only what BDOT10k uses is read: points, lines and polygons, with any
//! Z and M values ignored, and text attributes in UTF-8.

use std::path::{Path, PathBuf};

use crate::{Error, Result};

/// One shape and its attributes.
#[derive(Clone, Debug, PartialEq)]
pub struct Record {
    /// The shape's parts: one point for a point, the lines of a line, the
    /// rings of a polygon. Empty for a null shape. Coordinates are as in
    /// the file: for BDOT10k, PUWG 1992 easting and northing in metres.
    pub parts: Vec<Vec<[f64; 2]>>,
    /// The shape's bounding box: west, south, east, north.
    pub bbox: [f64; 4],
    /// The attribute values, in the order of [`Layer::fields`].
    pub values: Vec<String>,
}

/// A whole shapefile: its attribute names and its records.
#[derive(Clone, Debug, PartialEq)]
pub struct Layer {
    pub fields: Vec<String>,
    pub records: Vec<Record>,
}

impl Layer {
    /// Reads `<path>.shp` and `<path>.dbf`, keeping only the records whose
    /// bounding box meets `area` (west, south, east, north). BDOT10k's
    /// names hold dots of their own, so the extension is added to the
    /// path, never swapped for its last part.
    pub fn read(path: &Path, area: [f64; 4]) -> Result<Layer> {
        let with = |ext: &str| {
            let mut p = path.as_os_str().to_owned();
            p.push(ext);
            PathBuf::from(p)
        };
        let (shp, dbf) = (with(".shp"), with(".dbf"));
        let read = |p: &Path| {
            std::fs::read(p).map_err(|e| Error::new(format!("could not read {}: {e}", p.display())))
        };
        let shapes =
            parse_shp(&read(&shp)?).map_err(|e| Error::new(format!("{}: {e}", shp.display())))?;
        let (fields, rows) =
            parse_dbf(&read(&dbf)?).map_err(|e| Error::new(format!("{}: {e}", dbf.display())))?;
        if shapes.len() != rows.len() {
            return Err(Error::new(format!(
                "{} has {} shapes but {} has {} rows",
                shp.display(),
                shapes.len(),
                dbf.display(),
                rows.len()
            )));
        }
        let records = shapes
            .into_iter()
            .zip(rows)
            .filter_map(|((parts, bbox), row)| {
                let row = row?;
                let meets = bbox[0] <= area[2]
                    && bbox[2] >= area[0]
                    && bbox[1] <= area[3]
                    && bbox[3] >= area[1];
                (meets && !parts.is_empty()).then_some(Record {
                    parts,
                    bbox,
                    values: row,
                })
            })
            .collect();
        Ok(Layer { fields, records })
    }

    /// The index of an attribute, to read it with [`Record::get`].
    pub fn field(&self, name: &str) -> Result<usize> {
        self.fields
            .iter()
            .position(|f| f == name)
            .ok_or_else(|| Error::new(format!("the layer has no attribute {name}")))
    }
}

impl Record {
    /// An attribute's text, trimmed. Empty when the value is missing.
    pub fn get(&self, field: usize) -> &str {
        self.values.get(field).map(String::as_str).unwrap_or("")
    }

    /// An attribute as a number, when it holds one.
    pub fn number(&self, field: usize) -> Option<f64> {
        self.get(field).parse().ok()
    }
}

fn le_i32(b: &[u8], at: usize) -> Option<i32> {
    Some(i32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

fn le_f64(b: &[u8], at: usize) -> Option<f64> {
    Some(f64::from_le_bytes(b.get(at..at + 8)?.try_into().ok()?))
}

/// A shape's parts and bounding box.
type Shape = (Vec<Vec<[f64; 2]>>, [f64; 4]);

/// Reads the shapes of a `.shp` file.
fn parse_shp(b: &[u8]) -> std::result::Result<Vec<Shape>, String> {
    if b.len() < 100 || b[..4] != [0, 0, 0x27, 0x0a] {
        return Err("not a shapefile".into());
    }
    let mut shapes = Vec::new();
    let mut at = 100;
    while at + 8 <= b.len() {
        let words = u32::from_be_bytes(b[at + 4..at + 8].try_into().expect("4 bytes")) as usize;
        let content = b
            .get(at + 8..at + 8 + words * 2)
            .ok_or_else(|| format!("record {} runs past the end", shapes.len() + 1))?;
        shapes.push(parse_shape(content).ok_or_else(|| {
            format!(
                "record {} is cut short or of an unknown kind",
                shapes.len() + 1
            )
        })?);
        at += 8 + words * 2;
    }
    Ok(shapes)
}

fn parse_shape(c: &[u8]) -> Option<Shape> {
    let kind = le_i32(c, 0)?;
    match kind {
        0 => Some((Vec::new(), [0.0; 4])),
        // Point, PointZ, PointM.
        1 | 11 | 21 => {
            let p = [le_f64(c, 4)?, le_f64(c, 12)?];
            Some((vec![vec![p]], [p[0], p[1], p[0], p[1]]))
        }
        // PolyLine and Polygon, plain, Z and M.
        3 | 5 | 13 | 15 | 23 | 25 => {
            let bbox = [
                le_f64(c, 4)?,
                le_f64(c, 12)?,
                le_f64(c, 20)?,
                le_f64(c, 28)?,
            ];
            let parts = usize::try_from(le_i32(c, 36)?).ok()?;
            let points = usize::try_from(le_i32(c, 40)?).ok()?;
            let starts = (0..parts)
                .map(|i| le_i32(c, 44 + 4 * i).and_then(|s| usize::try_from(s).ok()))
                .collect::<Option<Vec<usize>>>()?;
            let base = 44 + 4 * parts;
            let mut out = Vec::with_capacity(parts);
            for (i, &start) in starts.iter().enumerate() {
                let end = starts.get(i + 1).copied().unwrap_or(points);
                if start > end || end > points {
                    return None;
                }
                let part = (start..end)
                    .map(|k| Some([le_f64(c, base + 16 * k)?, le_f64(c, base + 16 * k + 8)?]))
                    .collect::<Option<Vec<_>>>()?;
                out.push(part);
            }
            Some((out, bbox))
        }
        // MultiPoint, plain, Z and M.
        8 | 18 | 28 => {
            let bbox = [
                le_f64(c, 4)?,
                le_f64(c, 12)?,
                le_f64(c, 20)?,
                le_f64(c, 28)?,
            ];
            let points = usize::try_from(le_i32(c, 36)?).ok()?;
            let out = (0..points)
                .map(|k| Some(vec![[le_f64(c, 40 + 16 * k)?, le_f64(c, 48 + 16 * k)?]]))
                .collect::<Option<Vec<_>>>()?;
            Some((out, bbox))
        }
        _ => None,
    }
}

/// The attribute names and rows of a `.dbf` file. A deleted row is `None`.
type Table = (Vec<String>, Vec<Option<Vec<String>>>);

/// Reads a dBase table. Text is taken as UTF-8, as BDOT10k's `.cpg`
/// files say.
fn parse_dbf(b: &[u8]) -> std::result::Result<Table, String> {
    let short = || "the table is cut short".to_string();
    let rows = u32::from_le_bytes(b.get(4..8).ok_or_else(short)?.try_into().expect("4 bytes"));
    let header = u16::from_le_bytes(b.get(8..10).ok_or_else(short)?.try_into().expect("2"));
    let width = u16::from_le_bytes(b.get(10..12).ok_or_else(short)?.try_into().expect("2"));
    let (header, width) = (usize::from(header), usize::from(width));
    let mut fields = Vec::new();
    let mut at = 32;
    while *b.get(at).ok_or_else(short)? != 0x0d {
        let d = b.get(at..at + 32).ok_or_else(short)?;
        let name = d[..11].split(|&c| c == 0).next().unwrap_or_default();
        fields.push((
            String::from_utf8_lossy(name).into_owned(),
            usize::from(d[16]),
        ));
        at += 32;
    }
    if fields.iter().map(|f| f.1).sum::<usize>() + 1 != width {
        return Err("the field widths do not add up to the row width".into());
    }
    let mut out = Vec::with_capacity(rows as usize);
    for i in 0..rows as usize {
        let row = b
            .get(header + i * width..header + (i + 1) * width)
            .ok_or_else(short)?;
        if row[0] == b'*' {
            out.push(None);
            continue;
        }
        let mut values = Vec::with_capacity(fields.len());
        let mut p = 1;
        for (_, len) in &fields {
            values.push(String::from_utf8_lossy(&row[p..p + len]).trim().to_string());
            p += len;
        }
        out.push(Some(values));
    }
    Ok((fields.into_iter().map(|f| f.0).collect(), out))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A shapefile with one polyline of two parts and one point.
    fn sample_shp() -> Vec<u8> {
        let mut b = vec![0, 0, 0x27, 0x0a];
        b.resize(100, 0);
        // Record 1: a polyline, parts [0, 2], points (0,0) (1,1) (5,5).
        let mut c = Vec::new();
        c.extend_from_slice(&3i32.to_le_bytes());
        for v in [0.0f64, 0.0, 5.0, 5.0] {
            c.extend_from_slice(&v.to_le_bytes());
        }
        c.extend_from_slice(&2i32.to_le_bytes());
        c.extend_from_slice(&3i32.to_le_bytes());
        c.extend_from_slice(&0i32.to_le_bytes());
        c.extend_from_slice(&2i32.to_le_bytes());
        for v in [0.0f64, 0.0, 1.0, 1.0, 5.0, 5.0] {
            c.extend_from_slice(&v.to_le_bytes());
        }
        push_record(&mut b, 1, &c);
        // Record 2: a point at (7, 8).
        let mut c = Vec::new();
        c.extend_from_slice(&1i32.to_le_bytes());
        c.extend_from_slice(&7.0f64.to_le_bytes());
        c.extend_from_slice(&8.0f64.to_le_bytes());
        push_record(&mut b, 2, &c);
        b
    }

    fn push_record(b: &mut Vec<u8>, number: u32, content: &[u8]) {
        b.extend_from_slice(&number.to_be_bytes());
        b.extend_from_slice(&((content.len() / 2) as u32).to_be_bytes());
        b.extend_from_slice(content);
    }

    /// A table with the fields NAZWA (6 wide) and N (2 wide) and three
    /// rows, the second deleted.
    fn sample_dbf() -> Vec<u8> {
        let mut b = vec![3, 126, 12, 4];
        b.extend_from_slice(&3u32.to_le_bytes());
        b.extend_from_slice(&97u16.to_le_bytes());
        b.extend_from_slice(&9u16.to_le_bytes());
        b.resize(32, 0);
        for (name, len) in [("NAZWA", 6u8), ("N", 2)] {
            let mut d = [0u8; 32];
            d[..name.len()].copy_from_slice(name.as_bytes());
            d[11] = b'C';
            d[16] = len;
            b.extend_from_slice(&d);
        }
        b.push(0x0d);
        // "Łąka" is six bytes in UTF-8, so it fills NAZWA.
        b.extend_from_slice(" Łąka12".as_bytes());
        b.extend_from_slice("*xxxxxx99".as_bytes());
        b.extend_from_slice(" Sejny   ".as_bytes());
        b
    }

    #[test]
    fn shapes_and_rows_are_read() {
        let shapes = parse_shp(&sample_shp()).expect("reads");
        assert_eq!(shapes.len(), 2);
        assert_eq!(
            shapes[0].0,
            vec![vec![[0.0, 0.0], [1.0, 1.0]], vec![[5.0, 5.0]]]
        );
        assert_eq!(shapes[0].1, [0.0, 0.0, 5.0, 5.0]);
        assert_eq!(shapes[1].0, vec![vec![[7.0, 8.0]]]);
        let (fields, rows) = parse_dbf(&sample_dbf()).expect("reads");
        assert_eq!(fields, vec!["NAZWA", "N"]);
        assert_eq!(rows[0], Some(vec!["Łąka".to_string(), "12".to_string()]));
        assert_eq!(rows[1], None, "deleted");
        assert_eq!(rows[2], Some(vec!["Sejny".to_string(), "".to_string()]));
    }

    #[test]
    fn layers_keep_records_in_the_area() {
        let dir = std::env::temp_dir().join(format!("olive-drab-shp-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        // Named like BDOT10k's files, with dots before the layer's name.
        let stem = dir.join("PL.PZGiK.335.BDOT10k.2009__OT_T");
        std::fs::write(
            dir.join("PL.PZGiK.335.BDOT10k.2009__OT_T.shp"),
            sample_shp(),
        )
        .expect("writes");
        let mut dbf = sample_dbf();
        // Only two shapes: drop the third row.
        dbf[4] = 2;
        dbf.truncate(dbf.len() - 9);
        std::fs::write(dir.join("PL.PZGiK.335.BDOT10k.2009__OT_T.dbf"), dbf).expect("writes");
        let layer = Layer::read(&stem, [6.0, 6.0, 10.0, 10.0]).expect("reads");
        // The polyline lies outside the area and the point's row is deleted.
        assert!(layer.records.is_empty());
        let layer = Layer::read(&stem, [0.0, 0.0, 10.0, 10.0]).expect("reads");
        assert_eq!(layer.records.len(), 1);
        let name = layer.field("NAZWA").expect("has NAZWA");
        assert_eq!(layer.records[0].get(name), "Łąka");
        assert_eq!(
            layer.records[0].number(layer.field("N").unwrap()),
            Some(12.0)
        );
        assert!(layer.field("NOPE").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
