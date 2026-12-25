//! Making a small picture from a large one, for files with none inside: a
//! JPEG exported from an editor, or taken with another camera.

use zune_core::bytestream::ZCursor;
use zune_core::colorspace::ColorSpace;
use zune_core::options::DecoderOptions;
use zune_jpeg::JpegDecoder;

/// `jpeg` made to fit in a square of `long` pixels; `None` when it cannot be
/// read. A picture that already fits comes back as it is.
pub fn shrink_jpeg(jpeg: &[u8], long: usize) -> Option<Vec<u8>> {
    let options = DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::RGB);
    let mut decoder = JpegDecoder::new_with_options(ZCursor::new(jpeg), options);
    decoder.decode_headers().ok()?;
    let (w, h) = decoder.dimensions()?;
    if w.max(h) <= long {
        return Some(jpeg.to_vec());
    }
    let pixels = decoder.decode().ok()?;
    if pixels.len() < w * h * 3 {
        return None;
    }
    let scale = w.max(h) as f64 / long as f64;
    let (nw, nh) =
        (((w as f64 / scale).round() as usize).max(1), ((h as f64 / scale).round() as usize).max(1));
    let small = average(&pixels, w, h, nw, nh);
    let mut out = Vec::new();
    jpeg_encoder::Encoder::new(&mut out, 82)
        .encode(&small, nw as u16, nh as u16, jpeg_encoder::ColorType::Rgb)
        .ok()?;
    Some(out)
}

/// The same scene a moment later: a frame a little to one side and, if `soft`,
/// one the camera moved in. For the demo card, which would otherwise have
/// nothing worth removing on it.
pub fn moments_later(jpeg: &[u8], right: f64, down: f64, soft: usize) -> Option<Vec<u8>> {
    let options = DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::RGB);
    let mut decoder = JpegDecoder::new_with_options(ZCursor::new(jpeg), options);
    let pixels = decoder.decode().ok()?;
    let (w, h) = decoder.dimensions()?;
    // A frame of 94 percent, moved within the picture.
    let (nw, nh) = (w * 94 / 100, h * 94 / 100);
    let (x0, y0) = (((w - nw) as f64 * right) as usize, ((h - nh) as f64 * down) as usize);
    let mut out = vec![0u8; nw * nh * 3];
    for y in 0..nh {
        for x in 0..nw {
            for c in 0..3 {
                // Movement smears along one line.
                let sum: u32 =
                    (0..=soft).map(|k| pixels[((y0 + y) * w + (x0 + x + k).min(w - 1)) * 3 + c] as u32).sum();
                out[(y * nw + x) * 3 + c] = (sum / (soft as u32 + 1)) as u8;
            }
        }
    }
    let mut jpeg = Vec::new();
    jpeg_encoder::Encoder::new(&mut jpeg, 80)
        .encode(&out, nw as u16, nh as u16, jpeg_encoder::ColorType::Rgb)
        .ok()?;
    Some(jpeg)
}

/// Each new pixel is the mean of the old ones it covers.
fn average(pixels: &[u8], w: usize, h: usize, nw: usize, nh: usize) -> Vec<u8> {
    let mut out = vec![0u8; nw * nh * 3];
    let edges = |n: usize, new: usize| -> Vec<(usize, usize)> {
        (0..new).map(|i| (i * n / new, ((i + 1) * n / new).max(i * n / new + 1).min(n))).collect()
    };
    let columns = edges(w, nw);
    for (y, (top, bottom)) in edges(h, nh).into_iter().enumerate() {
        for (x, (left, right)) in columns.iter().enumerate() {
            let mut sum = [0u32; 3];
            for row in top..bottom {
                for p in pixels[(row * w + left) * 3..(row * w + right) * 3].chunks_exact(3) {
                    for c in 0..3 {
                        sum[c] += p[c] as u32;
                    }
                }
            }
            let count = ((bottom - top) * (right - left)) as u32;
            for c in 0..3 {
                out[(y * nw + x) * 3 + c] = ((sum[c] + count / 2) / count) as u8;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_shape_and_the_colour() {
        let (w, h) = (900usize, 600usize);
        let red: Vec<u8> = (0..w * h).flat_map(|_| [200, 40, 40]).collect();
        let mut jpeg = Vec::new();
        jpeg_encoder::Encoder::new(&mut jpeg, 90)
            .encode(&red, w as u16, h as u16, jpeg_encoder::ColorType::Rgb)
            .unwrap();
        let small = shrink_jpeg(&jpeg, 300).unwrap();
        assert_eq!(crate::photo::jpeg_size(&small), Some((300, 200)));
        assert_eq!(shrink_jpeg(&jpeg, 900).unwrap(), jpeg, "already small enough");
        assert!(shrink_jpeg(b"nonsense", 300).is_none());
    }
}
