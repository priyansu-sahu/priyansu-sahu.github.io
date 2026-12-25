//! Everything the app shows about one photo, from the start of its file.

use super::makernote::{self, Found, Note};
use super::tiff::{Directory, Tiff};
use super::{jpeg, Blocks, Bytes};
use serde::Serialize;
use std::io;

/// A picture inside a file: where it is and how long.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub at: u64,
    pub length: u64,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Meta {
    pub make: Option<String>,
    pub model: Option<String>,
    pub firmware: Option<String>,
    /// Camera time, `2026-12-21T16:04:31`; a GR stores no time zone.
    pub taken: Option<String>,
    pub width: u32,
    pub height: u32,
    pub orientation: u8,
    /// Seconds.
    pub shutter: Option<f64>,
    pub aperture: Option<f64>,
    pub iso: Option<u32>,
    pub ev: Option<f64>,
    pub crop: Option<u16>,
    pub focus: Option<String>,
    pub snap: Option<String>,
    pub shutter_count: Option<u32>,
    pub recipe: Option<Found>,
    /// The small picture for the contact sheet, and the smaller one from the
    /// EXIF block for when there is no other.
    #[serde(skip)]
    pub preview: Option<Span>,
    #[serde(skip)]
    pub thumbnail: Option<Span>,
    /// The largest finished picture inside a raw file.
    #[serde(skip)]
    pub developed: Option<Span>,
}

/// Reads a JPEG or DNG. `None` when the file is neither, or is damaged where
/// it matters.
pub fn read(file: impl Bytes) -> io::Result<Option<Meta>> {
    let mut file = Blocks::new(file);
    let mut meta = Meta { orientation: 1, ..Meta::default() };
    let base = match jpeg::layout(&mut file)? {
        Some(layout) => {
            if let Some((w, h)) = layout.size {
                (meta.width, meta.height) = (w, h);
            }
            match layout.exif {
                Some(at) => at,
                None => return Ok(Some(meta)),
            }
        }
        None => 0,
    };
    let is_raw = base == 0;
    let Some((tiff, first)) = Tiff::open(&mut file, base)? else {
        return Ok((!is_raw).then_some(meta));
    };
    let Some(main) = tiff.directory(&mut file, first)? else {
        return Ok((!is_raw).then_some(meta));
    };

    let f = &mut file;
    meta.make = text(f, tiff, &main, 0x010f)?;
    meta.model = text(f, tiff, &main, 0x0110)?;
    meta.firmware = text(f, tiff, &main, 0x0131)?.map(|s| version(&s));
    if let Some(o) = number(f, tiff, &main, 0x0112)? {
        if (1..=8).contains(&o) {
            meta.orientation = o as u8;
        }
    }
    let changed = text(f, tiff, &main, 0x0132)?;

    if let Some(at) = number(f, tiff, &main, 0x8769)? {
        if let Some(exif) = tiff.directory(f, at as u64)? {
            read_exif(f, tiff, &exif, &mut meta)?;
        }
    }
    meta.taken = meta.taken.take().or(changed.and_then(|t| iso_time(&t)));

    // A DNG may keep the maker note here instead.
    if meta.recipe.is_none() {
        if let Some(e) = main.get(0xc634) {
            let note = makernote::read(f, e.at, tiff, meta.model.as_deref().unwrap_or(""))?;
            take_note(&mut meta, note, f.len());
        }
    }

    if is_raw {
        read_pictures(f, tiff, main, &mut meta)?;
    } else if main.next != 0 {
        if let Some(small) = tiff.directory(f, main.next)? {
            let at = number(f, tiff, &small, 0x0201)?;
            let length = number(f, tiff, &small, 0x0202)?;
            if let (Some(at), Some(length)) = (at, length) {
                meta.thumbnail = span(tiff.base + at as u64, length as u64, f.len());
            }
        }
    }
    Ok(Some(meta))
}

fn read_exif(f: &mut impl Bytes, t: Tiff, dir: &Directory, meta: &mut Meta) -> io::Result<()> {
    let ratio = |f: &mut _, tag| -> io::Result<Option<f64>> {
        let Some(e) = dir.get(tag) else { return Ok(None) };
        Ok(t.fraction(f, e)?.filter(|(_, d)| *d != 0).map(|(n, d)| n as f64 / d as f64))
    };
    meta.taken = text(f, t, dir, 0x9003)?.and_then(|s| iso_time(&s));
    meta.shutter = ratio(f, 0x829a)?.filter(|s| *s > 0.0);
    meta.aperture = ratio(f, 0x829d)?.filter(|a| *a > 0.0);
    meta.ev = ratio(f, 0x9204)?;
    meta.iso = number(f, t, dir, 0x8827)?.filter(|i| *i > 0);
    if meta.width == 0 {
        meta.width = number(f, t, dir, 0xa002)?.unwrap_or(0);
        meta.height = number(f, t, dir, 0xa003)?.unwrap_or(0);
    }
    if let Some(e) = dir.get(0x927c) {
        let note = makernote::read(f, e.at, t, meta.model.as_deref().unwrap_or(""))?;
        take_note(meta, note, f.len());
    }
    Ok(())
}

fn take_note(meta: &mut Meta, note: Note, file_length: u64) {
    meta.recipe = note.recipe;
    meta.crop = note.crop;
    meta.focus = note.focus;
    meta.snap = note.snap;
    meta.shutter_count = note.shutter_count;
    meta.preview = note.preview.and_then(|(at, length)| span(at, length, file_length));
}

