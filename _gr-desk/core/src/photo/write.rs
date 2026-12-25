//! Files laid out as a GR lays them out, for the demo card and the tests.
//! ExifTool reads them as a RICOH GR IV's; no camera ever will.

use crate::recipe::{Base, Beside, Look, Param};

pub struct Shot<'a> {
    /// The finished picture, as a plain JPEG.
    pub picture: &'a [u8],
    /// A small copy of it, kept inside the file for browsing.
    pub preview: &'a [u8],
    pub model: &'a str,
    /// `2026-12-21T16:04:31`.
    pub taken: &'a str,
    pub orientation: u8,
    pub shutter: (u32, u32),
    /// Tenths: 28 is F2.8.
    pub aperture: u32,
    pub iso: u16,
    /// Thirds of a stop.
    pub ev: i32,
    /// 0 for the full frame, 5 for 35mm, 6 for 50mm.
    pub crop: u8,
    /// Snap focus at 2.5 m; Select AF otherwise.
    pub snap: bool,
    pub look: &'a Look,
    pub beside: &'a Beside,
    pub shutter_count: u32,
}

const BYTE: u16 = 1;
const TEXT: u16 = 2;
const SHORT: u16 = 3;
const LONG: u16 = 4;
const RATIO: u16 = 5;
const RAW: u16 = 7;
const SIGNED_RATIO: u16 = 10;

/// A TIFF directory being put together. Offsets inside it are filled in by
/// `lay`, once it is known where it goes.
#[derive(Default)]
struct Table {
    entries: Vec<(u16, u16, u32, Vec<u8>)>,
}

impl Table {
    fn put(&mut self, tag: u16, kind: u16, value: Vec<u8>) {
        let unit = match kind {
            SHORT => 2,
            LONG => 4,
            RATIO | SIGNED_RATIO => 8,
            _ => 1,
        };
        self.entries.push((tag, kind, (value.len() / unit) as u32, value));
    }
    fn text(&mut self, tag: u16, s: &str) {
        self.put(tag, TEXT, [s.as_bytes(), &[0]].concat());
    }
    fn short(&mut self, tag: u16, n: u16) {
        self.put(tag, SHORT, n.to_le_bytes().to_vec());
    }
    fn long(&mut self, tag: u16, n: u32) {
        self.put(tag, LONG, n.to_le_bytes().to_vec());
    }
    fn ratio(&mut self, tag: u16, n: u32, d: u32) {
        self.put(tag, RATIO, [n.to_le_bytes(), d.to_le_bytes()].concat());
    }

    /// How many bytes `lay` gives.
    fn length(&self) -> u32 {
        let outside = |v: &Vec<u8>| if v.len() > 4 { v.len().next_multiple_of(2) } else { 0 };
        (6 + self.entries.len() * 12 + self.entries.iter().map(|e| outside(&e.3)).sum::<usize>()) as u32
    }

    /// The directory's bytes for a place `at` bytes from its base.
    fn lay(mut self, at: u32, next: u32) -> Vec<u8> {
        self.entries.sort_by_key(|e| e.0);
        let mut out = (self.entries.len() as u16).to_le_bytes().to_vec();
        let mut values: Vec<u8> = Vec::new();
        let first_value = at + 6 + self.entries.len() as u32 * 12;
        for (tag, kind, count, mut value) in self.entries {
            out.extend(tag.to_le_bytes());
            out.extend(kind.to_le_bytes());
            out.extend(count.to_le_bytes());
            if value.len() <= 4 {
                value.resize(4, 0);
                out.extend(value);
            } else {
                out.extend((first_value + values.len() as u32).to_le_bytes());
                values.extend(&value);
                values.resize(values.len().next_multiple_of(2), 0);
            }
        }
        out.extend(next.to_le_bytes());
        out.extend(values);
        out
    }
}

fn clock(taken: &str) -> ([u8; 4], [u8; 3]) {
    let n = |r: std::ops::Range<usize>| taken.get(r).and_then(|s| s.parse::<u16>().ok()).unwrap_or(1);
    let year = n(0..4).to_be_bytes();
    ([year[0], year[1], n(5..7) as u8, n(8..10) as u8], [n(11..13) as u8, n(14..16) as u8, n(17..19) as u8])
}

