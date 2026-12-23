// SPDX-License-Identifier: GPL-2.0-or-later
// Ported from ONScripter (DirectReader.cpp), Copyright (c) 2001-2018 Ogapee. All rights reserved.

//! SPB: delta-coded 24-bit images, decoded to a BMP file.

use super::bits::BitReader;
use crate::error::{Error, Result};

const MAX_OUTPUT: u64 = 512 << 20;
const BMP_HEADER: usize = 54;

/// Decodes an SPB image into a complete 24-bit BMP file.
pub fn decode_spb(data: &[u8]) -> Result<Vec<u8>> {
    let [w0, w1, h0, h1, body @ ..] = data else {
        return Err(Error::UnexpectedEof);
    };
    let width = u16::from_be_bytes([*w0, *w1]);
    let height = u16::from_be_bytes([*h0, *h1]);
    if width == 0 || height == 0 {
        return Err(Error::Malformed("SPB width and height must not be zero"));
    }

    let row = (u64::from(width) * 3).next_multiple_of(4);
    let total = row * u64::from(height) + BMP_HEADER as u64;
    if total > MAX_OUTPUT {
        return Err(Error::TooLarge);
    }
    // Each plane needs 8 bits for its first sample and 3 per further group of 4.
    // Checking this first stops a tiny file from causing a huge allocation.
    let pixels = u64::from(width) * u64::from(height);
    let min_bits = 3 * (8 + 3 * (pixels - 1).div_ceil(4));
    if (body.len() as u64).saturating_mul(8) < min_bits {
        return Err(Error::UnexpectedEof);
    }

    // All of these fit because `total` is at most MAX_OUTPUT.
    let (width, height) = (usize::from(width), usize::from(height));
    let (row, total, pixels) = (row as usize, total as usize, pixels as usize);

    let mut bmp = vec![0; total];
    bmp[..2].copy_from_slice(b"BM");
    bmp[2..6].copy_from_slice(&(total as u32).to_le_bytes());
    bmp[10] = BMP_HEADER as u8;
    bmp[14] = 40; // info header size
    bmp[18..20].copy_from_slice(&(width as u16).to_le_bytes());
    bmp[22..24].copy_from_slice(&(height as u16).to_le_bytes());
    bmp[26] = 1; // planes
    bmp[28] = 24; // bits per pixel
    // C++ writes only the low byte of the image size. This is the full value.
    bmp[34..38].copy_from_slice(&((total - BMP_HEADER) as u32).to_le_bytes());

    let mut bits = BitReader::new(body);
    // The last group of 4 may run up to 3 samples past the image.
    let mut samples = Vec::with_capacity(pixels + 3);
    for channel in 0..3 {
        decode_plane(&mut bits, pixels, &mut samples)?;

        // Rows are stored top to bottom in alternating directions; BMP is bottom up.
        let rows = bmp[BMP_HEADER..].chunks_exact_mut(row).rev();
        for (y, (dst, src)) in rows.zip(samples.chunks_exact(width)).enumerate() {
            for (x, &sample) in src.iter().enumerate() {
                let x = if y % 2 == 0 { x } else { width - 1 - x };
                dst[x * 3 + channel] = sample;
            }
        }
    }
    Ok(bmp)
}

