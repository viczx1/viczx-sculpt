//! Minimal looping GIF89a writer for turntable previews.
//!
//! One shared 252-colour palette (6 red x 7 green x 6 blue levels) with a 4x4 ordered
//! dither, a global colour table, and LZW. The encoder emits a clear code before the
//! 9-bit code width would overflow, so the code width never has to grow.

use super::RgbFrame;
use std::collections::HashMap;

const LEVELS_R: u32 = 6;
const LEVELS_G: u32 = 7;
const LEVELS_B: u32 = 6;
const CLEAR: u16 = 256;
const EOI: u16 = 257;
const FIRST_CODE: u16 = 258;
/// Entries `258..=510` are usable; a clear is emitted when the table would reach 511.
const MAX_CODE: u16 = 511;
const CODE_BITS: u32 = 9;
const BAYER4: [f32; 16] = [
    0.0, 8.0, 2.0, 10.0, //
    12.0, 4.0, 14.0, 6.0, //
    3.0, 11.0, 1.0, 9.0, //
    15.0, 7.0, 13.0, 5.0,
];

/// Palette colour `i` as `[r, g, b]`. Entries past the cube are black.
fn palette_rgb(i: usize) -> [u8; 3] {
    let (lr, lg, lb) = (LEVELS_R as usize, LEVELS_G as usize, LEVELS_B as usize);
    if i >= lr * lg * lb {
        return [0, 0, 0];
    }
    let ri = i / (lg * lb);
    let gi = (i / lb) % lg;
    let bi = i % lb;
    [
        (ri * 255 / (lr - 1)) as u8,
        (gi * 255 / (lg - 1)) as u8,
        (bi * 255 / (lb - 1)) as u8,
    ]
}

/// Map one frame to palette indices with ordered dithering.
fn quantize(frame: &RgbFrame) -> Vec<u8> {
    let w = frame.width;
    let mut out = Vec::with_capacity(w * frame.height);
    let (lr, lg, lb) = (LEVELS_R as f32 - 1.0, LEVELS_G as f32 - 1.0, LEVELS_B as f32 - 1.0);
    let (sr, sg, sb) = (255.0 / lr, 255.0 / lg, 255.0 / lb);
    for (i, px) in frame.rgb.chunks_exact(3).enumerate() {
        let (x, y) = (i % w, i / w);
        let t = (BAYER4[(y & 3) * 4 + (x & 3)] + 0.5) / 16.0 - 0.5;
        let qr = ((f32::from(px[0]) + t * sr) / sr).round().clamp(0.0, lr) as usize;
        let qg = ((f32::from(px[1]) + t * sg) / sg).round().clamp(0.0, lg) as usize;
        let qb = ((f32::from(px[2]) + t * sb) / sb).round().clamp(0.0, lb) as usize;
        let idx = qr * (LEVELS_G as usize * LEVELS_B as usize) + qg * LEVELS_B as usize + qb;
        out.push(idx as u8);
    }
    out
}

/// LSB-first bit packer used by the LZW stream.
#[derive(Default)]
struct BitWriter {
    out: Vec<u8>,
    acc: u32,
    n: u32,
}

impl BitWriter {
    fn put(&mut self, code: u16, bits: u32) {
        self.acc |= u32::from(code) << self.n;
        self.n += bits;
        while self.n >= 8 {
            self.out.push(self.acc as u8);
            self.acc >>= 8;
            self.n -= 8;
        }
    }

    fn finish(mut self) -> Vec<u8> {
        if self.n > 0 {
            self.out.push(self.acc as u8);
        }
        self.out
    }
}

/// GIF LZW (min code size 8). The table is reset whenever it fills, so codes never exceed 9 bits.
fn lzw(indices: &[u8]) -> Vec<u8> {
    let mut w = BitWriter::default();
    w.put(CLEAR, CODE_BITS);
    let Some(&first) = indices.first() else {
        w.put(EOI, CODE_BITS);
        return w.finish();
    };
    let mut dict: HashMap<u32, u16> = HashMap::new();
    let mut next = FIRST_CODE;
    let mut prefix = u16::from(first);
    for &c in &indices[1..] {
        let key = (u32::from(prefix) << 8) | u32::from(c);
        if let Some(&code) = dict.get(&key) {
            prefix = code;
            continue;
        }
        w.put(prefix, CODE_BITS);
        if next < MAX_CODE {
            dict.insert(key, next);
            next += 1;
        } else {
            w.put(CLEAR, CODE_BITS);
            dict.clear();
            next = FIRST_CODE;
        }
        prefix = u16::from(c);
    }
    w.put(prefix, CODE_BITS);
    w.put(EOI, CODE_BITS);
    w.finish()
}

