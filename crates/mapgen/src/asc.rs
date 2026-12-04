// SPDX-License-Identifier: AGPL-3.0-or-later
//! Reading ESRI ASCII grids, the form GUGiK's elevation service gives.
//!
//! The service wraps the grid in a MIME multipart answer, followed by its
//! projection. The reader skips everything before the grid's `ncols` line
//! and stops once it has read every value.

use crate::{Error, Result};

/// A grid of values, row by row from the north-west corner.
#[derive(Clone, Debug, PartialEq)]
pub struct AscGrid {
    pub columns: usize,
    pub rows: usize,
    /// The west edge and the south edge, in the grid's units.
    pub west: f64,
    pub south: f64,
    pub cell: f64,
    /// `None` where the grid has no value.
    pub values: Vec<Option<f32>>,
}

/// Reads an ASCII grid, inside a multipart answer or not.
pub fn parse(text: &str) -> Result<AscGrid> {
    let start = text
        .find("ncols")
        .ok_or_else(|| Error::new("no ASCII grid in the answer: no \"ncols\" line"))?;
    let mut words = text[start..].split_ascii_whitespace().peekable();
    let (mut columns, mut rows, mut cell) = (None, None, None);
    let (mut west, mut south, mut centred, mut nodata) = (None, None, false, None);
    while let Some(key) = words.peek().copied() {
        if key.parse::<f64>().is_ok() {
            break;
        }
        words.next();
        let value: f64 = words
            .next()
            .and_then(|v| v.parse().ok())
            .ok_or_else(|| Error::new(format!("the grid's {key} has no number")))?;
        match key.to_ascii_lowercase().as_str() {
            "ncols" => columns = Some(value as usize),
            "nrows" => rows = Some(value as usize),
            "cellsize" => cell = Some(value),
            "xllcorner" => west = Some(value),
            "yllcorner" => south = Some(value),
            "xllcenter" => (west, centred) = (Some(value), true),
            "yllcenter" => (south, centred) = (Some(value), true),
            "nodata_value" => nodata = Some(value),
            other => return Err(Error::new(format!("unknown grid header \"{other}\""))),
        }
    }
    let missing = |what: &str| Error::new(format!("the grid's header has no {what}"));
    let columns = columns.ok_or_else(|| missing("ncols"))?;
    let rows = rows.ok_or_else(|| missing("nrows"))?;
    let cell = cell.ok_or_else(|| missing("cellsize"))?;
    let half = if centred { cell / 2.0 } else { 0.0 };
    let west = west.ok_or_else(|| missing("xllcorner"))? - half;
    let south = south.ok_or_else(|| missing("yllcorner"))? - half;
    let mut values = Vec::with_capacity(columns * rows);
    for word in words.take(columns * rows) {
        let v: f64 = word
            .parse()
            .map_err(|_| Error::new(format!("\"{word}\" in the grid is not a number")))?;
        values.push((Some(v) != nodata).then_some(v as f32));
    }
    if values.len() != columns * rows {
        return Err(Error::new(format!(
            "the grid has {} values; {columns} by {rows} needs {}",
            values.len(),
            columns * rows
        )));
    }
    Ok(AscGrid {
        columns,
        rows,
        west,
        south,
        cell,
        values,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grids_are_read_out_of_a_multipart_answer() {
        let answer = "\r\n--wcs\r\nContent-Type: image/x-aaigrid\r\n\r\n\
            ncols        3\nnrows        2\nxllcorner    778400.0\n\
            yllcorner    697180.0\ncellsize     5.0\n\
             1.5 2 3\n 4 5 6.25\r\n--wcs\r\nContent-Type: text/plain\r\n\r\nPROJCS[]\r\n--wcs--\r\n";
        let g = parse(answer).expect("reads");
        assert_eq!((g.columns, g.rows, g.cell), (3, 2, 5.0));
        assert_eq!((g.west, g.south), (778_400.0, 697_180.0));
        assert_eq!(g.values[0], Some(1.5));
        assert_eq!(g.values[5], Some(6.25));
    }

    #[test]
    fn missing_values_and_centred_corners() {
        let g = parse("ncols 2\nnrows 1\nxllcenter 2.5\nyllcenter 2.5\ncellsize 5\nNODATA_value -9999\n-9999 7\n")
            .expect("reads");
        assert_eq!((g.west, g.south), (0.0, 0.0));
        assert_eq!(g.values, vec![None, Some(7.0)]);
        assert!(parse("ncols 2\nnrows 2\nxllcorner 0\nyllcorner 0\ncellsize 5\n1 2 3\n").is_err());
        assert!(parse("<html>busy</html>").is_err());
    }
}
