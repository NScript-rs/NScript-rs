// SPDX-License-Identifier: GPL-2.0-or-later
// Ported from ONScripter (ONScripter_effect.cpp), Copyright (c) 2001-2023 Ogapee. All rights reserved.
// Alpha blending ported from ONScripter_image.cpp, Copyright (c) 2001-2023 Ogapee.

//! Numbered screen transitions and screen shakes.

use std::f64::consts::PI;

use crate::{Canvas, Rect, Surface, Weight};

const STRIPE: i32 = 16;
const CURTAIN: i32 = 24;
const QUAKE_AMP: f64 = 12.0;
/// Keeps every shake offset inside the range of the C++ `Sint16`.
const MAX_AMPLITUDE: i32 = 2000;
const BLACK: u32 = 0xff00_0000;

/// Greyscale mask for effects 15 and 18. Dark areas change first. Only the blue channel is used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mask<'a>(pub &'a Surface);

/// Screen shakes: `quakey`, `quakex` and `quake`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quake {
    Vertical,
    Horizontal,
    Random,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransitionKind {
    Instant,
    ShutterLeft,
    ShutterRight,
    ShutterTop,
    ShutterBottom,
    CurtainLeft,
    CurtainRight,
    CurtainTop,
    CurtainBottom,
    Crossfade,
    ScrollLeft,
    ScrollRight,
    ScrollTop,
    ScrollBottom,
    MaskFade,
    MosaicOut,
    MosaicIn,
    MaskCrossfade,
}

