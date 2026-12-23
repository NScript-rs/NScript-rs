// SPDX-License-Identifier: GPL-2.0-or-later
// Ported from ONScripter (resize_image.cpp), Copyright (c) 2001-2012 Ogapee. All rights reserved.

//! Image resizing: a box filter followed by bilinear sampling in eighths of a pixel.

use std::borrow::Cow;

use crate::{Surface, bands::in_bands};

/// Resizes `src` as ONScripter does, treating all four channels alike. The corner pixels are
/// kept. An empty source gives a transparent result.
///
/// # Panics
/// If a side of the result is longer than a [`Surface`] allows.
pub fn resize(src: &Surface, width: u32, height: u32) -> Surface {
    let mut dst = Surface::new(width, height, 0);
    if src.pixels().is_empty() || dst.pixels().is_empty() {
        return dst;
    }
    let (sw, sh) = (src.width() as usize, src.height() as usize);
    let (dw, dh) = (width as usize, height as usize);
    // Windows of one pixel average nothing.
    let smooth = if sw / dw > 1 || sh / dh > 1 {
        Cow::Owned(smooth(src, width, height))
    } else {
        Cow::Borrowed(src.pixels())
    };

    // Source positions are in eighths of a pixel.
    let position = |i: usize, from: usize, to: usize| {
        let eighths = i * 8 * (from - 1) / (to - 1).max(1);
        (eighths / 8, (eighths % 8) as u64)
    };
    // The two source columns of each result column, and the weight of the second.
    let columns: Vec<_> = (0..dw)
        .map(|j| {
            let (x, fx) = position(j, sw, dw);
            // Past the last row or column the weight is 0, so any pixel will do.
            (x, (x + 1).min(sw - 1), fx)
        })
        .collect();
    in_bands(dst.pixels_mut(), dw, dw * dh, |first, band| {
        // The two source rows of a result row, already mixed.
        let mut line = vec![0u64; sw];
        let mut mixed = None;
        for i in 0..band.len() / dw {
            let (y, fy) = position(first + i, sh, dh);
            if mixed == Some((y, fy)) {
                band.copy_within((i - 1) * dw..i * dw, i * dw);
                continue;
            }
            mixed = Some((y, fy));
            let above = &smooth[y * sw..][..sw];
            let below = &smooth[(y + 1).min(sh - 1) * sw..][..sw];
            for ((sum, &a), &b) in line.iter_mut().zip(above).zip(below) {
                *sum = spread(a) * (8 - fy) + spread(b) * fy;
            }
            for (pixel, &(x, x1, fx)) in band[i * dw..][..dw].iter_mut().zip(&columns) {
                *pixel = gather(line[x] * (8 - fx) + line[x1] * fx);
            }
        }
    });

    // The order matters when the result is one pixel wide or high.
    for (x, sx) in [(0, 0), (dw - 1, sw - 1)] {
        dst.pixels_mut()[x] = src.pixels()[sx];
    }
    for (x, sx) in [(0, 0), (dw - 1, sw - 1)] {
        dst.pixels_mut()[(dh - 1) * dw + x] = src.pixels()[(sh - 1) * sw + sx];
    }
    dst
}

/// Gives each channel 16 bits, enough for a sum with weights that add up to 64.
fn spread(pixel: u32) -> u64 {
    u64::from(pixel & 0x00ff_00ff) | u64::from(pixel & 0xff00_ff00) << 24
}

/// Divides such a sum by 64 and puts the channels back together.
fn gather(sum: u64) -> u32 {
    let sum = sum >> 6;
    (sum as u32 & 0x00ff_00ff) | ((sum >> 24) as u32 & 0xff00_ff00)
}

/// Averages over a window of as many pixels as one result pixel covers, cut off at the edges.
fn smooth(src: &Surface, width: u32, height: u32) -> Vec<u32> {
    let (sw, sh) = (src.width() as usize, src.height() as usize);
    let across = (sw / width as usize).max(1);
    let down = (sh / height as usize).max(1);
    // The window around `i` along an axis of `len` pixels.
    let window = |i: usize, size: usize, len: usize| {
        i.saturating_sub(size / 2)..(i + size - size / 2).min(len)
    };

    let mut out = Vec::with_capacity(sw * sh);
    // Sums over the rows of the current window, for each column and channel.
    let mut columns = vec![[0u64; 4]; sw];
    let mut rows = 0..0;
    for y in 0..sh {
        let next = window(y, down, sh);
        for leaving in rows.start..next.start {
            add_row(&mut columns, src, leaving, u64::wrapping_sub);
        }
        for entering in rows.end..next.end {
            add_row(&mut columns, src, entering, u64::wrapping_add);
        }
        rows = next;

        let mut sum = [0u64; 4];
        let mut span = 0..0;
        for x in 0..sw {
            let next = window(x, across, sw);
            for column in &columns[span.start..next.start] {
                sum = std::array::from_fn(|c| sum[c] - column[c]);
            }
            for column in &columns[span.end..next.end] {
                sum = std::array::from_fn(|c| sum[c] + column[c]);
            }
            span = next;
            let count = (span.len() * rows.len()) as u64;
            out.push(u32::from_le_bytes(std::array::from_fn(|c| {
                (sum[c] / count) as u8
            })));
        }
    }
    out
}

