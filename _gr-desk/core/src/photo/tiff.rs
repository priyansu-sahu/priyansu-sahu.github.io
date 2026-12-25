//! Just enough TIFF to walk the directories of an EXIF block or a DNG.

use super::Bytes;
use std::io;

/// A damaged file can claim any size for a value; nothing read through here
/// is ever this large.
const LARGEST_VALUE: u64 = 4 * 1024 * 1024;
const MOST_ENTRIES: usize = 2048;

#[derive(Clone, Copy, Debug)]
pub struct Entry {
    pub tag: u16,
    pub kind: u16,
    pub count: u32,
    /// Where the value starts, counted from the start of the file.
    pub at: u64,
}

impl Entry {
    fn unit(&self) -> u64 {
        match self.kind {
            1 | 2 | 6 | 7 => 1,
            3 | 8 => 2,
            4 | 9 | 11 | 13 => 4,
            5 | 10 | 12 => 8,
            _ => 0,
        }
    }

    pub fn size(&self) -> u64 {
        self.unit() * self.count as u64
    }
}

/// One set of directories: `base` is what their offsets count from.
#[derive(Clone, Copy, Debug)]
pub struct Tiff {
    pub base: u64,
    pub little: bool,
}

pub struct Directory {
    pub entries: Vec<Entry>,
    /// The next directory, counted from `base`; 0 when this is the last.
    pub next: u64,
}

impl Directory {
    pub fn get(&self, tag: u16) -> Option<Entry> {
        self.entries.iter().copied().find(|e| e.tag == tag)
    }
}

impl Tiff {
    /// Reads the eight-byte header at `base` and returns where the first
    /// directory is.
    pub fn open(file: &mut impl Bytes, base: u64) -> io::Result<Option<(Tiff, u64)>> {
        let head = file.read_at(base, 8)?;
        if head.len() < 8 {
            return Ok(None);
        }
        let little = match &head[..2] {
            b"II" => true,
            b"MM" => false,
            _ => return Ok(None),
        };
        let tiff = Tiff { base, little };
        if tiff.u16(&head[2..]) != 42 {
            return Ok(None);
        }
        Ok(Some((tiff, tiff.u32(&head[4..]) as u64)))
    }

    pub fn u16(&self, b: &[u8]) -> u16 {
        let b = [b[0], b[1]];
        if self.little {
            u16::from_le_bytes(b)
        } else {
            u16::from_be_bytes(b)
        }
    }

    pub fn u32(&self, b: &[u8]) -> u32 {
        let b = [b[0], b[1], b[2], b[3]];
        if self.little {
            u32::from_le_bytes(b)
        } else {
            u32::from_be_bytes(b)
        }
    }

    /// The directory at `offset`, counted from `base`.
    pub fn directory(&self, file: &mut impl Bytes, offset: u64) -> io::Result<Option<Directory>> {
        let start = self.base + offset;
        let count = file.read_at(start, 2)?;
        if count.len() < 2 {
            return Ok(None);
        }
        let count = self.u16(&count) as usize;
        if count == 0 || count > MOST_ENTRIES {
            return Ok(None);
        }
        let raw = file.read_at(start + 2, count * 12 + 4)?;
        let mut entries = Vec::with_capacity(count);
        for (i, e) in raw.chunks_exact(12).take(count).enumerate() {
            let mut entry = Entry {
                tag: self.u16(e),
                kind: self.u16(&e[2..]),
                count: self.u32(&e[4..]),
                at: start + 2 + i as u64 * 12 + 8,
            };
            if entry.size() > 4 {
                entry.at = self.base + self.u32(&e[8..]) as u64;
            }
            entries.push(entry);
        }
        let next = raw.get(count * 12..count * 12 + 4).map_or(0, |b| self.u32(b) as u64);
        Ok(Some(Directory { entries, next }))
    }

    pub fn bytes(&self, file: &mut impl Bytes, e: Entry) -> io::Result<Vec<u8>> {
        if e.size() == 0 || e.size() > LARGEST_VALUE {
            return Ok(Vec::new());
        }
        file.read_at(e.at, e.size() as usize)
    }

    /// Whole-number values, whatever size the file stored them in.
    pub fn numbers(&self, file: &mut impl Bytes, e: Entry) -> io::Result<Vec<u32>> {
        let raw = self.bytes(file, e)?;
        Ok(match e.unit() {
            1 => raw.iter().map(|b| *b as u32).collect(),
            2 => raw.chunks_exact(2).map(|b| self.u16(b) as u32).collect(),
            4 => raw.chunks_exact(4).map(|b| self.u32(b)).collect(),
            _ => Vec::new(),
        })
    }

    pub fn number(&self, file: &mut impl Bytes, e: Entry) -> io::Result<Option<u32>> {
        Ok(self.numbers(file, Entry { count: e.count.min(1), ..e })?.first().copied())
    }

    /// The first fraction of a rational value, as it is written.
    pub fn fraction(&self, file: &mut impl Bytes, e: Entry) -> io::Result<Option<(i64, i64)>> {
        if e.kind != 5 && e.kind != 10 {
            return Ok(None);
        }
        let raw = file.read_at(e.at, 8)?;
        if raw.len() < 8 {
            return Ok(None);
        }
        let (n, d) = (self.u32(&raw), self.u32(&raw[4..]));
        Ok(Some(if e.kind == 10 { (n as i32 as i64, d as i32 as i64) } else { (n as i64, d as i64) }))
    }

    pub fn text(&self, file: &mut impl Bytes, e: Entry) -> io::Result<Option<String>> {
        let raw = self.bytes(file, e)?;
        let end = raw.iter().position(|b| *b == 0).unwrap_or(raw.len());
        let text = String::from_utf8_lossy(&raw[..end]).trim().to_string();
        Ok((!text.is_empty()).then_some(text))
    }
}
