//! The maker note of a GR III, GR IIIx or GR IV: the recipe a photo was
//! developed with, and a few things standard EXIF has no place for.
//!
//! The layout of tag 0x0247 was worked out on a GR III by Rich Adams
//! (github.com/richadams/ricoh-gr3-metadata) and is read by ExifTool. On a
//! GR IV the nine main sliders are in the same places. Three things a GR IV
//! added are not documented by anyone, and are marked `unsure` when used:
//! how it writes the size and strength of grain, how much toning a Cinema look
//! has, and the numbers of the two Cinema bases.

use super::tiff::{Directory, Tiff};
use super::Bytes;
use crate::recipe::{Base, Beside, Look, Param, Values};
use serde::Serialize;
use std::io;

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Note {
    pub recipe: Option<Found>,
    /// The focal length the frame was cropped to, as a 35mm equivalent.
    pub crop: Option<u16>,
    pub focus: Option<String>,
    pub snap: Option<String>,
    pub shutter_count: Option<u32>,
    #[serde(skip)]
    pub preview: Option<(u64, u64)>,
}

/// A recipe read from a photo.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Found {
    pub look: Look,
    pub beside: Beside,
    /// Values read with a guess, or not found at all: worth a look before the
    /// recipe is trusted.
    pub unsure: Vec<Param>,
}

/// `start` is where the maker note begins; `outer` is the file's own directory,
/// which the preview's position is counted from.
pub fn read(file: &mut impl Bytes, start: u64, outer: Tiff, model: &str) -> io::Result<Note> {
    let head = file.read_at(start, 12)?;
    let (order, ifd) = if head.starts_with(b"RICOH\0") {
        (&head[6..8], 8)
    } else if head.starts_with(b"PENTAX \0") {
        (&head[8..10], 10)
    } else {
        return Ok(Note::default());
    };
    let tiff = Tiff { base: start, little: order == b"II" };
    let Some(dir) = tiff.directory(file, ifd)? else { return Ok(Note::default()) };
    let mut tags = Tags { file, tiff, dir };

    let mut note = Note::default();
    if let (Some(size), Some(at)) = (tags.number(0x0003)?, tags.number(0x0004)?) {
        if size > 0 {
            note.preview = Some((outer.base + at as u64, size as u64));
        }
    }
    note.crop = tags.bytes(0x0098)?.get(1).and_then(|c| crop(*c, model));
    note.focus = tags.number(0x000d)?.and_then(focus);
    if note.focus.as_deref() == Some("Snap") {
        note.snap = tags.bytes(0x0099)?.first().and_then(|d| snap(*d)).map(str::to_string);
    }
    note.shutter_count = shutter_count(&tags.bytes(0x005d)?, &tags.bytes(0x0006)?, &tags.bytes(0x0007)?);
    note.recipe = recipe(&mut tags, model)?;
    Ok(note)
}

struct Tags<'a, B: Bytes> {
    file: &'a mut B,
    tiff: Tiff,
    dir: Directory,
}

impl<B: Bytes> Tags<'_, B> {
    fn bytes(&mut self, tag: u16) -> io::Result<Vec<u8>> {
        match self.dir.get(tag) {
            Some(e) => self.tiff.bytes(self.file, e),
            None => Ok(Vec::new()),
        }
    }
    fn number(&mut self, tag: u16) -> io::Result<Option<u32>> {
        match self.dir.get(tag) {
            Some(e) => self.tiff.number(self.file, e),
            None => Ok(None),
        }
    }
}

fn crop(code: u8, model: &str) -> Option<u16> {
    let long = model.contains("IIIx") || model.contains("IVx");
    match (code, long) {
        (0, false) => Some(28),
        (5, false) => Some(35),
        (6, false) => Some(50),
        (0, true) => Some(40),
        (5, true) => Some(50),
        (6, true) => Some(71),
        _ => None,
    }
}

