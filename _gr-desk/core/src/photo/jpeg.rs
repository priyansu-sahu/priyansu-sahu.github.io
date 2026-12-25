//! JPEG structure: where the EXIF block is, how large the picture is, and
//! turning a small embedded picture upright.

use super::Bytes;
use std::io;

pub struct Layout {
    /// Where the EXIF block's TIFF header starts.
    pub exif: Option<u64>,
    pub size: Option<(u32, u32)>,
}

/// Walks the segments up to the picture data.
pub fn layout(file: &mut impl Bytes) -> io::Result<Option<Layout>> {
    if file.read_at(0, 2)? != [0xFF, 0xD8] {
        return Ok(None);
    }
    let mut found = Layout { exif: None, size: None };
    let mut at = 2u64;
    // A camera writes about ten segments; the limit is for damaged files.
    for _ in 0..200 {
        let head = file.read_at(at, 4)?;
        if head.len() < 4 || head[0] != 0xFF {
            break;
        }
        let marker = head[1];
        // Padding between segments.
        if marker == 0xFF {
            at += 1;
            continue;
        }
        // Start of the picture data, or the end of the file.
        if marker == 0xDA || marker == 0xD9 {
            break;
        }
        let length = u16::from_be_bytes([head[2], head[3]]) as u64;
        if length < 2 {
            break;
        }
        match marker {
            0xE1 if found.exif.is_none() => {
                if file.read_at(at + 4, 6)? == *b"Exif\0\0" {
                    found.exif = Some(at + 10);
                }
            }
            // Every start-of-frame marker; C4, C8 and CC are other things.
            0xC0..=0xCF if !matches!(marker, 0xC4 | 0xC8 | 0xCC) => {
                let f = file.read_at(at + 5, 4)?;
                if f.len() == 4 {
                    let high = u16::from_be_bytes([f[0], f[1]]) as u32;
                    let wide = u16::from_be_bytes([f[2], f[3]]) as u32;
                    found.size = Some((wide, high));
                }
            }
            _ => {}
        }
        at += 2 + length;
    }
    Ok(Some(found))
}

/// The width and height of a JPEG held in memory.
pub fn size_of(jpeg: &[u8]) -> Option<(u32, u32)> {
    let mut bytes = jpeg;
    layout(&mut bytes).ok().flatten()?.size
}

/// `jpeg` with a note of how it has to be turned, for the pictures a GR
/// embeds in its files without one. Every browser engine follows the note,
/// so nothing has to be decoded and encoded again.
pub fn upright(jpeg: Vec<u8>, orientation: u8) -> Vec<u8> {
    if !(2..=8).contains(&orientation) || jpeg.len() < 4 || jpeg[..2] != [0xFF, 0xD8] {
        return jpeg;
    }
    let mut bytes = &jpeg[..];
    if matches!(layout(&mut bytes), Ok(Some(Layout { exif: Some(_), .. }))) {
        return jpeg;
    }
    let mut out = Vec::with_capacity(jpeg.len() + 36);
    out.extend_from_slice(&[0xFF, 0xD8, 0xFF, 0xE1, 0x00, 0x22]);
    out.extend_from_slice(b"Exif\0\0MM\0\x2A\0\0\0\x08");
    // One entry: orientation, one 16-bit number.
    out.extend_from_slice(&[0, 1, 0x01, 0x12, 0, 3, 0, 0, 0, 1, 0, orientation, 0, 0]);
    out.extend_from_slice(&[0, 0, 0, 0]);
    out.extend_from_slice(&jpeg[2..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_turned_picture_reads_back_with_its_orientation() {
        let plain = [&[0xFF, 0xD8][..], &[0xFF, 0xD9]].concat();
        let turned = upright(plain.clone(), 6);
        let mut bytes = &turned[..];
        let at = layout(&mut bytes).unwrap().unwrap().exif.expect("an EXIF block");
        let (tiff, first) = super::super::tiff::Tiff::open(&mut bytes, at).unwrap().unwrap();
        let dir = tiff.directory(&mut bytes, first).unwrap().unwrap();
        let entry = dir.get(0x0112).unwrap();
        assert_eq!(tiff.number(&mut bytes, entry).unwrap(), Some(6));
        assert!(turned.ends_with(&[0xFF, 0xD9]));

        assert_eq!(upright(plain.clone(), 1), plain, "an upright picture is left alone");
        assert_eq!(upright(turned.clone(), 3), turned, "and so is one that already says");
    }

    #[test]
    fn rubbish_is_not_a_jpeg() {
        assert!(layout(&mut &b"not a jpeg"[..]).unwrap().is_none());
        assert_eq!(size_of(&[]), None);
        // A segment that runs past the end of the file.
        assert_eq!(size_of(&[0xFF, 0xD8, 0xFF, 0xE1, 0xFF, 0xFF, 0x00]), None);
    }
}
