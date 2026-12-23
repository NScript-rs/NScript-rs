// SPDX-License-Identifier: GPL-2.0-or-later
// Ported from ONScripter (AnimationInfo.cpp), Copyright (c) 2001-2023 Ogapee. All rights
// reserved.

//! Pixel arithmetic. Red and blue are computed together in one word and green in another,
//! and carries between the two are part of the result. The formulas are kept as they are
//! in ONScripter so that every rounding step matches.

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

/// `d + (s - d) * weight / 256`, where `weight` is at most 256.
fn mix(d: u32, s: u32, weight: u32) -> u32 {
    let part = |mask: u32| {
        let d = d & mask;
        let delta = (s & mask).wrapping_sub(d).wrapping_mul(weight) >> 8;
        d.wrapping_add(delta) & mask
    };
    part(RB) | part(G) | OPAQUE
}

/// Turns every channel that overflowed into 0xff.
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
    /// `opacity` runs from 1 to 256.
    pub(crate) fn blend(self, d: u32, s: u32, opacity: u32) -> u32 {
        let alpha = s >> 24;
        match self {
            Self::Normal if alpha == 255 && opacity == 256 => s,
            Self::Normal if alpha == 0 => d,
            Self::Normal => mix(d, s, ((alpha * opacity) >> 8) + 1),
            Self::Add => {
                let weight = ((alpha * opacity) >> 8) + 1;
                let rb = (d & RB) + (((s & RB) * weight) >> 8 & RB);
                let g = (d & G) + (((s & G) * weight) >> 8);
                saturate(rb, g)
            }
            Self::Subtract => {
                let weight = ((alpha * opacity) >> 8) + 1;
                let mut rb = (d & RB).wrapping_sub(((s & RB) * weight) >> 8 & RB);
                // A borrow leaves the bits above a channel set.
                if rb & 0xff00_0000 != 0 {
                    rb &= !0x00ff_0000;
                }
                if rb & 0x0000_ff00 != 0 {
                    rb &= !0x0000_00ff;
                }
                let mut g = (d & G).wrapping_sub(((s & G) * weight) >> 8);
                if g & 0x00ff_0000 != 0 {
                    g = 0;
                }
                rb & RB | g & G | OPAQUE
            }
        }
    }
}

/// For text layers, whose colours are already multiplied by their alpha.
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
    fn normal() {
        let n = BlendMode::Normal;
        assert_eq!(n.blend(GREY, 0xff12_3456, 256), 0xff12_3456);
        assert_eq!(n.blend(GREY, 0x0012_3456, 256), GREY);
        // Weight 129/256: 0 + 200 * 129 / 256 = 100.
        assert_eq!(n.blend(0xff00_0000, 0x80c8_c8c8, 256), 0xff64_6464);
        // Opacity 128 on an opaque pixel: alpha 127, weight 128.
        assert_eq!(n.blend(0xff00_0000, 0xffc8_c8c8, 128), 0xff64_6464);
    }

    #[test]
    fn add_and_subtract_saturate_per_channel() {
        let s = 0xffff_0010;
        assert_eq!(BlendMode::Add.blend(GREY, s, 256), 0xffff_8090);
        assert_eq!(BlendMode::Subtract.blend(GREY, s, 256), 0xff00_8070);
        let s = 0xff00_ff00;
        assert_eq!(BlendMode::Add.blend(GREY, s, 256), 0xff80_ff80);
        assert_eq!(BlendMode::Subtract.blend(GREY, s, 256), 0xff80_0080);
    }

    #[test]
    fn premultiplied() {
        assert_eq!(blend_premultiplied(GREY, 0), GREY);
        assert_eq!(blend_premultiplied(GREY, 0xff01_0203), 0xff01_0203);
        assert_eq!(blend_premultiplied(0xffff_ffff, 0x7fff_ffff), 0xffff_ffff);
    }
}
