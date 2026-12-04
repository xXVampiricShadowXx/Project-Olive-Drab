// SPDX-License-Identifier: AGPL-3.0-or-later
//! Rasters: square cells over the whole map, stored as greyscale PNG
//! images. Row 0 is the north edge and column 0 the west edge, as in any
//! image, so a raster opens the right way up in an image viewer.

use std::io::{BufReader, BufWriter};
use std::path::Path;

use crate::{Error, Result};

/// One value per cell, row by row from the north-west corner.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Grid<T> {
    pub columns: usize,
    pub rows: usize,
    pub cells: Vec<T>,
}

impl<T: Copy> Grid<T> {
    /// A grid with every cell set to `value`.
    pub fn filled(columns: usize, rows: usize, value: T) -> Grid<T> {
        Grid {
            columns,
            rows,
            cells: vec![value; columns * rows],
        }
    }

    pub fn get(&self, column: usize, row: usize) -> T {
        self.cells[row * self.columns + column]
    }

    pub fn set(&mut self, column: usize, row: usize, value: T) {
        self.cells[row * self.columns + column] = value;
    }
}

/// A sample type a PNG can hold: 8-bit or 16-bit grey.
pub trait Sample: Copy + Default {
    const DEPTH: png::BitDepth;
    fn push_be(self, out: &mut Vec<u8>);
    fn from_be(bytes: &[u8]) -> Self;
}

impl Sample for u8 {
    const DEPTH: png::BitDepth = png::BitDepth::Eight;
    fn push_be(self, out: &mut Vec<u8>) {
        out.push(self);
    }
    fn from_be(bytes: &[u8]) -> u8 {
        bytes[0]
    }
}

impl Sample for u16 {
    const DEPTH: png::BitDepth = png::BitDepth::Sixteen;
    fn push_be(self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.to_be_bytes());
    }
    fn from_be(bytes: &[u8]) -> u16 {
        u16::from_be_bytes([bytes[0], bytes[1]])
    }
}

impl<T: Sample> Grid<T> {
    /// Writes the grid as a greyscale PNG.
    pub fn write_png(&self, path: &Path) -> Result<()> {
        let file = std::fs::File::create(path)
            .map_err(|e| Error::new(format!("could not create {}: {e}", path.display())))?;
        let mut encoder =
            png::Encoder::new(BufWriter::new(file), self.columns as u32, self.rows as u32);
        encoder.set_color(png::ColorType::Grayscale);
        encoder.set_depth(T::DEPTH);
        encoder.set_compression(png::Compression::High);
        encoder.set_filter(png::Filter::Adaptive);
        let fail =
            |e: png::EncodingError| Error::new(format!("could not write {}: {e}", path.display()));
        let mut writer = encoder.write_header().map_err(fail)?;
        let mut data = Vec::with_capacity(self.cells.len() * 2);
        for &v in &self.cells {
            v.push_be(&mut data);
        }
        writer.write_image_data(&data).map_err(fail)?;
        writer.finish().map_err(fail)
    }

    /// Reads a greyscale PNG of this sample type.
    pub fn read_png(path: &Path) -> Result<Grid<T>> {
        let fail = |e: &dyn std::fmt::Display| {
            Error::new(format!("could not read {}: {e}", path.display()))
        };
        let file = std::fs::File::open(path).map_err(|e| fail(&e))?;
        let mut decoder = png::Decoder::new(BufReader::new(file));
        decoder.set_transformations(png::Transformations::IDENTITY);
        let mut reader = decoder.read_info().map_err(|e| fail(&e))?;
        let info = reader.info();
        if info.color_type != png::ColorType::Grayscale || info.bit_depth != T::DEPTH {
            return Err(fail(&format!(
                "expected a {:?}-bit greyscale image, found {:?} at {:?} bits",
                T::DEPTH,
                info.color_type,
                info.bit_depth
            )));
        }
        let (columns, rows) = (info.width as usize, info.height as usize);
        let size = reader
            .output_buffer_size()
            .ok_or_else(|| fail(&"the image is too large"))?;
        let mut data = vec![0; size];
        let frame = reader.next_frame(&mut data).map_err(|e| fail(&e))?;
        let width = std::mem::size_of::<T>();
        let line = frame.line_size;
        let mut cells = Vec::with_capacity(columns * rows);
        for row in 0..rows {
            let bytes = &data[row * line..row * line + columns * width];
            cells.extend(bytes.chunks_exact(width).map(T::from_be));
        }
        Ok(Grid {
            columns,
            rows,
            cells,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grids_round_trip_through_png() {
        let dir = std::env::temp_dir().join(format!("olive-drab-raster-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let mut deep = Grid::filled(7, 3, 0u16);
        deep.set(6, 2, 65_535);
        deep.set(0, 1, 1_234);
        let path = dir.join("deep.png");
        deep.write_png(&path).expect("writes");
        assert_eq!(Grid::<u16>::read_png(&path).expect("reads"), deep);
        let mut shallow = Grid::filled(5, 4, 3u8);
        shallow.set(4, 3, 0x84);
        let path = dir.join("shallow.png");
        shallow.write_png(&path).expect("writes");
        assert_eq!(Grid::<u8>::read_png(&path).expect("reads"), shallow);
        assert!(Grid::<u16>::read_png(&path).is_err(), "8-bit is not 16-bit");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