/// The finished pictures a raw file carries: walks its directories and their
/// children, and keeps the largest JPEG and the smallest one that is still
/// large enough to look at.
fn read_pictures(f: &mut impl Bytes, t: Tiff, main: Directory, meta: &mut Meta) -> io::Result<()> {
    let mut found: Vec<(u32, u32, Span)> = Vec::new();
    let mut waiting = vec![(main, 0)];
    let mut seen = 0;
    while let Some((dir, depth)) = waiting.pop() {
        seen += 1;
        if seen > 16 {
            break;
        }
        let wide = number(f, t, &dir, 0x0100)?.unwrap_or(0);
        let high = number(f, t, &dir, 0x0101)?.unwrap_or(0);
        let compression = number(f, t, &dir, 0x0103)?.unwrap_or(0);
        // 32803 and 34892 are sensor data, which can be JPEG-compressed too.
        let sensor = matches!(number(f, t, &dir, 0x0106)?, Some(32803 | 34892));
        if sensor {
            (meta.width, meta.height) = (wide, high);
        } else if matches!(compression, 6 | 7) {
            let at = match dir.get(0x0111) {
                Some(e) if e.count == 1 => t.number(f, e)?,
                Some(_) => None,
                None => number(f, t, &dir, 0x0201)?,
            };
            let length = match number(f, t, &dir, 0x0117)? {
                Some(n) => Some(n),
                None => number(f, t, &dir, 0x0202)?,
            };
            if let (Some(at), Some(length)) = (at, length) {
                if let Some(s) = span(t.base + at as u64, length as u64, f.len()) {
                    if f.read_at(s.at, 2)? == [0xFF, 0xD8] {
                        found.push((wide, high, s));
                    }
                }
            }
        }
        if depth < 3 {
            if let Some(e) = dir.get(0x014a) {
                for at in t.numbers(f, e)?.into_iter().take(8) {
                    if let Some(d) = t.directory(f, at as u64)? {
                        waiting.push((d, depth + 1));
                    }
                }
            }
            if dir.next != 0 {
                if let Some(d) = t.directory(f, dir.next)? {
                    waiting.push((d, depth + 1));
                }
            }
        }
    }
    let long = |p: &(u32, u32, Span)| p.0.max(p.1);
    meta.developed = found.iter().max_by_key(|p| long(p)).map(|p| p.2);
    if meta.preview.is_none() {
        meta.preview = found.iter().filter(|p| long(p) >= 640).min_by_key(|p| long(p)).map(|p| p.2);
    }
    meta.thumbnail = found.iter().min_by_key(|p| long(p)).map(|p| p.2);
    Ok(())
}

fn text(f: &mut impl Bytes, t: Tiff, d: &Directory, tag: u16) -> io::Result<Option<String>> {
    d.get(tag).map_or(Ok(None), |e| t.text(f, e))
}

fn number(f: &mut impl Bytes, t: Tiff, d: &Directory, tag: u16) -> io::Result<Option<u32>> {
    d.get(tag).map_or(Ok(None), |e| t.number(f, e))
}

/// A span, if it lies inside the file and is not absurd.
fn span(at: u64, length: u64, file_length: u64) -> Option<Span> {
    let inside = at.checked_add(length)? <= file_length;
    (length > 4 && inside).then_some(Span { at, length })
}

/// `2026:12:21 16:04:31` as `2026-12-21T16:04:31`.
fn iso_time(t: &str) -> Option<String> {
    let b = t.as_bytes();
    let digits = |r: std::ops::Range<usize>| b[r].iter().all(u8::is_ascii_digit);
    if !t.is_ascii()
        || b.len() < 19
        || !digits(0..4)
        || !digits(5..7)
        || !digits(8..10)
        || !digits(11..13)
        || &t[..4] == "0000"
    {
        return None;
    }
    Some(format!("{}-{}-{}T{}", &t[..4], &t[5..7], &t[8..10], &t[11..19]))
}

/// The version alone from `RICOH GR IV Ver. 1.20`.
fn version(software: &str) -> String {
    software
        .rsplit(|c: char| c.is_whitespace())
        .find(|w| w.starts_with(|c: char| c.is_ascii_digit()))
        .unwrap_or(software)
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_and_versions() {
        assert_eq!(iso_time("2026:12:21 16:04:31").as_deref(), Some("2026-12-21T16:04:31"));
        assert_eq!(iso_time("0000:00:00 00:00:00"), None);
        assert_eq!(iso_time("yesterday"), None);
        assert_eq!(iso_time("2026:12:21 16:04:\u{FFFD}\u{FFFD}"), None, "damaged text");
        assert_eq!(version("RICOH GR IV Ver. 1.20"), "1.20");
        assert_eq!(version("Capture"), "Capture");
    }

    #[test]
    fn a_file_that_is_no_photo() {
        assert!(read(&b"hello"[..]).unwrap().is_none());
        assert!(read(&b""[..]).unwrap().is_none());
        assert!(read(&b"II\x2A\x00\xFF\xFF\xFF\x7F"[..]).unwrap().is_none());
        assert!(read(&[0xFF, 0xD8, 0xFF, 0xD9][..]).unwrap().is_some(), "a JPEG with nothing to say");
    }
}