fn tone_code(b: Base) -> u16 {
    match b {
        Base::Standard => 256,
        Base::Vivid => 257,
        Base::Monotone => 258,
        Base::SoftMonotone => 259,
        Base::HardMonotone => 260,
        Base::HiContrastBw => 261,
        Base::PositiveFilm => 262,
        Base::BleachBypass => 263,
        Base::Retro => 264,
        Base::HdrTone => 265,
        Base::CrossProcessing => 266,
        Base::NegativeFilm => 267,
        Base::CinemaYellow => 268,
        Base::CinemaGreen => 269,
    }
}

/// Tag 0x0247 for `look`.
fn settings(look: &Look) -> Vec<u8> {
    use Param::*;
    let mut out = [0u8; 44];
    let mut word = |at: usize, n: i16| out[at..at + 2].copy_from_slice(&n.to_le_bytes());
    let none = i16::MIN;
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
    ] {
        word(at, look.get(p).unwrap_or(none));
    }
    word(14, none);
    word(22, -1);
    word(24, -1);
    word(26, look.get(ToningMono).unwrap_or(-1));
    word(28, look.get(ToningBleach).map_or(-1, |n| n - 1));
    word(30, look.get(ToningHdr).unwrap_or(-1));
    word(32, look.get(HdrLevel).unwrap_or(-1));
    word(40, 8);
    word(42, look.get(ColorTone).map_or(-1, |n| n + 1));
    out[34] = 8;
    if let Some(on) = look.get(Filter) {
        out[34] = 0;
        if on == 1 {
            out[34] = 1;
            for (i, p) in [FilterRed, FilterGreen, FilterBlue].into_iter().enumerate() {
                let n = look.get(p).unwrap_or(0);
                out[35 + i] = n.unsigned_abs() as u8;
                if n < 0 {
                    out[34] |= 0x10 << i;
                }
            }
        }
    }
    let code = |n: i16| [5, 3, 1][n as usize];
    out[38] = match look.get(Grain) {
        None => 8,
        Some(0) => 0,
        Some(_) => {
            out[39] = code(look.get(GrainSize).unwrap_or(1));
            code(look.get(GrainStrength).unwrap_or(1))
        }
    };
    out.to_vec()
}

/// The maker note. `preview` is where the small picture starts, counted from
/// the file's TIFF header.
fn maker_note(s: &Shot, preview: u32) -> Vec<u8> {
    let (date, time) = clock(s.taken);
    let mask = u32::from_be_bytes(date) ^ (u32::MAX - u32::from_be_bytes([time[0], time[1], time[2], 0]));
    let (w, h) = super::jpeg_size(s.preview).unwrap_or((0, 0));
    let mut t = Table::default();
    t.put(0x0000, BYTE, vec![15, 2, 3, 0]);
    t.put(0x0002, SHORT, [(w as u16).to_le_bytes(), (h as u16).to_le_bytes()].concat());
    t.long(0x0003, s.preview.len() as u32);
    t.long(0x0004, preview);
    t.put(0x0006, RAW, date.to_vec());
    t.put(0x0007, RAW, time.to_vec());
    t.short(0x000d, if s.snap { 0x0c } else { 0x08 });
    let kelvin = s.beside.white_balance.as_deref().and_then(|w| w.strip_suffix(" K")?.parse::<u16>().ok());
    t.short(
        0x0019,
        match s.beside.white_balance.as_deref() {
            _ if kelvin.is_some() => 17,
            Some("Daylight") => 1,
            Some("Shade") => 2,
            Some("Fluorescent") => 3,
            Some("Tungsten") => 4,
            Some("Cloudy") => 10,
            Some("Multi Auto") => 14,
            Some("CTE") => 15,
            _ => 0,
        },
    );
    t.short(0x0050, kelvin.map_or(0, |k| 53190 - k));
    t.short(0x004f, tone_code(s.look.base));
    t.put(0x005d, RAW, (s.shutter_count ^ mask).to_be_bytes().to_vec());
    let highlight = match s.beside.highlight_correction.as_deref() {
        Some("On") => 1,
        Some("Auto") => 2,
        _ => 0,
    };
    t.put(0x0069, RAW, vec![(highlight > 0) as u8, highlight, 0, 0]);
    t.put(
        0x0079,
        BYTE,
        match s.beside.shadow_correction.as_deref() {
            Some("Weak") => vec![1, 1],
            Some("Normal") => vec![1, 2],
            Some("Strong") => vec![1, 3],
            Some("Auto") => vec![2, 4],
            _ => vec![0, 0],
        },
    );
    t.put(0x0098, BYTE, vec![0, s.crop, 0]);
    t.put(0x0099, BYTE, vec![if s.snap { 4 } else { 0 }, 0, 0]);
    let mut colour = vec![0u8; 18];
    colour[16] = (-s.beside.shift_amber) as u8;
    colour[17] = s.beside.shift_green as u8;
    t.put(0x0222, RAW, colour);
    t.put(0x0247, RAW, settings(s.look));
    [b"RICOH\0II".to_vec(), t.lay(8, 0)].concat()
}