impl TransitionKind {
    /// The effect number used in scripts.
    pub fn from_number(n: u32) -> Option<Self> {
        use TransitionKind::*;
        Some(match n {
            0 | 1 => Instant,
            2 => ShutterLeft,
            3 => ShutterRight,
            4 => ShutterTop,
            5 => ShutterBottom,
            6 => CurtainLeft,
            7 => CurtainRight,
            8 => CurtainTop,
            9 => CurtainBottom,
            10 => Crossfade,
            11 => ScrollLeft,
            12 => ScrollRight,
            13 => ScrollTop,
            14 => ScrollBottom,
            15 => MaskFade,
            16 => MosaicOut,
            17 => MosaicIn,
            18 => MaskCrossfade,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Transition<'a> {
    pub kind: TransitionKind,
    /// Used by `MaskFade` and `MaskCrossfade`. Without it they blend the whole area evenly.
    pub mask: Option<Mask<'a>>,
    /// The only part that changes. The mosaics ignore it until the last frame.
    pub area: Rect,
}

impl Transition<'_> {
    /// Draws the frame at `elapsed` of `duration` milliseconds onto `screen`, which holds the
    /// previous frame.
    ///
    /// # Panics
    /// If the three canvases differ in size.
    pub fn draw<C: Canvas>(&self, screen: &mut C, from: &C, to: &C, elapsed: u32, duration: u32) {
        use TransitionKind::*;

        assert_same_size(screen, from);
        assert_same_size(screen, to);
        let area = self.area.intersect(screen.rect()).unwrap_or_default();

        if self.kind == Instant || elapsed >= duration {
            screen.copy_from(to, area, area.x, area.y, area);
            return;
        }
        // How far along `span` the transition is, rounded down.
        let at = |span: i32| (span as u64 * u64::from(elapsed) / u64::from(duration)) as i32;

        match self.kind {
            MosaicOut => return screen.mosaic(from, 160 >> (5 - at(6))),
            MosaicIn => return screen.mosaic(to, 160 >> at(6)),
            _ if area.is_empty() => return,
            _ => {}
        }

        let (w, h) = (screen.rect().w, screen.rect().h);
        let mut blit = |src: &C, part: Rect, x: i32, y: i32| {
            screen.copy_from(src, part, x, y, area);
        };
        // Shutters and curtains only paint strips of `to` over the previous frame.
        let mut reveal = |part: Rect| blit(to, part, part.x, part.y);

        match self.kind {
            ShutterLeft => {
                let width = at(STRIPE);
                for i in 0..w / STRIPE {
                    reveal(Rect::new(i * STRIPE, 0, width, h));
                }
            }
            // The `- 1` is ONScripter's: the last column of each stripe waits for the end.
            ShutterRight => {
                let width = at(STRIPE);
                for i in 1..=w / STRIPE {
                    reveal(Rect::new(i * STRIPE - width - 1, 0, width, h));
                }
            }
            ShutterTop => {
                let height = at(STRIPE);
                for i in 0..h / STRIPE {
                    reveal(Rect::new(0, i * STRIPE, w, height));
                }
            }
            // As for the right shutter.
            ShutterBottom => {
                let height = at(STRIPE);
                for i in 1..=h / STRIPE {
                    reveal(Rect::new(0, i * STRIPE - height - 1, w, height));
                }
            }
            // Only the right curtain limits a strip to its own width.
            CurtainLeft => {
                let width = at(CURTAIN * 2);
                for i in 0..=w / CURTAIN {
                    let part = width - CURTAIN * CURTAIN * i / w;
                    if part >= 0 {
                        reveal(Rect::new(i * CURTAIN, 0, part, h));
                    }
                }
            }
            CurtainRight => {
                let width = at(CURTAIN * 2);
                for i in 0..=w / CURTAIN {
                    let part = (width - CURTAIN * CURTAIN * i / w).min(CURTAIN);
                    if part >= 0 {
                        reveal(Rect::new(w - i * CURTAIN - part, 0, part, h));
                    }
                }
            }
            CurtainTop => {
                let height = at(CURTAIN * 2);
                for i in 0..=h / CURTAIN {
                    let part = height - CURTAIN * CURTAIN * i / h;
                    if part >= 0 {
                        reveal(Rect::new(0, i * CURTAIN, w, part));
                    }
                }
            }
            CurtainBottom => {
                let height = at(CURTAIN * 2);
                for i in 0..=h / CURTAIN {
                    let part = height - CURTAIN * CURTAIN * i / h;
                    if part >= 0 {
                        reveal(Rect::new(0, h - i * CURTAIN - part, w, part));
                    }
                }
            }
            // The scrolls keep ONScripter's `- 1`, which shifts the incoming picture by a pixel.
            ScrollLeft => {
                let done = at(w);
                blit(from, Rect::new(0, 0, w - done, h), done, 0);
                blit(to, Rect::new(w - done - 1, 0, done, h), 0, 0);
            }
            ScrollRight => {
                let done = at(w);
                blit(from, Rect::new(done, 0, w - done, h), 0, 0);
                blit(to, Rect::new(0, 0, done, h), w - done - 1, 0);
            }
            ScrollTop => {
                let done = at(h);
                blit(from, Rect::new(0, 0, w, h - done), 0, done);
                blit(to, Rect::new(0, h - done - 1, w, done), 0, 0);
            }
            ScrollBottom => {
                let done = at(h);
                blit(from, Rect::new(0, done, w, h - done), 0, 0);
                blit(to, Rect::new(0, 0, w, done), 0, h - done - 1);
            }
            Crossfade => screen.mix(from, to, area, Weight::Even(at(256) as u8)),
            MaskFade => screen.mix(from, to, area, self.weight(at(256) as u32, true)),
            // Without a mask the low byte of 0..512 wraps, so it crossfades twice, as in C++.
            MaskCrossfade => screen.mix(from, to, area, self.weight(at(512) as u32, false)),
            Instant | MosaicOut | MosaicIn => unreachable!("handled above"),
        }
    }

    fn weight(&self, value: u32, sharp: bool) -> Weight<'_> {
        match self.mask {
            Some(Mask(mask)) if !mask.pixels().is_empty() => Weight::Mask { mask, value, sharp },
            _ => Weight::Even(value as u8),
        }
    }
}

fn assert_same_size<C: Canvas>(a: &C, b: &C) {
    assert_eq!(a.rect(), b.rect(), "canvases differ in size");
}

/// ONScripter's `alphaBlend`. `area` must lie on the surfaces.
pub(crate) fn mix_pictures(
    screen: &mut Surface,
    from: &Surface,
    to: &Surface,
    area: Rect,
    weight: Weight<'_>,
) {
    screen.rows_mut(area, |y, line| {
        let a = from.span(area.x, y, area.w);
        let b = to.span(area.x, y, area.w);
        match weight {
            Weight::Even(value) => {
                let alpha = u32::from(value) + 1;
                for ((out, &a), &b) in line.iter_mut().zip(a).zip(b) {
                    *out = mix(a, b, alpha);
                }
            }
            Weight::Mask { mask, value, sharp } => {
                let row = y as u32 % mask.height();
                let row = mask.span(0, row as i32, mask.width() as i32);
                // The mask repeats across the line.
                let mut levels = &row[area.x as usize % row.len()..];
                let mut done = 0;
                while done < line.len() {
                    let n = levels.len().min(line.len() - done);
                    let pairs = a[done..][..n].iter().zip(&b[done..][..n]);
                    let out = line[done..][..n].iter_mut().zip(pairs);
                    for ((out, (&a, &b)), &level) in out.zip(&levels[..n]) {
                        let over = value.saturating_sub(level & 0xff);
                        let full = sharp && over > 0;
                        let alpha = if full { 255 } else { over.min(255) };
                        *out = mix(a, b, alpha + 1);
                    }
                    done += n;
                    levels = row;
                }
            }
        }
    });
}

/// `BLEND_PIXEL_MASK`, including its wrapping arithmetic, with an opaque result.
pub(crate) fn mix(a: u32, b: u32, alpha: u32) -> u32 {
    let channels = |mask: u32| {
        let base = a & mask;
        let step = (b & mask).wrapping_sub(base).wrapping_mul(alpha) >> 8;
        base.wrapping_add(step) & mask
    };
    0xff00_0000 | channels(0x00ff_00ff) | channels(0x0000_ff00)
}

pub(crate) fn mosaic(screen: &mut Surface, picture: &Surface, size: i32) {
    let Rect { w, h, .. } = screen.rect();
    for bottom in (0..h).rev().step_by(size as usize) {
        for left in (0..w).step_by(size as usize) {
            let color = picture.pixel(left as u32, bottom as u32);
            screen.fill(Rect::new(left, bottom + 1 - size, size, size), color);
        }
    }
}

impl Quake {
    /// Draws the frame at `elapsed` of `duration` milliseconds. `random` supplies values in 0..3
    /// for [`Quake::Random`] and is not called otherwise. `amplitude` is limited to ±2000.
    ///
    /// # Panics
    /// If the canvases differ in size.
    pub fn draw<C: Canvas>(
        self,
        screen: &mut C,
        picture: &C,
        amplitude: i32,
        elapsed: u32,
        duration: u32,
        mut random: impl FnMut() -> u32,
    ) {
        assert_same_size(screen, picture);
        let full = screen.rect();
        if elapsed >= duration {
            screen.copy_from(picture, full, 0, 0, full);
            return;
        }
        let amplitude = amplitude.clamp(-MAX_AMPLITUDE, MAX_AMPLITUDE);

        if self == Quake::Random {
            let mut shift = || amplitude * ((random() % 3) as i32 - 1) * 2;
            let (x, y) = (shift(), shift());
            screen.fill(full, BLACK);
            screen.copy_from(picture, full, x, y, full);
            return;
        }

        // The order of operations matches the C++, so that truncation does too.
        let (count, total) = (f64::from(elapsed), f64::from(duration));
        let times = f64::from(amplitude);
        let wave = (PI * 2.0 * times * count / total).sin();
        let offset = (wave * QUAKE_AMP * times * (total - count) / total) as i32;

        // The uncovered edge turns black; the rest of an unmoved frame is overwritten.
        let (x, y, edge) = if self == Quake::Vertical {
            let top = if offset >= 0 { 0 } else { full.h + offset };
            (0, offset, Rect::new(0, top, full.w, offset.abs()))
        } else {
            let left = if offset >= 0 { 0 } else { full.w + offset };
            (offset, 0, Rect::new(left, 0, offset.abs(), full.h))
        };
        screen.copy_from(picture, full, x, y, full);
        screen.fill(edge, BLACK);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Random;
    use TransitionKind::*;

    const OLD: u32 = 0xff10_2030;

    /// Distinct opaque pixels: `tag` in red, then y and x.
    fn picture(width: u32, height: u32, tag: u8) -> Surface {
        let mut s = Surface::new(width, height, 0);
        for (i, p) in s.pixels_mut().iter_mut().enumerate() {
            let (x, y) = (i as u32 % width, i as u32 / width);
            *p = crate::rgb(tag, y as u8, x as u8);
        }
        s
    }

    fn frame_on(
        screen: &mut Surface,
        kind: TransitionKind,
        area: Rect,
        elapsed: u32,
        duration: u32,
    ) {
        let (w, h) = (screen.width(), screen.height());
        let (from, to) = (picture(w, h, 1), picture(w, h, 2));
        let t = Transition {
            kind,
            mask: None,
            area,
        };
        t.draw(screen, &from, &to, elapsed, duration);
    }

    fn frame(
        width: u32,
        height: u32,
        kind: TransitionKind,
        elapsed: u32,
        duration: u32,
    ) -> Surface {
        let mut screen = Surface::new(width, height, OLD);
        let area = screen.rect();
        frame_on(&mut screen, kind, area, elapsed, duration);
        screen
    }

    /// Checks every pixel: `Some((tag, x, y))` names a source pixel, `None` the old screen.
    fn check(s: &Surface, want: impl Fn(u32, u32) -> Option<(u8, u32, u32)>) {
        for y in 0..s.height() {
            for x in 0..s.width() {
                let color = want(x, y).map_or(OLD, |(t, x, y)| crate::rgb(t, y as u8, x as u8));
                assert_eq!(s.pixel(x, y), color, "at {x},{y}");
            }
        }
    }

    fn all_kinds() -> impl Iterator<Item = TransitionKind> {
        (1..=18).map(|n| TransitionKind::from_number(n).unwrap())
    }

    #[test]
    fn numbers() {
        assert_eq!(TransitionKind::from_number(0), Some(Instant));
        assert_eq!(TransitionKind::from_number(1), Some(Instant));
        assert_eq!(TransitionKind::from_number(10), Some(Crossfade));
        assert_eq!(TransitionKind::from_number(18), Some(MaskCrossfade));
        assert_eq!(TransitionKind::from_number(19), None);
        assert_eq!(TransitionKind::from_number(u32::MAX), None);
    }

    #[test]
    fn shutters() {
        // A quarter of the way: strips 4 pixels wide. 40 pixels hold two whole stripes.
        let to = |x, y| Some((2, x, y));
        check(&frame(40, 3, ShutterLeft, 1, 4), |x, y| {
            (x < 32 && x % 16 < 4).then(|| to(x, y))?
        });
        check(&frame(40, 3, ShutterRight, 1, 4), |x, y| {
            (x < 32 && (11..15).contains(&(x % 16))).then(|| to(x, y))?
        });
        check(&frame(3, 40, ShutterTop, 1, 4), |x, y| {
            (y < 32 && y % 16 < 4).then(|| to(x, y))?
        });
        check(&frame(3, 40, ShutterBottom, 1, 4), |x, y| {
            (y < 32 && (11..15).contains(&(y % 16))).then(|| to(x, y))?
        });
    }

    #[test]
    fn curtains() {
        // Width 48 at a quarter is 12; strip `i` lags by 576 * i / 72 = 8 * i.
        let lagged = |x: u32| match x / 24 {
            0 => x < 12,
            1 => x - 24 < 4,
            _ => false,
        };
        let to = |x, y| Some((2, x, y));
        check(&frame(72, 2, CurtainLeft, 1, 4), |x, y| {
            lagged(x).then(|| to(x, y))?
        });
        check(&frame(72, 2, CurtainRight, 1, 4), |x, y| {
            lagged(71 - x).then(|| to(x, y))?
        });
        check(&frame(2, 72, CurtainTop, 1, 4), |x, y| {
            lagged(y).then(|| to(x, y))?
        });
        check(&frame(2, 72, CurtainBottom, 1, 4), |x, y| {
            lagged(71 - y).then(|| to(x, y))?
        });
        // At three quarters strip `i` is 36 - 8 * i wide: up to 36 on the left, 24 on the right.
        check(&frame(72, 1, CurtainLeft, 3, 4), |x, y| {
            (x < 68).then_some((2, x, y))
        });
        check(&frame(72, 1, CurtainRight, 3, 4), |x, y| {
            (x >= 4).then_some((2, x, y))
        });
    }

    #[test]
    fn scrolls() {
        check(&frame(8, 2, ScrollLeft, 1, 4), |x, y| {
            Some(if x < 2 { (2, x + 5, y) } else { (1, x - 2, y) })
        });
        check(&frame(8, 2, ScrollRight, 1, 4), |x, y| match x {
            0..5 => Some((1, x + 2, y)),
            5 | 6 => Some((2, x - 5, y)),
            // The last column keeps the previous frame, here the old screen.
            _ => None,
        });
        check(&frame(2, 8, ScrollTop, 1, 4), |x, y| {
            Some(if y < 2 { (2, x, y + 5) } else { (1, x, y - 2) })
        });
        check(&frame(2, 8, ScrollBottom, 1, 4), |x, y| match y {
            0..5 => Some((1, x, y + 2)),
            5 | 6 => Some((2, x, y - 5)),
            _ => None,
        });
    }

    #[test]
    fn blending_is_bit_exact() {
        assert_eq!(mix(0x0000_0000, 0x00ff_ffff, 256), 0xffff_ffff);
        assert_eq!(mix(0x00ff_ffff, 0, 256), 0xff00_0000);
        assert_eq!(mix(0x00ff_ffff, 0x00ff_ffff, 1), 0xffff_ffff);
        assert_eq!(mix(0x0010_2030, 0x0030_2010, 128), 0xff20_2020);
        // The wrapped difference of blue borrows from red.
        assert_eq!(mix(0x0000_00ff, 0, 1), 0xff00_00fe);
    }

    #[test]
    fn crossfade_and_masks() {
        let from = Surface::new(3, 1, BLACK);
        let to = Surface::new(3, 1, crate::rgb(255, 255, 255));
        let mask =
            Surface::from_pixels(2, 1, vec![crate::rgb(9, 9, 0), crate::rgb(0, 0, 200)]).unwrap();
        let draw = |kind, mask, elapsed| {
            let mut screen = Surface::new(3, 1, OLD);
            let area = screen.rect();
            Transition { kind, mask, area }.draw(&mut screen, &from, &to, elapsed, 512);
            screen.pixels().iter().map(|p| p & 0xff).collect::<Vec<_>>()
        };
        let masked = Some(Mask(&mask));
        // Alpha is 128 + 1, and 255 * 129 / 256 = 128.
        assert_eq!(draw(Crossfade, masked, 256), [128; 3]);
        // Level 128: the dark mask pixel has switched, the light one is alpha 1.
        assert_eq!(draw(MaskFade, masked, 256), [255, 0, 255]);
        // Level 256: alpha 256 where the mask is 0, 56 + 1 where it is 200.
        assert_eq!(draw(MaskCrossfade, masked, 256), [255, 56, 255]);
        // Without a mask the low byte is used, so the fade restarts halfway.
        assert_eq!(draw(MaskCrossfade, None, 255), [255; 3]);
        assert_eq!(draw(MaskCrossfade, None, 256), [0; 3]);
        let empty = Surface::new(0, 5, 0);
        assert_eq!(draw(MaskFade, Some(Mask(&empty)), 256), [128; 3]);
    }

    #[test]
    fn mosaics() {
        // Level 5 is 5 pixels wide, counted from the bottom left.
        let block = |x: u32, y: u32| {
            let bottom = 6 - (6 - y) / 5 * 5;
            (x / 5 * 5, bottom)
        };
        for (kind, elapsed, tag) in [(MosaicOut, 0, 1), (MosaicIn, 5, 2)] {
            let mut screen = Surface::new(12, 7, OLD);
            // The area is ignored.
            frame_on(&mut screen, kind, Rect::default(), elapsed, 6);
            check(&screen, |x, y| {
                let (x, y) = block(x, y);
                Some((tag, x, y))
            });
        }
        // Level 0 means blocks of 160.
        check(&frame(12, 7, MosaicIn, 0, 6), |_, _| Some((2, 0, 6)));
        check(&frame(12, 7, MosaicOut, 5, 6), |_, _| Some((1, 0, 6)));
    }

    #[test]
    fn every_kind_finishes_inside_the_area() {
        let area = Rect::new(-3, 2, 20, 100);
        for kind in all_kinds() {
            for (elapsed, duration) in [(7, 7), (9, 7), (0, 0), (u32::MAX, u32::MAX)] {
                let mut screen = Surface::new(37, 23, OLD);
                frame_on(&mut screen, kind, area, elapsed, duration);
                check(&screen, |x, y| (x < 17 && y >= 2).then_some((2, x, y)));
            }
        }
    }

    #[test]
    fn area_clips_every_frame() {
        let area = Rect::new(5, 3, 20, 11);
        for kind in all_kinds().filter(|k| !matches!(k, MosaicOut | MosaicIn)) {
            for elapsed in 0..50 {
                let mut screen = Surface::new(37, 23, OLD);
                frame_on(&mut screen, kind, area, elapsed, 50);
                let mut unclipped = Surface::new(37, 23, OLD);
                let full = unclipped.rect();
                frame_on(&mut unclipped, kind, full, elapsed, 50);
                for y in 0..23 {
                    for x in 0..37 {
                        let inside = (5..25).contains(&x) && (3..14).contains(&y);
                        let want = if inside { unclipped.pixel(x, y) } else { OLD };
                        assert_eq!(screen.pixel(x, y), want, "{kind:?} {elapsed} at {x},{y}");
                    }
                }
            }
        }
    }

    #[test]
    fn extremes_do_not_panic() {
        let sizes = [(0, 0), (0, 5), (5, 0), (1, 1), (37, 23), (1, 100), (700, 1)];
        let areas = [
            Rect::default(),
            Rect::new(i32::MIN, i32::MIN, i32::MAX, i32::MAX),
            Rect::new(i32::MAX, 0, i32::MAX, -1),
            Rect::new(0, 0, i32::MAX, i32::MAX),
        ];
        let times = [
            (0, 1),
            (0, u32::MAX),
            (u32::MAX - 1, u32::MAX),
            (u32::MAX / 2, u32::MAX),
        ];
        for (w, h) in sizes {
            for kind in all_kinds() {
                for area in areas {
                    for (elapsed, duration) in times {
                        frame_on(&mut Surface::new(w, h, OLD), kind, area, elapsed, duration);
                    }
                }
            }
            let picture = Surface::new(w, h, OLD);
            for quake in [Quake::Vertical, Quake::Horizontal, Quake::Random] {
                for amplitude in [i32::MIN, -1, 0, 1, i32::MAX] {
                    for (elapsed, duration) in times {
                        let mut screen = Surface::new(w, h, 0);
                        quake.draw(&mut screen, &picture, amplitude, elapsed, duration, || {
                            u32::MAX
                        });
                    }
                }
            }
        }
    }

    #[test]
    fn quakes() {
        let pic = picture(40, 40, 2);
        let shake = |quake: Quake, amplitude, elapsed, values: &[u32]| {
            let mut screen = Surface::new(40, 40, OLD);
            let mut values = values.iter().copied();
            quake.draw(&mut screen, &pic, amplitude, elapsed, 8, || {
                values.next().expect("unexpected random call")
            });
            screen
        };
        let black = |s: &Surface, x, y| assert_eq!(s.pixel(x, y), BLACK);

        // sin(pi / 2) * 12 * 1 * 6 / 8 = 9.
        let down = shake(Quake::Vertical, 1, 2, &[]);
        black(&down, 39, 8);
        assert_eq!(down.pixel(3, 9), pic.pixel(3, 0));
        // sin(3 pi / 2) * 12 * 1 * 2 / 8 = -3.
        let left = shake(Quake::Horizontal, 1, 6, &[]);
        black(&left, 37, 39);
        assert_eq!(left.pixel(0, 5), pic.pixel(3, 5));

        // x takes the first value and y the second: (-10, 10).
        let random = shake(Quake::Random, 5, 0, &[0, 2]);
        assert_eq!(random.pixel(0, 10), pic.pixel(10, 0));
        black(&random, 0, 9);
        black(&random, 30, 39);

        for quake in [Quake::Vertical, Quake::Horizontal, Quake::Random] {
            assert_eq!(shake(quake, 7, 8, &[]), pic);
        }
    }

    /// The plain form of [`mix_pictures`], to compare with.
    fn mix_slowly(screen: &mut Surface, from: &Surface, to: &Surface, area: Rect, w: Weight<'_>) {
        for y in area.y..area.y + area.h {
            for x in area.x..area.x + area.w {
                let (x, y) = (x as u32, y as u32);
                let alpha = match w {
                    Weight::Mask { mask, value, sharp } => {
                        let level = mask.pixel(x % mask.width(), y % mask.height()) & 0xff;
                        let over = value.saturating_sub(level);
                        let alpha = if sharp && over > 0 {
                            255
                        } else {
                            over.min(255)
                        };
                        alpha + 1
                    }
                    Weight::Even(value) => u32::from(value) + 1,
                };
                let at = (y * screen.width() + x) as usize;
                screen.pixels_mut()[at] = mix(from.pixel(x, y), to.pixel(x, y), alpha);
            }
        }
    }

    #[test]
    fn mixing_is_the_same_as_the_plain_form() {
        let mut random = Random(2);
        let check = |random: &mut Random, w: u32, h: u32, area: Rect| {
            let [from, to, screen] = std::array::from_fn(|_| random.surface(w, h));
            let (mw, mh) = (1 + random.below(50), 1 + random.below(9));
            let mask = random.surface(mw, mh);
            let weight = match random.below(3) {
                0 => Weight::Even(random.pick(&[0, 1, 127, 255, 200])),
                _ => Weight::Mask {
                    mask: &mask,
                    value: random.pick(&[0, 1, 127, 255, 256, 400, 511, u32::MAX]),
                    sharp: random.below(2) == 0,
                },
            };
            let (mut got, mut want) = (screen.clone(), screen);
            mix_pictures(&mut got, &from, &to, area, weight);
            mix_slowly(&mut want, &from, &to, area, weight);
            assert!(got == want, "{w}x{h} {area:?} {weight:?}");
        };
        for _ in 0..3000 {
            let (w, h) = (random.side(), random.side());
            let part = random.rect(w, h);
            let area = part.intersect(Rect::new(0, 0, w as i32, h as i32));
            check(&mut random, w, h, area.unwrap_or_default());
        }
        // Large enough for several threads.
        for _ in 0..3 {
            check(&mut random, 700, 601, Rect::new(3, 1, 691, 599));
        }
    }
}
