// SPDX-License-Identifier: GPL-2.0-or-later
// Ported from ONScripter (AnimationInfo.cpp), Copyright (c) 2001-2023 Ogapee. All rights
// reserved.

//! Pixel arithmetic. Red and blue are computed together in one word and green in another.
//!
//! NScripter weighs each side by itself, rounded down: `s * a / 255 + d * (255 - a) / 255`.
//! ONScripter approximates this by shifts and is off by up to 3. These formulas give the
//! pixels of NScripter 3.07, which were compared with its screenshots.

/// How a sprite is combined with what is behind it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BlendMode {
    #[default]
    Normal,
    /// `lsp2add`
    Add,
    /// `lsp2sub`
    Subtract,
}

const RB: u32 = 0x00ff_00ff;
const G: u32 = 0x0000_ff00;
const OPAQUE: u32 = 0xff00_0000;

/// Every channel times `weight / 255`, rounded down. `weight` is at most 255.
#[inline]
fn scale(p: u32, weight: u32) -> (u32, u32) {
    // `n / 255` for any `n` up to 255 * 255, in both halves of a word.
    let divide = |n: u32| (n + 0x0001_0001 + (n >> 8 & RB)) >> 8 & RB;
    (
        divide((p & RB) * weight),
        divide((p >> 8 & 0xff) * weight) << 8,
    )
}

/// `alpha * opacity / 255`, rounded down.
#[inline]
fn weight(alpha: u32, opacity: u32) -> u32 {
    // The quotient is right for any product of two bytes.
    let n = alpha * opacity;
    (n + 1 + (n >> 8)) >> 8
}

/// `s` over `d`, where `weight` is the part of `s` and at most 255.
#[inline]
pub(crate) fn mix(d: u32, s: u32, weight: u32) -> u32 {
    let (s_rb, s_g) = scale(s, weight);
    let (d_rb, d_g) = scale(d, 255 - weight);
    // The weights add up to 255, so nothing overflows.
    (s_rb + d_rb) | (s_g + d_g) | OPAQUE
}

/// Turns every channel that overflowed into 0xff.
#[inline]
fn saturate(rb: u32, g: u32) -> u32 {
    let mut rb = rb;
    if rb & 0xff00_0000 != 0 {
        rb |= 0x00ff_0000;
    }
    if rb & 0x0000_ff00 != 0 {
        rb |= 0x0000_00ff;
    }
    let g = if g & 0x00ff_0000 != 0 { G } else { g };
    rb & RB | g & G | OPAQUE
}

impl BlendMode {
    /// `opacity` is at most 255.
    // Every caller has a fixed mode, so most of this disappears.
    #[inline(always)]
    pub(crate) fn blend(self, d: u32, s: u32, opacity: u32) -> u32 {
        let alpha = s >> 24;
        let weight = weight(alpha, opacity);
        match self {
            // Exact for 0 and 255 too. Without branches the compiler does several pixels at once.
            Self::Normal => mix(d, s, weight),
            Self::Add => {
                let (rb, g) = scale(s, weight);
                saturate((d & RB) + rb, (d & G) + g)
            }
            Self::Subtract => {
                let (rb, g) = scale(s, weight);
                // An extra bit above each channel, which is gone where the result is negative.
                let rest = |d: u32, s: u32, extra: u32| {
                    let rest = (d | extra) - s;
                    let enough = rest & extra;
                    rest & (enough - (enough >> 8))
                };
                rest(d & RB, rb, 0x0100_0100) | rest(d & G, g, 0x0001_0000) | OPAQUE
            }
        }
    }
}

/// For text layers, whose colours are already multiplied by their alpha.
#[inline]
pub(crate) fn blend_premultiplied(d: u32, s: u32) -> u32 {
    let keep = (s >> 24 ^ 0xff) + 1;
    let rb = (((d & RB) * keep) >> 8 & RB) + (s & RB);
    let g = (((d & G) * keep) >> 8 & G) + (s & G);
    saturate(rb, g)
}

#[cfg(test)]
mod tests {
    use super::*;

    const GREY: u32 = 0xff80_8080;

    #[test]
    fn scaling_rounds_down() {
        for weight in 0..=255 {
            for value in 0..=255 {
                let want = value * weight / 255;
                let got = scale(value * 0x01_0101, weight);
                assert_eq!(got, (want * 0x01_0001, want << 8), "{value} {weight}");
            }
        }
    }

    #[test]
    fn normal() {
        let n = BlendMode::Normal;
        assert_eq!(n.blend(GREY, 0xff12_3456, 255), 0xff12_3456);
        assert_eq!(n.blend(GREY, 0x0012_3456, 255), GREY);
        assert_eq!(n.blend(GREY, 0xff12_3456, 0), GREY);
        // 200 * 128 / 255 is 100.4.
        assert_eq!(n.blend(0xff00_0000, 0x80c8_c8c8, 255), 0xff64_6464);
        assert_eq!(n.blend(0xff00_0000, 0xffc8_c8c8, 128), 0xff64_6464);
        // Both halves of the same grey are rounded down: 63 + 64.
        assert_eq!(n.blend(GREY, GREY, 127), 0xff7f_7f7f);
    }

    #[test]
    fn add_and_subtract_saturate_per_channel() {
        let s = 0xffff_0010;
        assert_eq!(BlendMode::Add.blend(GREY, s, 255), 0xffff_8090);
        assert_eq!(BlendMode::Subtract.blend(GREY, s, 255), 0xff00_8070);
        let s = 0xff00_ff00;
        assert_eq!(BlendMode::Add.blend(GREY, s, 255), 0xff80_ff80);
        assert_eq!(BlendMode::Subtract.blend(GREY, s, 255), 0xff80_0080);
        // Blue falls short without taking one from red.
        assert_eq!(
            BlendMode::Subtract.blend(GREY, 0xff10_00ff, 255),
            0xff70_8000
        );
    }

    #[test]
    fn premultiplied() {
        assert_eq!(blend_premultiplied(GREY, 0), GREY);
        assert_eq!(blend_premultiplied(GREY, 0xff01_0203), 0xff01_0203);
        assert_eq!(blend_premultiplied(0xffff_ffff, 0x7fff_ffff), 0xffff_ffff);
    }
}