/// Encode equally sized frames as one looping animated GIF (`NETSCAPE2.0` loop count 0).
/// `delay_cs` is the per-frame delay in hundredths of a second.
pub fn encode_gif_loop(frames: &[RgbFrame], delay_cs: u16) -> Result<Vec<u8>, String> {
    let first = frames.first().ok_or("gif: no frames to encode")?;
    let (w, h) = (first.width, first.height);
    if w == 0 || h == 0 || w > 65_535 || h > 65_535 {
        return Err(format!("gif: unsupported frame size {w}x{h}"));
    }
    if frames.iter().any(|f| f.width != w || f.height != h || f.rgb.len() != w * h * 3) {
        return Err("gif: all frames must have the same size".into());
    }
    let mut out = Vec::new();
    out.extend_from_slice(b"GIF89a");
    out.extend_from_slice(&(w as u16).to_le_bytes());
    out.extend_from_slice(&(h as u16).to_le_bytes());
    // Global colour table present, 8-bit colour resolution, 256 entries.
    out.extend_from_slice(&[0xF7, 0, 0]);
    for i in 0..256 {
        out.extend_from_slice(&palette_rgb(i));
    }
    out.extend_from_slice(&[0x21, 0xFF, 0x0B]);
    out.extend_from_slice(b"NETSCAPE2.0");
    out.extend_from_slice(&[0x03, 0x01, 0x00, 0x00, 0x00]);
    for frame in frames {
        // Graphic control: disposal "do not dispose", no transparency.
        out.extend_from_slice(&[0x21, 0xF9, 0x04, 0x04]);
        out.extend_from_slice(&delay_cs.to_le_bytes());
        out.extend_from_slice(&[0x00, 0x00]);
        // Image descriptor covering the whole canvas, no local table, no interlace.
        out.push(0x2C);
        out.extend_from_slice(&[0, 0, 0, 0]);
        out.extend_from_slice(&(w as u16).to_le_bytes());
        out.extend_from_slice(&(h as u16).to_le_bytes());
        out.push(0x00);
        out.push(8);
        let data = lzw(&quantize(frame));
        for chunk in data.chunks(255) {
            out.push(chunk.len() as u8);
            out.extend_from_slice(chunk);
        }
        out.push(0x00);
    }
    out.push(0x3B);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Walk the GIF block structure and count image descriptors.
    fn count_frames(gif: &[u8]) -> usize {
        let mut pos = 13 + 3 * 256;
        let mut frames = 0;
        while pos < gif.len() {
            match gif[pos] {
                0x3B => break,
                0x21 => {
                    pos += 2;
                    while gif[pos] != 0 {
                        pos += 1 + gif[pos] as usize;
                    }
                    pos += 1;
                }
                0x2C => {
                    frames += 1;
                    pos += 10 + 1;
                    while gif[pos] != 0 {
                        pos += 1 + gif[pos] as usize;
                    }
                    pos += 1;
                }
                other => panic!("unexpected block byte {other:#x} at {pos}"),
            }
        }
        frames
    }

    #[test]
    fn gif_has_header_loop_and_frame_count() {
        let frame = |shade: u8| RgbFrame {
            width: 7,
            height: 5,
            rgb: (0..7 * 5).flat_map(|i| [shade, (i * 3) as u8, 255 - shade]).collect(),
        };
        let frames: Vec<RgbFrame> = (0..24).map(|i| frame(i as u8 * 9)).collect();
        let gif = encode_gif_loop(&frames, 4).expect("gif");
        assert!(gif.starts_with(b"GIF89a"));
        assert!(gif.windows(11).any(|w| w == b"NETSCAPE2.0"));
        assert_eq!(&gif[gif.len() - 1..], &[0x3B]);
        assert_eq!(count_frames(&gif), 24);
    }

    #[test]
    fn lzw_survives_table_resets() {
        // A long non-repeating ramp forces several table resets; the walker must still parse it.
        let frame = RgbFrame {
            width: 300,
            height: 300,
            rgb: (0..300 * 300).flat_map(|i| [(i % 251) as u8, ((i / 251) % 256) as u8, (i % 7 * 40) as u8]).collect(),
        };
        let gif = encode_gif_loop(&[frame], 4).expect("gif");
        assert_eq!(count_frames(&gif), 1);
    }
}