fn exif(s: &Shot) -> Table {
    let taken = s.taken.replace('-', ":").replace('T', " ");
    let focal = match s.crop {
        5 => 35,
        6 => 50,
        _ => 28,
    };
    let mut t = Table::default();
    t.ratio(0x829a, s.shutter.0, s.shutter.1);
    t.ratio(0x829d, s.aperture, 10);
    t.short(0x8827, s.iso);
    t.text(0x9003, &taken);
    t.put(0x9204, SIGNED_RATIO, [s.ev.to_le_bytes(), 3i32.to_le_bytes()].concat());
    t.ratio(0x920a, 183, 10);
    t.short(0xa405, focal);
    t
}

fn camera(s: &Shot) -> Table {
    let mut t = Table::default();
    t.text(0x010f, "RICOH IMAGING COMPANY, LTD.");
    t.text(0x0110, s.model);
    t.short(0x0112, s.orientation as u16);
    t.text(0x0131, &format!("{} Ver. 1.20", s.model));
    t.text(0x0132, &s.taken.replace('-', ":").replace('T', " "));
    t
}

/// The picture as a JPEG with everything a GR writes beside it. The preview
/// goes after the end of the picture, out of the first read's reach.
pub fn jpeg(s: &Shot) -> Vec<u8> {
    let note_length = maker_note(s, 0).len();
    let mut main = camera(s);
    main.long(0x8769, 0);
    let mut inner = exif(s);
    inner.put(0x927c, RAW, vec![0; note_length]);
    let inner_at = 8 + main.length();
    let block = 8 + main.length() + inner.length();
    // From the TIFF header: the block, then the rest of the picture.
    let preview_at = block + s.picture.len() as u32 - 2;

    let mut main = camera(s);
    main.long(0x8769, inner_at);
    let mut inner = exif(s);
    inner.put(0x927c, RAW, maker_note(s, preview_at));

    let mut out = vec![0xFF, 0xD8, 0xFF, 0xE1];
    out.extend(((block + 8) as u16).to_be_bytes());
    out.extend(b"Exif\0\0II\x2A\0\x08\0\0\0");
    out.extend(main.lay(8, 0));
    out.extend(inner.lay(inner_at, 0));
    out.extend(&s.picture[2..]);
    out.extend(s.preview);
    out
}