fn focus(code: u32) -> Option<String> {
    let name = match code & 0x7FFF {
        0x02 => "Infinity",
        0x03 => "Manual",
        0x05 => "Pan Focus",
        0x06 => "Auto-area AF",
        0x07 => "Zone Select AF",
        0x08 => "Select AF",
        0x09 => "Pinpoint AF",
        0x0a => "Tracking AF",
        0x0b => "Continuous AF",
        0x0c => "Snap",
        _ => return None,
    };
    Some(name.to_string())
}

fn snap(code: u8) -> Option<&'static str> {
    Some(match code {
        7 => "0.3 m",
        1 => "1 m",
        2 => "1.5 m",
        3 => "2 m",
        4 => "2.5 m",
        6 => "3.5 m",
        5 => "5 m",
        255 => "∞",
        _ => return None,
    })
}

/// The count is masked with the date and time beside it.
fn shutter_count(count: &[u8], date: &[u8], time: &[u8]) -> Option<u32> {
    let count = u32::from_be_bytes(count.try_into().ok()?);
    let date = u32::from_be_bytes(date.try_into().ok()?);
    let time = u32::from_be_bytes([*time.first()?, *time.get(1)?, *time.get(2)?, 0]);
    let n = count ^ date ^ (u32::MAX - time);
    // A real count; a wrong mask gives billions.
    (n < 10_000_000).then_some(n)
}

fn base(code: u32) -> Option<(Base, bool)> {
    let sure = |b| Some((b, true));
    match code {
        256 => sure(Base::Standard),
        257 => sure(Base::Vivid),
        258 => sure(Base::Monotone),
        259 => sure(Base::SoftMonotone),
        260 => sure(Base::HardMonotone),
        261 => sure(Base::HiContrastBw),
        262 => sure(Base::PositiveFilm),
        263 => sure(Base::BleachBypass),
        264 => sure(Base::Retro),
        265 => sure(Base::HdrTone),
        266 => sure(Base::CrossProcessing),
        267 => sure(Base::NegativeFilm),
        // The two numbers after the ones every GR III photo confirms.
        268 => Some((Base::CinemaYellow, false)),
        269 => Some((Base::CinemaGreen, false)),
        _ => None,
    }
}

fn recipe(tags: &mut Tags<impl Bytes>, model: &str) -> io::Result<Option<Found>> {
    let Some((base, known)) = tags.number(0x004f)?.and_then(base) else { return Ok(None) };
    let raw = tags.bytes(0x0247)?;
    if raw.len() < 44 {
        return Ok(None);
    }
    let (values, mut unsure) = settings(&raw, base, model.contains("GR IV"));
    if !known {
        // Nothing about the look can be trusted if the base is a guess, and
        // saying so of one setting is enough to have it looked at.
        unsure.push(Param::Saturation);
        unsure.sort();
        unsure.dedup();
    }
    let look = Look::new(base, values);
    Ok(Some(Found { look, beside: beside(tags)?, unsure }))
}

/// The settings in tag 0x0247, and the ones among them to be checked.
fn settings(raw: &[u8], base: Base, four: bool) -> (Values, Vec<Param>) {
    use Param::*;
    let word = |at: usize| i16::from_le_bytes([raw[at], raw[at + 1]]);
    let mut values = Values::new();
    let mut unsure = Vec::new();
    // −32768 stands for "this base has none", and is dropped with every other
    // value the parameter does not take.
    for (p, at) in [
        (Saturation, 0),
        (Hue, 2),
        (Key, 4),
        (Contrast, 6),
        (Highlight, 8),
        (Shadow, 10),
        (Sharpness, 12),
        (ToningRetro, 16),
        (Shading, 18),
        (Clarity, 20),
        (ToningMono, 26),
        (ToningHdr, 30),
        (HdrLevel, 32),
    ] {
        values.insert(p, word(at));
    }
    // The menu's Off, C and W, which a slot numbers from 1.
    values.insert(ToningBleach, word(28).saturating_add(1));
    // Blue, Magenta and Yellow from 1, which a slot numbers from 0.
    values.insert(ColorTone, word(42).saturating_sub(1));

    let flags = raw[34];
    let signed = |at: usize, mask: u8| {
        let n = raw[at] as i16;
        if flags & mask != 0 {
            -n
        } else {
            n
        }
    };
    values.insert(Filter, (flags & 0x09 == 1) as i16);
    if flags & 0x09 == 1 {
        values.insert(FilterRed, signed(35, 0x10));
        values.insert(FilterGreen, signed(36, 0x20));
        values.insert(FilterBlue, signed(37, 0x40));
    }

    // 1 strong, 3 medium, 5 weak; 0 off; 8 none on this base.
    let step = |code: u8| match code {
        1 => Some(2),
        3 => Some(1),
        5 => Some(0),
        _ => None,
    };
    if let Some(strength) = step(raw[38]) {
        values.insert(Grain, 1);
        values.insert(GrainStrength, strength);
        if four {
            // One known example: 01 03 on a photo whose base ships with grain
            // of high strength and medium size, which this reading gives.
            if let Some(size) = step(raw[39]) {
                values.insert(GrainSize, size);
            }
            unsure.extend([GrainSize, GrainStrength]);
        }
    } else {
        values.insert(Grain, 0);
    }
    if matches!(base, Base::CinemaYellow | Base::CinemaGreen) {
        unsure.push(ToningCinema);
    }
    let has = base.params();
    unsure.retain(|p| has.contains(p));
    (values, unsure)
}

