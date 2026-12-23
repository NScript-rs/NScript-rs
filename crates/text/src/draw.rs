// SPDX-License-Identifier: GPL-2.0-or-later
// Ported from ONScripter (ONScripter_text.cpp, AnimationInfo.cpp), Copyright (c) 2001-2023
// Ogapee. All rights reserved.

use nscript_render::Surface;

use crate::font::Glyph;

/// Draws a glyph with its top left corner at `(x, y)`. Colours on `target` are multiplied by
/// alpha. If `rotated`, the glyph is turned clockwise.
pub(crate) fn draw_glyph(
    target: &mut Surface,
    glyph: &Glyph,
    x: i32,
    y: i32,
    color: u32,
    rotated: bool,
) {
    let (width, height) = if rotated {
        (glyph.height, glyph.width)
    } else {
        (glyph.width, glyph.height)
    };
    let (target_width, target_height) = (target.width() as i32, target.height() as i32);
    let columns = x.saturating_neg().max(0)..width.min(target_width.saturating_sub(x));
    let rows = y.saturating_neg().max(0)..height.min(target_height.saturating_sub(y));
    let pixels = target.pixels_mut();
    for row in rows {
        for column in columns.clone() {
            let source = if rotated {
                (glyph.height - 1 - column) * glyph.width + row
            } else {
                row * glyph.width + column
            };
            let at = (y + row) as usize * target_width as usize + (x + column) as usize;
            let coverage = glyph.coverage[source as usize];
            pixels[at] = blend(pixels[at], u32::from(coverage), color);
        }
    }
}

fn blend(d: u32, coverage: u32, color: u32) -> u32 {
    match coverage {
        0 => d,
        255 => color | 0xff00_0000,
        _ => {
            let rest = coverage ^ 0xff;
            let alpha = d >> 24;
            let keep = ((rest * (alpha + 1)) >> 8) + 1;
            let out_alpha = ((rest * ((alpha ^ 0xff) + 1)) >> 8) ^ 0xff;
            let add = coverage + 1;
            let red_blue = ((d & 0xff_00ff) * keep + (color & 0xff_00ff) * add) >> 8;
            let green = ((d & 0xff00) * keep + (color & 0xff00) * add) >> 8;
            (red_blue & 0xff_00ff) | (green & 0xff00) | out_alpha << 24
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn glyph() -> Glyph {
        Glyph {
            left: 0,
            top: 0,
            width: 3,
            height: 2,
            coverage: vec![255, 0, 0, 0, 0, 128],
        }
    }

    fn lit(surface: &Surface) -> Vec<(u32, u32)> {
        let all = (0..surface.height()).flat_map(|y| (0..surface.width()).map(move |x| (x, y)));
        all.filter(|&(x, y)| surface.pixel(x, y) != 0).collect()
    }

    #[test]
    fn upright_turned_and_clipped() {
        let mut target = Surface::new(4, 4, 0);
        draw_glyph(&mut target, &glyph(), 1, 1, 0xffffff, false);
        assert_eq!(lit(&target), [(1, 1), (3, 2)]);
        assert_eq!(target.pixel(1, 1), 0xffff_ffff);
        assert_eq!(target.pixel(3, 2) >> 24, 0x80);

        let mut target = Surface::new(4, 4, 0);
        draw_glyph(&mut target, &glyph(), 0, 0, 0xffffff, true);
        assert_eq!(lit(&target), [(1, 0), (0, 2)]);

        let mut target = Surface::new(4, 4, 0);
        for (x, y) in [(-2, -1), (3, 3), (-9, 0), (i32::MAX, i32::MIN)] {
            draw_glyph(&mut target, &glyph(), x, y, 0xffffff, false);
        }
        assert_eq!(lit(&target), [(0, 0), (3, 3)]);
    }

    #[test]
    fn half_covered_pixels_keep_what_is_below() {
        assert_eq!(blend(0xff00_00ff, 0, 0xff0000), 0xff00_00ff);
        let mixed = blend(0xff00_00ff, 127, 0xff0000);
        assert_eq!(mixed >> 24, 0xff);
        assert!((mixed >> 16 & 0xff).abs_diff(127) <= 1 && (mixed & 0xff).abs_diff(128) <= 1);
    }
}