/// A stand-in for the raw file: a DNG's structure around the finished picture
/// and a sensor image of a few empty bytes.
pub fn dng(s: &Shot) -> Vec<u8> {
    let (w, h) = super::jpeg_size(s.picture).unwrap_or((0, 0));
    let sensor = vec![0u8; 64];
    let build = |at: [u32; 6]| -> Vec<u8> {
        let [exif_at, sensor_dir, picture_dir, picture, preview, sensor_at] = at;
        let mut main = camera(s);
        main.put(0xc612, BYTE, vec![1, 4, 0, 0]);
        main.long(0x8769, exif_at);
        main.put(0x014a, LONG, [sensor_dir.to_le_bytes(), picture_dir.to_le_bytes()].concat());
        main.put(0xc634, BYTE, maker_note(s, preview));

        let mut raw = Table::default();
        raw.long(0x0100, 6192);
        raw.long(0x0101, 4128);
        raw.short(0x0103, 1);
        raw.short(0x0106, 32803);
        raw.long(0x0111, sensor_at);
        raw.long(0x0117, sensor.len() as u32);

        let mut full = Table::default();
        full.long(0x00fe, 1);
        full.long(0x0100, w);
        full.long(0x0101, h);
        full.short(0x0103, 7);
        full.short(0x0106, 6);
        full.long(0x0111, picture);
        full.long(0x0117, s.picture.len() as u32);

        let mut out = b"II\x2A\0\x08\0\0\0".to_vec();
        let mut starts = Vec::new();
        for table in [main, exif(s), raw, full] {
            starts.push(out.len() as u32);
            let here = out.len() as u32;
            out.extend(table.lay(here, 0));
        }
        starts.push(out.len() as u32);
        out.extend(s.picture);
        starts.push(out.len() as u32);
        out.extend(s.preview);
        starts.push(out.len() as u32);
        out.extend(&sensor);
        // The places found this time, for the next.
        out.extend(starts[1..].iter().flat_map(|n| n.to_le_bytes()));
        out
    };
    // Every table keeps its length whatever the offsets are, so a first pass
    // finds the places and a second one writes them.
    let first = build([0; 6]);
    let tail = &first[first.len() - 24..];
    let mut places = [0u32; 6];
    for (p, b) in places.iter_mut().zip(tail.chunks_exact(4)) {
        *p = u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
    }
    let mut out = build(places);
    out.truncate(out.len() - 24);
    out
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::photo::{read_meta, Meta};
    use crate::recipe::BASES;
    use std::process::Command;
    use std::sync::OnceLock;

    pub fn picture(w: usize, h: usize, shade: u8) -> Vec<u8> {
        let pixels: Vec<u8> = (0..w * h).flat_map(|i| [shade, (i % w / 4) as u8, 90]).collect();
        let mut out = Vec::new();
        jpeg_encoder::Encoder::new(&mut out, 80)
            .encode(&pixels, w as u16, h as u16, jpeg_encoder::ColorType::Rgb)
            .unwrap();
        out
    }

    fn with_shot<T>(look: &Look, beside: &Beside, f: impl FnOnce(&Shot) -> T) -> T {
        static PICTURES: OnceLock<(Vec<u8>, Vec<u8>)> = OnceLock::new();
        let (picture, preview) = PICTURES.get_or_init(|| (picture(1200, 800, 120), picture(720, 480, 60)));
        f(&Shot {
            picture,
            preview,
            model: "RICOH GR IV",
            taken: "2026-12-21T16:04:31",
            orientation: 6,
            shutter: (1, 250),
            aperture: 28,
            iso: 400,
            ev: -1,
            crop: 5,
            snap: true,
            look,
            beside,
            shutter_count: 4551,
        })
    }

    fn check(meta: &Meta, look: &Look, beside: &Beside) {
        assert_eq!(meta.model.as_deref(), Some("RICOH GR IV"));
        assert_eq!(meta.firmware.as_deref(), Some("1.20"));
        assert_eq!(meta.taken.as_deref(), Some("2026-12-21T16:04:31"));
        assert_eq!((meta.orientation, meta.iso, meta.crop), (6, Some(400), Some(35)));
        assert_eq!((meta.shutter, meta.aperture), (Some(0.004), Some(2.8)));
        assert!((meta.ev.unwrap() + 1.0 / 3.0).abs() < 1e-9);
        assert_eq!((meta.focus.as_deref(), meta.snap.as_deref()), (Some("Snap"), Some("2.5 m")));
        assert_eq!(meta.shutter_count, Some(4551));
        let found = meta.recipe.as_ref().expect("a recipe");
        assert_eq!(&found.beside, beside);
        for (p, v) in &look.values {
            // Not in the file at all on a Cinema look, and meaningless with
            // the effect off.
            let skip = *p == Param::ToningCinema || p.depends_on().is_some_and(|d| look.get(d) == Some(0));
            if !skip {
                assert_eq!(found.look.get(*p), Some(*v), "{:?} {p:?}", look.base);
            }
        }
    }

    fn looks() -> Vec<Look> {
        BASES
            .iter()
            .flat_map(|b| {
                let edge = |low: bool| {
                    let v = |p: Param| match (p, low) {
                        // Shown as Off on a slot, and not something a photo
                        // records.
                        (Param::ToningBleach | Param::HdrLevel, true) => 1,
                        (_, true) => p.range().0,
                        (_, false) => p.range().1,
                    };
                    Look::new(*b, b.params().into_iter().map(|p| (p, v(p))).collect())
                };
                [Look::factory(*b), edge(true), edge(false)]
            })
            .collect()
    }

    fn beside() -> Beside {
        Beside {
            white_balance: Some("5200 K".into()),
            shift_amber: 6,
            shift_green: -2,
            highlight_correction: Some("Auto".into()),
            shadow_correction: Some("Normal".into()),
            ..Beside::default()
        }
    }

    #[test]
    fn a_jpeg_and_a_dng_give_back_the_recipe() {
        for look in looks() {
            with_shot(&look, &beside(), |s| {
                let file = jpeg(s);
                let meta = read_meta(&file[..]).unwrap().unwrap();
                check(&meta, &look, &beside());
                assert_eq!((meta.width, meta.height), (1200, 800));
                let p = meta.preview.unwrap();
                assert_eq!(&file[p.at as usize..][..p.length as usize], s.preview);

                let file = dng(s);
                let meta = read_meta(&file[..]).unwrap().unwrap();
                check(&meta, &look, &beside());
                assert_eq!((meta.width, meta.height), (6192, 4128));
                let p = meta.preview.unwrap();
                assert_eq!(&file[p.at as usize..][..p.length as usize], s.preview);
                let d = meta.developed.unwrap();
                assert_eq!(&file[d.at as usize..][..d.length as usize], s.picture);
            });
        }
    }

    /// A card pulled out while it was being written leaves files like these.
    #[test]
    fn damaged_files_are_read_or_refused_but_never_a_crash() {
        let mut seed = 0x9E37_79B9_7F4A_7C15u64;
        let mut random = |below: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % below as u64) as usize
        };
        with_shot(&Look::factory(Base::Monotone), &beside(), |s| {
            for whole in [jpeg(s), dng(s)] {
                for round in 0..3000 {
                    let mut file = whole.clone();
                    if round % 3 == 0 {
                        file.truncate(random(4000));
                    }
                    for _ in 0..1 + random(12) {
                        // The structure is all near the start.
                        let at = random(file.len().clamp(1, 1600));
                        if let Some(b) = file.get_mut(at) {
                            *b = random(256) as u8;
                        }
                    }
                    let _ = read_meta(&file[..]);
                }
            }
        });
    }

    /// ExifTool knows these files from real cameras; this app's reader knows
    /// them only from its own writer. Set EXIFTOOL to run the comparison.
    #[test]
    fn exiftool_agrees() {
        let Ok(tool) = std::env::var("EXIFTOOL") else { return };
        let mut look = Look::factory(Base::PositiveFilm);
        look.values.insert(Param::Saturation, 2);
        look.values.insert(Param::Clarity, -3);
        let dir = tempfile::tempdir().unwrap();
        with_shot(&look, &beside(), |s| {
            std::fs::write(dir.path().join("a.JPG"), jpeg(s)).unwrap();
            std::fs::write(dir.path().join("a.DNG"), dng(s)).unwrap();
        });
        for name in ["a.JPG", "a.DNG"] {
            let run = Command::new("perl")
                .args([&tool, "-s", "-a", "-warning", "-error", "-Model", "-ImageTone", "-DateTimeOriginal"])
                .args(["-Saturation", "-HighLowKey", "-Contrast", "-ContrastHighlight", "-ContrastShadow"])
                .args(["-Clarity", "-WhiteBalance", "-ColorTemperature", "-WBShiftAB", "-WBShiftGM"])
                .args(["-CropMode", "-FocusMode", "-ShutterCount", "-DynamicRangeExpansion"])
                .args(["-ShadowCorrection", "-PreviewImageSize", "-PreviewImageLength", "-ExposureTime"])
                .arg(dir.path().join(name))
                .output()
                .unwrap();
            let text = String::from_utf8_lossy(&run.stdout).to_string();
            let has = |name: &str, value: &str| {
                let found = text
                    .lines()
                    .any(|l| l.split_once(':').is_some_and(|(k, v)| k.trim() == name && v.trim() == value));
                assert!(found, "{name}: {value} is not in\n{text}");
            };
            has("Model", "RICOH GR IV");
            has("ImageTone", "Positive Film");
            has("DateTimeOriginal", "2026:12:21 16:04:31");
            has("Saturation", "2");
            has("HighLowKey", "-1");
            has("Contrast", "3");
            has("ContrastHighlight", "-1");
            has("ContrastShadow", "-2");
            has("Clarity", "-3");
            has("WhiteBalance", "Kelvin");
            has("ColorTemperature", "5200");
            has("WBShiftAB", "-6");
            has("WBShiftGM", "-2");
            has("CropMode", "Medium");
            has("FocusMode", "Snap");
            has("ShutterCount", "4551");
            has("ShadowCorrection", "Normal");
            has("PreviewImageSize", "720x480");
            has("ExposureTime", "1/250");
            assert!(!text.contains("Error"), "{text}");
            assert!(!text.contains("Warning"), "{text}");
        }
    }
}