fn beside(tags: &mut Tags<impl Bytes>) -> io::Result<Beside> {
    let white_balance = match tags.number(0x0019)? {
        Some(17) => tags.number(0x0050)?.filter(|n| *n > 0 && *n < 53190).map(|n| format!("{} K", 53190 - n)),
        Some(code) => match code {
            0 => Some("Auto"),
            1 => Some("Daylight"),
            2 => Some("Shade"),
            3 | 6 | 7 | 8 | 11 => Some("Fluorescent"),
            4 => Some("Tungsten"),
            5 | 0xffff => Some("Manual"),
            10 => Some("Cloudy"),
            14 => Some("Multi Auto"),
            15 => Some("CTE"),
            _ => None,
        }
        .map(str::to_string),
        None => None,
    };
    let colour = tags.bytes(0x0222)?;
    let shift = |at: usize| colour.get(at).map_or(0, |b| *b as i8);
    let highlight_correction = match tags.bytes(0x0069)?.get(1) {
        Some(0) => Some("Off"),
        Some(1) => Some("On"),
        Some(2) => Some("Auto"),
        _ => None,
    };
    let shadow_correction = match tags.bytes(0x0079)?[..] {
        [0, ..] => Some("Off"),
        [1, 1, ..] => Some("Weak"),
        [1, 2, ..] => Some("Normal"),
        [1, 3, ..] => Some("Strong"),
        [2, ..] => Some("Auto"),
        _ => None,
    };
    Ok(Beside {
        white_balance,
        // Stored with blue positive; people write amber.
        shift_amber: shift(16).saturating_neg(),
        shift_green: shift(17),
        highlight_correction: highlight_correction.map(str::to_string),
        shadow_correction: shadow_correction.map(str::to_string),
        ..Beside::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use Param::*;

    fn unhex(s: &str) -> Vec<u8> {
        (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
    }

    fn read(hex: &str, base: Base) -> Look {
        Look::new(base, settings(&unhex(hex), base, false).0)
    }

    fn check(look: &Look, want: &[(Param, i16)]) {
        for (p, v) in want {
            assert_eq!(look.get(*p), Some(*v), "{p:?} in {look:?}");
        }
    }

    // The bytes below are from real GR III photos, published with the settings
    // each was taken with: github.com/richadams/ricoh-gr3-metadata.

    #[test]
    fn the_main_sliders_of_real_photos() {
        let photos = [
            (
                "fcfffdfffeffffff0000010002000080008003000400ffffffffffffffffffffffff0800000008000000ffff",
                [-4, -3, -2, -1, 0, 1, 2, 3, 4],
            ),
            (
                "feff010003000400fdfffcff000000800080ffff0200ffffffffffffffffffffffff0800000008000000ffff",
                [-2, 1, 3, 4, -3, -4, 0, -1, 2],
            ),
            (
                "0200ffff040000000400feff0300008000800100fcffffffffffffffffffffffffff0800000008000000ffff",
                [2, -1, 4, 0, 4, -2, 3, 1, -4],
            ),
        ];
        let order = [Saturation, Hue, Key, Contrast, Highlight, Shadow, Sharpness, Shading, Clarity];
        for (hex, want) in photos {
            let look = read(hex, Base::Standard);
            for (p, v) in order.into_iter().zip(want) {
                assert_eq!(look.get(p), Some(v), "{p:?}");
            }
        }
    }

    #[test]
    fn black_and_white_filter_grain_and_toning_of_real_photos() {
        check(
            &read(
                "008000800100feff00000000ffff008000800000fdffffffffff0100ffffffffffff010a461405000000ffff",
                Base::Monotone,
            ),
            &[
                (ToningMono, 1),
                (Filter, 1),
                (FilterRed, 10),
                (FilterGreen, 70),
                (FilterBlue, 20),
                (Grain, 1),
                (GrainStrength, 0),
            ],
        );
        check(
            &read(
                "008000800100feff00000000ffff008000800000fdffffffffff0500ffffffffffff61780a0a01000000ffff",
                Base::Monotone,
            ),
            &[(ToningMono, 5), (FilterRed, 120), (FilterGreen, -10), (FilterBlue, -10), (GrainStrength, 2)],
        );
        check(
            &read(
                "008000800100feff00000000ffff008000800000fdffffffffff0400ffffffffffff0000000000000000ffff",
                Base::Monotone,
            ),
            &[(ToningMono, 4), (Filter, 0), (Grain, 0), (Key, 1), (Contrast, -2), (Clarity, -3)],
        );
    }

    #[test]
    fn the_settings_only_one_base_has() {
        let bleach =
            "00000000040004000400000000000080008000000000ffffffffffff0200ffffffff0800000008000000ffff";
        check(&read(bleach, Base::BleachBypass), &[(ToningBleach, 3), (Key, 4), (Contrast, 4)]);
        let retro =
            "000000000200fdff00000000fdff0080fefffdff0000ffffffffffffffffffffffff0800000008000000ffff";
        check(&read(retro, Base::Retro), &[(ToningRetro, -2), (Shading, -3)]);
        let hdr = "02000000008000800080008000800080008012000080ffffffffffffffff020002000800000008000000ffff";
        check(&read(hdr, Base::HdrTone), &[(Saturation, 2), (ToningHdr, 2), (HdrLevel, 2)]);
        let cross =
            "00000000000000000000000000000080008000000000ffffffffffffffffffffffff08000000080000000300";
        check(&read(cross, Base::CrossProcessing), &[(ColorTone, 2)]);
    }

    #[test]
    fn what_no_one_has_confirmed_is_marked() {
        let mut raw =
            unhex("008000800000000000000000010000800080000000000000ffff0000ffffffffffff0000000000000000ffff");
        raw[38..40].copy_from_slice(&[1, 3]);
        let (values, unsure) = settings(&raw, Base::HiContrastBw, true);
        let look = Look::new(Base::HiContrastBw, values);
        // Exactly what the camera ships Hi-Contrast B&W with.
        assert_eq!(look, Look::factory(Base::HiContrastBw));
        assert_eq!(unsure, [GrainSize, GrainStrength]);

        let (_, unsure) = settings(&raw, Base::Standard, true);
        assert!(unsure.is_empty(), "a base without grain has none to doubt");
        let (_, unsure) = settings(&raw, Base::CinemaYellow, true);
        assert!(unsure.contains(&ToningCinema));
    }

    #[test]
    fn the_shutter_count_is_unmasked() {
        let (date, time) = ([0x07, 0xEA, 12, 21], [16, 4, 31]);
        let mask = u32::from_be_bytes(date) ^ (u32::MAX - u32::from_be_bytes([16, 4, 31, 0]));
        assert_eq!(shutter_count(&(4551 ^ mask).to_be_bytes(), &date, &time), Some(4551));
        assert_eq!(shutter_count(&[1, 2, 3, 4], &date, &time), None);
        assert_eq!(shutter_count(&[], &[], &[]), None);
    }
}
