//! The 56 bytes a Custom slot (C1 to C3) holds.
//!
//! ```text
//! 0     format version: 1
//! 1     never read by the camera
//! 2     base
//! 3     number of pairs
//! 4..   pairs of (parameter id, signed value), by rising id
//!       zeros up to 56
//! ```
//!
//! The camera accepts a slot only when every pair its base needs is there, in
//! order, with a value it knows. `check` applies the same rules, so nothing
//! the camera would refuse is ever sent.

use super::schema::{Base, Param, Values};
use super::Look;

pub const BLOB_LENGTH: usize = 56;
const VERSION: u8 = 1;

/// The id of `p` in a slot. A filter percentage needs 16 bits and so takes
/// two: the high byte under this id, the low byte under the next.
fn id(p: Param) -> u8 {
    use Param::*;
    match p {
        Saturation => 0x00,
        Hue => 0x01,
        Key => 0x02,
        Contrast => 0x03,
        Highlight => 0x04,
        Shadow => 0x05,
        Sharpness => 0x06,
        ToningMono => 0x07,
        ToningCinema => 0x08,
        ToningBleach => 0x09,
        ToningRetro => 0x0a,
        ToningHdr => 0x0b,
        Filter => 0x0c,
        FilterRed => 0x0d,
        FilterGreen => 0x0f,
        FilterBlue => 0x11,
        Shading => 0x13,
        Clarity => 0x14,
        Grain => 0x15,
        GrainSize => 0x16,
        GrainStrength => 0x17,
        HdrLevel => 0x18,
        ColorTone => 0x19,
    }
}

fn is_wide(p: Param) -> bool {
    matches!(p, Param::FilterRed | Param::FilterGreen | Param::FilterBlue)
}

pub fn encode(look: &Look) -> [u8; BLOB_LENGTH] {
    let mut out = [0u8; BLOB_LENGTH];
    out[0] = VERSION;
    out[2] = look.base.code();
    let mut at = 4;
    let mut pair = |id: u8, value: u8| {
        out[at] = id;
        out[at + 1] = value;
        at += 2;
    };
    for p in look.base.params() {
        let value = look.get(p).unwrap_or_else(|| look.base.factory(p));
        if is_wide(p) {
            let [high, low] = value.to_be_bytes();
            pair(id(p), high);
            pair(id(p) + 1, low);
        } else {
            pair(id(p), value as i8 as u8);
        }
    }
    out[3] = ((at - 4) / 2) as u8;
    out
}

/// Reads a slot, or says why the camera would not take it.
pub fn decode(bytes: &[u8]) -> Result<Look, String> {
    if bytes.len() != BLOB_LENGTH {
        return Err(format!("{} bytes long instead of {BLOB_LENGTH}", bytes.len()));
    }
    if bytes[0] > VERSION {
        return Err(format!("in format {}, which is newer than this app knows", bytes[0]));
    }
    let base = Base::from_code(bytes[2])
        .ok_or_else(|| format!("based on image {}, which a GR IV does not have", bytes[2]))?;
    let mut at = 4;
    let mut take = |want: u8, label: &str| -> Result<u8, String> {
        let (found, value) = (bytes[at], bytes[at + 1]);
        at += 2;
        if found == want {
            Ok(value)
        } else {
            Err(format!("missing {label}"))
        }
    };
    let mut values = Values::new();
    for p in base.params() {
        let value = if is_wide(p) {
            let high = take(id(p), p.label())?;
            let low = take(id(p) + 1, p.label())?;
            i16::from_be_bytes([high, low])
        } else {
            take(id(p), p.label())? as i8 as i16
        };
        if !p.accepts(value) {
            return Err(format!("set to {value} for {}, which the camera refuses", p.label()));
        }
        values.insert(p, value);
    }
    Ok(Look { base, values })
}

/// Whether the camera would take these bytes.
pub fn check(bytes: &[u8]) -> Result<(), String> {
    decode(bytes).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recipe::BASES;
    use Param::*;

    /// The look Ricoh's own app falls back on, byte for byte: Standard with
    /// nine parameters at 0.
    #[test]
    fn standard_matches_ricohs_own_bytes() {
        let mut want = [0u8; 56];
        want[..4].copy_from_slice(&[1, 0, 0, 9]);
        for (i, id) in [0, 1, 2, 3, 4, 5, 6, 0x13, 0x14].iter().enumerate() {
            want[4 + i * 2] = *id;
        }
        assert_eq!(encode(&Look::factory(Base::Standard)), want);
    }

    #[test]
    fn every_base_reads_back_as_written() {
        for b in BASES {
            for end in [0, 1] {
                let extreme = b
                    .params()
                    .into_iter()
                    .map(|p| (p, if end == 0 { p.range().0 } else { p.range().1 }))
                    .collect();
                let look = Look::new(b, extreme);
                assert_eq!(decode(&encode(&look)).as_ref(), Ok(&look), "{}", b.label());
            }
        }
    }

    #[test]
    fn negative_steps_and_wide_percentages() {
        let look = Look::new(
            Base::Monotone,
            [(Key, -4), (Filter, 1), (FilterRed, 120), (FilterGreen, -10), (FilterBlue, -200)]
                .into_iter()
                .collect(),
        );
        let b = encode(&look);
        assert_eq!(&b[4..6], &[0x02, 0xFC]);
        // 02 to 06, then toning, the filter and red in two halves.
        assert_eq!(&b[14..22], &[0x07, 0, 0x0c, 1, 0x0d, 0, 0x0e, 120]);
        assert_eq!(&b[22..26], &[0x0f, 0xFF, 0x10, 0xF6]);
        assert_eq!(b[3], 18, "18 pairs, as the camera's own Monotone has");
        assert_eq!(decode(&b).unwrap(), look);
    }

    #[test]
    fn refuses_what_the_camera_refuses() {
        let good = encode(&Look::factory(Base::PositiveFilm));
        assert!(check(&good).is_ok());
        assert!(check(&good[..22]).unwrap_err().contains("22 bytes"));

        let mut b = good;
        b[0] = 2;
        assert!(check(&b).unwrap_err().contains("format 2"));

        let mut b = good;
        b[2] = 10;
        assert!(check(&b).unwrap_err().contains("image 10"));

        // Two pairs the wrong way round.
        let mut b = good;
        b.swap(4, 6);
        assert!(check(&b).unwrap_err().contains("missing Saturation"));

        let mut b = good;
        b[5] = 5;
        assert!(check(&b).unwrap_err().contains("Saturation"));

        // The camera reads neither of these.
        let mut b = good;
        b[1] = 0x7F;
        b[3] = 0;
        assert!(check(&b).is_ok());
    }
}