fn add_row(columns: &mut [[u64; 4]], src: &Surface, y: usize, combine: fn(u64, u64) -> u64) {
    let line = src.span(0, y as i32, src.width() as i32);
    for (column, pixel) in columns.iter_mut().zip(line) {
        for (sum, byte) in column.iter_mut().zip(pixel.to_le_bytes()) {
            *sum = combine(*sum, u64::from(byte));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Random;

    fn gray(width: u32, height: u32, values: &[u8]) -> Surface {
        let pixels = values.iter().map(|&v| u32::from_le_bytes([v; 4])).collect();
        Surface::from_pixels(width, height, pixels).unwrap()
    }

    #[test]
    fn enlarge() {
        // Positions 0, 2.625, 5.25 and 8 eighths, rounded down to 0, 2, 5, 8.
        let out = resize(&gray(2, 1, &[0, 80]), 4, 1);
        assert_eq!(out, gray(4, 1, &[0, 20, 50, 80]));
        let out = resize(&gray(2, 2, &[0, 80, 160, 240]), 3, 3);
        assert_eq!(out, gray(3, 3, &[0, 40, 80, 80, 120, 160, 160, 200, 240]));
    }

    #[test]
    fn shrink_averages_and_keeps_corners() {
        // Windows of 2 reach back one pixel: 0, 5, 15, 25, 35, 45.
        let src = gray(6, 1, &[0, 10, 20, 30, 40, 50]);
        assert_eq!(resize(&src, 3, 1), gray(3, 1, &[0, 20, 50]));
        // One pixel: the last corner wins.
        assert_eq!(resize(&src, 1, 1), gray(1, 1, &[50]));
        // The middle row is the window around the first pixel: 0, 10 and 20.
        assert_eq!(resize(&src, 1, 3), gray(1, 3, &[50, 10, 50]));
    }

    #[test]
    fn channels_are_separate() {
        let src = Surface::from_pixels(2, 1, vec![0x00ff_1000, 0xff00_20ff]).unwrap();
        let out = resize(&src, 3, 1);
        assert_eq!(out.pixels(), [0x00ff_1000, 0x7f7f_187f, 0xff00_20ff]);
    }

    #[test]
    fn same_size_and_odd_sizes() {
        for (w, h) in [(1, 1), (37, 23)] {
            let pixels = (0..w * h)
                .map(|i: u32| i.wrapping_mul(0x0107_0b0d))
                .collect();
            let src = Surface::from_pixels(w, h, pixels).unwrap();
            assert_eq!(resize(&src, w, h), src);
            for (dw, dh) in [(1, 1), (23, 37), (100, 1), (1, 100), (640, 480)] {
                let out = resize(&src, dw, dh);
                assert_eq!((out.width(), out.height()), (dw, dh));
                assert_eq!(out.pixel(dw - 1, dh - 1), src.pixel(w - 1, h - 1));
            }
        }
    }

    #[test]
    fn extremes() {
        for (w, h) in [(0, 0), (0, 3), (3, 0)] {
            let empty = Surface::new(w, h, 0);
            assert_eq!(resize(&empty, 2, 2), Surface::new(2, 2, 0));
            assert_eq!(resize(&Surface::new(2, 2, 7), w, h), empty);
        }
        let long = Surface::new(16_384, 1, u32::MAX);
        assert_eq!(resize(&long, 1, 1).pixels(), [u32::MAX]);
        assert_eq!(
            resize(&long, 2, 16_384).pixels(),
            vec![u32::MAX; 32_768].as_slice()
        );
    }

    /// The plain form of [`resize`], to compare with.
    fn resize_slowly(src: &Surface, width: u32, height: u32) -> Surface {
        let mut dst = Surface::new(width, height, 0);
        if src.pixels().is_empty() || dst.pixels().is_empty() {
            return dst;
        }
        let smooth = smooth(src, width, height);
        let (sw, sh) = (src.width() as usize, src.height() as usize);
        let (dw, dh) = (width as usize, height as usize);
        let position = |i: usize, from: usize, to: usize| i * 8 * (from - 1) / (to - 1).max(1);
        for (i, row) in dst.pixels_mut().chunks_exact_mut(dw).enumerate() {
            let y = position(i, sh, dh);
            let (y, fy) = (y / 8, (y % 8) as u32);
            for (j, out) in row.iter_mut().enumerate() {
                let x = position(j, sw, dw);
                let (x, fx) = (x / 8, (x % 8) as u32);
                let (x1, y1) = ((x + 1).min(sw - 1), (y + 1).min(sh - 1));
                let corners = [
                    (smooth[y * sw + x], (8 - fx) * (8 - fy)),
                    (smooth[y * sw + x1], fx * (8 - fy)),
                    (smooth[y1 * sw + x], (8 - fx) * fy),
                    (smooth[y1 * sw + x1], fx * fy),
                ];
                *out = u32::from_le_bytes(std::array::from_fn(|c| {
                    let sum: u32 = corners
                        .iter()
                        .map(|&(p, weight)| u32::from(p.to_le_bytes()[c]) * weight)
                        .sum();
                    (sum / 64) as u8
                }));
            }
        }
        for (x, sx) in [(0, 0), (dw - 1, sw - 1)] {
            dst.pixels_mut()[x] = src.pixels()[sx];
        }
        for (x, sx) in [(0, 0), (dw - 1, sw - 1)] {
            dst.pixels_mut()[(dh - 1) * dw + x] = src.pixels()[(sh - 1) * sw + sx];
        }
        dst
    }

    #[test]
    fn same_as_the_plain_form() {
        let mut random = Random(1);
        let check = |random: &mut Random, [sw, sh, dw, dh]: [u32; 4]| {
            let src = random.surface(sw, sh);
            let (got, want) = (resize(&src, dw, dh), resize_slowly(&src, dw, dh));
            assert!(got == want, "{sw}x{sh} to {dw}x{dh}");
        };
        for _ in 0..1000 {
            let sizes = std::array::from_fn(|_| random.side());
            check(&mut random, sizes);
        }
        // Large enough for several threads.
        check(&mut random, [160, 120, 801, 603]);
        check(&mut random, [901, 3, 600, 901]);
    }
}