/// Replaces `samples` with at least `pixels` samples of one colour channel.
fn decode_plane(bits: &mut BitReader, pixels: usize, samples: &mut Vec<u8>) -> Result<()> {
    samples.clear();
    let mut c = bits.read(8)?;
    samples.push(c);
    while samples.len() < pixels {
        let n = bits.read(3)?;
        if n == 0 {
            samples.extend([c; 4]);
            continue;
        }
        let m = if n == 7 {
            u32::from(bits.read(1)?) + 1
        } else {
            u32::from(n) + 2
        };
        for _ in 0..4 {
            let k = bits.read(m)?;
            // Wrapping matches C++, which only ever keeps the low byte.
            c = if m == 8 {
                k
            } else if k & 1 != 0 {
                c.wrapping_add((k >> 1) + 1)
            } else {
                c.wrapping_sub(k >> 1)
            };
            samples.push(c);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compress::bits::BitWriter;

    const RUN: u32 = 0;
    const RAW: u32 = 8;

    /// The `k` that moves `from` to `to` in `m` bits, if it can.
    fn delta(from: u8, to: u8, m: u32) -> Option<u32> {
        let d = i32::from(to.wrapping_sub(from) as i8);
        let half = 1 << (m - 1);
        if (1..=half).contains(&d) {
            Some((d as u32 - 1) * 2 + 1)
        } else if (1 - half..=0).contains(&d) {
            Some((-d) as u32 * 2)
        } else {
            None
        }
    }

    fn fits(prev: u8, group: &[u8; 4], mode: u32) -> bool {
        match mode {
            RUN => group.iter().all(|&s| s == prev),
            RAW => true,
            m => {
                let mut c = prev;
                group.iter().all(|&s| {
                    let ok = delta(c, s, m).is_some();
                    c = s;
                    ok
                })
            }
        }
    }

    /// `planes` hold samples in scan order. Group `i` uses the first mode that
    /// fits, trying from `i % 9` upwards, so that all modes get used.
    fn encode(width: u16, height: u16, planes: &[Vec<u8>; 3]) -> (Vec<u8>, [bool; 9]) {
        let mut w = BitWriter::default();
        let mut used = [false; 9];
        w.put(width.into(), 16);
        w.put(height.into(), 16);
        let mut index = 0;
        for plane in planes {
            let mut c = plane[0];
            w.put(c.into(), 8);
            for chunk in plane[1..].chunks(4) {
                let mut group = [chunk[chunk.len() - 1]; 4];
                group[..chunk.len()].copy_from_slice(chunk);
                let mode = (0..9)
                    .map(|i| (index + i) % 9)
                    .find(|&mode| fits(c, &group, mode))
                    .unwrap();
                index += 1;
                used[mode as usize] = true;
                match mode {
                    RUN => w.put(0, 3),
                    1 | 2 => {
                        w.put(7, 3);
                        w.put(mode - 1, 1);
                    }
                    RAW => w.put(6, 3),
                    m => w.put(m - 2, 3),
                }
                if mode != RUN {
                    for s in group {
                        let k = if mode == RAW {
                            s.into()
                        } else {
                            delta(c, s, mode).unwrap()
                        };
                        w.put(k, mode);
                        c = s;
                    }
                }
            }
        }
        (w.bytes, used)
    }

    fn expected_bmp(width: usize, height: usize, planes: &[Vec<u8>; 3]) -> Vec<u8> {
        let row = (width * 3).div_ceil(4) * 4;
        let total = 54 + row * height;
        let mut bmp = vec![0; total];
        bmp[0] = b'B';
        bmp[1] = b'M';
        for (at, value) in [
            (2, total),
            (10, 54),
            (14, 40),
            (18, width),
            (22, height),
            (34, total - 54),
        ] {
            bmp[at..at + 4].copy_from_slice(&(value as u32).to_le_bytes());
        }
        bmp[26] = 1;
        bmp[28] = 24;
        for (channel, plane) in planes.iter().enumerate() {
            for (i, &s) in plane.iter().enumerate() {
                let (y, x) = (i / width, i % width);
                let x = if y % 2 == 1 { width - 1 - x } else { x };
                bmp[54 + (height - 1 - y) * row + x * 3 + channel] = s;
            }
        }
        bmp
    }

    /// Flat stretches, small steps and large jumps, including wraparound.
    fn planes(len: usize, mut seed: u32) -> [Vec<u8>; 3] {
        std::array::from_fn(|_| {
            let mut c = 250u8;
            (0..len)
                .map(|i| {
                    seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                    let span = [1, 2, 4, 8, 16, 32, 64, 128, 256][(i / 4 * 5 + 3) % 9];
                    if (i / 12) % 3 != 0 {
                        let step = (seed >> 16) % span;
                        c = c.wrapping_add((step as u8).wrapping_sub((span / 2) as u8));
                    }
                    c
                })
                .collect()
        })
    }

    fn header(width: u16, height: u16) -> Vec<u8> {
        [width.to_be_bytes(), height.to_be_bytes()].concat()
    }

    #[test]
    fn hand_computed_one_bit_deltas() {
        // 1x2. Each plane: first sample, n=7, sub-width 0, then deltas 1,0,0,0.
        let data = [0, 1, 0, 2, 10, 0xE8, 20, 0xE8, 30, 0xE8];
        let mut want = vec![0; 62];
        want[..2].copy_from_slice(b"BM");
        for (at, value) in [(2, 62), (10, 54), (14, 40), (18, 1), (22, 2), (26, 1)] {
            want[at] = value;
        }
        want[28] = 24;
        want[34] = 8;
        want[54..].copy_from_slice(&[11, 21, 31, 0, 10, 20, 30, 0]);
        assert_eq!(decode_spb(&data).unwrap(), want);
    }

    #[test]
    fn hand_computed_raw_and_alternating_rows() {
        let mut w = BitWriter::default();
        w.put(0x0002_0002, 32);
        for base in [0, 10, 20] {
            w.put(base + 1, 8);
            w.put(0b110, 3);
            for s in 2..=5 {
                w.put(base + s, 8);
            }
        }
        let bmp = decode_spb(&w.bytes).unwrap();
        // Bottom BMP row is the second scan row, which runs right to left.
        assert_eq!(bmp[54..62], [4, 14, 24, 3, 13, 23, 0, 0]);
        assert_eq!(bmp[62..], [1, 11, 21, 2, 12, 22, 0, 0]);
    }

    #[test]
    fn round_trip_all_modes_and_paddings() {
        let mut used = [false; 9];
        for (width, height) in [
            (1, 1),
            (1, 7),
            (2, 3),
            (3, 2),
            (4, 4),
            (5, 9),
            (31, 17),
            (64, 33),
        ] {
            let len = usize::from(width) * usize::from(height);
            let planes = planes(len, len as u32);
            let (data, modes) = encode(width, height, &planes);
            for (all, one) in used.iter_mut().zip(modes) {
                *all |= one;
            }
            let want = expected_bmp(width.into(), height.into(), &planes);
            assert_eq!(decode_spb(&data).unwrap(), want, "{width}x{height}");
        }
        assert_eq!(used, [true; 9]);
    }

    #[test]
    fn image_size_field_is_32_bits() {
        let flat = std::array::from_fn(|_| vec![0; 100 * 300]);
        let bmp = decode_spb(&encode(100, 300, &flat).0).unwrap();
        assert_eq!(bmp[34..38], 90_000u32.to_le_bytes());
    }

    #[test]
    fn every_truncation_fails() {
        let planes = planes(7 * 11, 3);
        let data = encode(7, 11, &planes).0;
        for end in 0..data.len() {
            let result = decode_spb(&data[..end]);
            assert!(matches!(result, Err(Error::UnexpectedEof)), "prefix {end}");
        }
    }

    #[test]
    fn zero_dimensions() {
        for (w, h) in [(0, 0), (0, 5), (5, 0)] {
            assert!(matches!(
                decode_spb(&header(w, h)),
                Err(Error::Malformed(_))
            ));
        }
    }

    #[test]
    fn oversized_dimensions() {
        for (w, h) in [(u16::MAX, u16::MAX), (u16::MAX, 3000)] {
            assert!(matches!(decode_spb(&header(w, h)), Err(Error::TooLarge)));
        }
        // Under the cap, but far more pixels than the input can hold.
        let mut data = header(8000, 8000);
        data.resize(1000, 0);
        assert!(matches!(decode_spb(&data), Err(Error::UnexpectedEof)));
    }
}
