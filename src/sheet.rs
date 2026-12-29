//! Writes a PNG row by row while the picture is still growing, so a web page of any length fits
//! in little memory. Every pixel stays as it was: PNG loses nothing.

use miniz_oxide::deflate::core::{CompressorOxide, TDEFLFlush, TDEFLStatus, compress_to_output, create_comp_flags_from_zip_params};
use std::{fs::File, io::{self, BufWriter, Seek, SeekFrom, Write}, path::Path};

pub struct Sheet {
    file: BufWriter<File>,
    deflate: CompressorOxide,
    packed: Vec<u8>,
    before: Vec<u8>,
    width: u32,
    pub height: u32,
}

impl Sheet {
    pub fn new(path: &Path, width: u32) -> io::Result<Self> {
        let mut file = BufWriter::new(File::create(path)?);
        file.write_all(b"\x89PNG\r\n\x1a\n")?;
        // The height is filled in at the end.
        chunk(&mut file, b"IHDR", &about(width, 0))?;
        Ok(Self {
            file,
            deflate: CompressorOxide::new(create_comp_flags_from_zip_params(4, 1, 0)),
            packed: Vec::new(),
            before: vec![0; width as usize * 3],
            width,
            height: 0,
        })
    }

    /// Adds whole rows of BGRA, as Windows gives them.
    pub fn add(&mut self, rows: &[u8]) -> io::Result<()> {
        for row in rows.chunks_exact(self.width as usize * 4) {
            let rgb: Vec<u8> = row.as_chunks::<4>().0.iter().flat_map(|&[b, g, r, _]| [r, g, b]).collect();
            let up: Vec<u8> = rgb.iter().zip(&self.before).map(|(now, before)| now.wrapping_sub(*before)).collect();
            let left: Vec<u8> = (0..rgb.len()).map(|i| rgb[i].wrapping_sub(if i < 3 { 0 } else { rgb[i - 3] })).collect();
            // The one closest to nothing packs best.
            let cost = |line: &[u8]| line.iter().map(|&v| u64::from((v as i8).unsigned_abs())).sum::<u64>();
            let (kind, line) = if cost(&up) <= cost(&left) { (2, up) } else { (1, left) };
            self.pack(&[kind], TDEFLFlush::None)?;
            self.pack(&line, TDEFLFlush::None)?;
            self.before = rgb;
            self.height += 1;
        }
        Ok(())
    }

    fn pack(&mut self, bytes: &[u8], flush: TDEFLFlush) -> io::Result<()> {
        let packed = &mut self.packed;
        let (status, _) = compress_to_output(&mut self.deflate, bytes, flush, |out| {
            packed.extend_from_slice(out);
            true
        });
        if !matches!(status, TDEFLStatus::Okay | TDEFLStatus::Done) {
            return Err(io::Error::other("could not pack the picture"));
        }
        if self.packed.len() > 1 << 16 || status == TDEFLStatus::Done {
            chunk(&mut self.file, b"IDAT", &self.packed)?;
            self.packed.clear();
        }
        Ok(())
    }

    pub fn finish(mut self) -> io::Result<()> {
        self.pack(&[], TDEFLFlush::Finish)?;
        chunk(&mut self.file, b"IEND", &[])?;
        self.file.seek(SeekFrom::Start(8))?;
        chunk(&mut self.file, b"IHDR", &about(self.width, self.height))?;
        self.file.flush()
    }
}

fn about(width: u32, height: u32) -> Vec<u8> {
    let mut all = [width.to_be_bytes(), height.to_be_bytes()].concat();
    // 8 bits a colour, red green blue, nothing special.
    all.extend([8, 2, 0, 0, 0]);
    all
}

pub fn chunk(file: &mut impl Write, kind: &[u8; 4], bytes: &[u8]) -> io::Result<()> {
    let all = [&kind[..], bytes].concat();
    file.write_all(&(bytes.len() as u32).to_be_bytes())?;
    file.write_all(&all)?;
    file.write_all(&crate::office::crc32(&all).to_be_bytes())
}

#[test]
fn a_sheet_written_in_pieces_keeps_every_pixel() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("a.png");
    let rows: Vec<u8> = (0..700 * 333).flat_map(|i: u32| [(i % 253) as u8, (i / 700) as u8, (i.wrapping_mul(i) % 251) as u8, 255]).collect();
    let mut sheet = Sheet::new(&path, 700).unwrap();
    for part in rows.chunks(700 * 4 * 50) {
        sheet.add(part).unwrap();
    }
    sheet.finish().unwrap();
    let back = image::open(&path).unwrap().into_rgba8();
    assert_eq!(back.dimensions(), (700, 333));
    assert!(back.as_raw().as_chunks::<4>().0.iter().zip(rows.as_chunks::<4>().0).all(|(a, b)| *a == [b[2], b[1], b[0], 255]));
}
