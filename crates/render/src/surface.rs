// SPDX-License-Identifier: GPL-2.0-or-later

use std::{
    hash::{Hash, Hasher},
    sync::{Arc, Weak},
};

use crate::{Rect, bands::in_bands};

/// The largest width or height accepted, to keep sums of positions small. Games put the frames
/// of an animation side by side: a version of *Mangekyou 5* has pictures of 152320x720.
const MAX_SIDE: u32 = 1 << 18;
/// The most pixels accepted, to bound memory use on hostile input. This is 1 GiB.
const MAX_PIXELS: u64 = 1 << 28;

/// Whether a surface can have this size.
pub(crate) fn size_fits(width: u32, height: u32) -> bool {
    width <= MAX_SIDE && height <= MAX_SIDE && u64::from(width) * u64::from(height) <= MAX_PIXELS
}

/// An opaque pixel.
pub const fn rgb(r: u8, g: u8, b: u8) -> u32 {
    0xff00_0000 | (r as u32) << 16 | (g as u32) << 8 | b as u32
}

/// An image in memory. Pixels are `0xAARRGGBB`, not premultiplied, in rows from the top.
/// Clones share their pixels until one of them changes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Surface {
    width: u32,
    height: u32,
    pixels: Arc<Vec<u32>>,
}

/// Names the pixels of a surface, so that a copy of them can be kept elsewhere.
///
/// Surfaces with equal keys have equal pixels. While a key exists, no other pixels get an
/// equal one, even after the surface has changed or is gone.
#[derive(Debug, Clone)]
pub struct SurfaceKey(Weak<Vec<u32>>);

impl SurfaceKey {
    /// Whether a surface with these pixels still exists.
    pub fn is_alive(&self) -> bool {
        self.0.strong_count() > 0
    }
}

impl PartialEq for SurfaceKey {
    fn eq(&self, other: &Self) -> bool {
        self.0.ptr_eq(&other.0)
    }
}

impl Eq for SurfaceKey {}

impl Hash for SurfaceKey {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.0.as_ptr().hash(state);
    }
}

impl Surface {
    /// # Panics
    /// If a side is longer than 262,144 pixels or the whole surface takes more than 1 GiB.
    /// Check sizes that come from game data first.
    pub fn new(width: u32, height: u32, fill: u32) -> Self {
        assert!(size_fits(width, height), "surface too large");
        Self {
            width,
            height,
            pixels: Arc::new(vec![fill; width as usize * height as usize]),
        }
    }

    /// `None` if the pixel count does not match or a side is too long.
    pub fn from_pixels(width: u32, height: u32, pixels: Vec<u32>) -> Option<Self> {
        let fits = size_fits(width, height) && pixels.len() == width as usize * height as usize;
        fits.then_some(Self {
            width,
            height,
            pixels: Arc::new(pixels),
        })
    }

    pub fn key(&self) -> SurfaceKey {
        SurfaceKey(Arc::downgrade(&self.pixels))
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    /// The whole surface.
    pub fn rect(&self) -> Rect {
        Rect::new(0, 0, self.width as i32, self.height as i32)
    }

    pub fn pixels(&self) -> &[u32] {
        &self.pixels
    }

    pub fn pixels_mut(&mut self) -> &mut [u32] {
        Arc::<Vec<u32>>::make_mut(&mut self.pixels)
    }

    /// # Panics
    /// If the position is outside the surface.
    pub fn pixel(&self, x: u32, y: u32) -> u32 {
        assert!(x < self.width);
        self.pixels[self.offset(x as i32, y as i32)]
    }

    /// Row `y` from `x`, `len` pixels long. The span must lie inside the surface.
    pub(crate) fn span(&self, x: i32, y: i32, len: i32) -> &[u32] {
        let start = self.offset(x, y);
        &self.pixels[start..start + len as usize]
    }

    pub(crate) fn span_mut(&mut self, x: i32, y: i32, len: i32) -> &mut [u32] {
        let start = self.offset(x, y);
        &mut self.pixels_mut()[start..start + len as usize]
    }

    /// Calls `draw` with each row of `area`, which must lie on the surface, and its `y`.
    /// Large areas are drawn on several threads.
    pub(crate) fn rows_mut(&mut self, area: Rect, draw: impl Fn(i32, &mut [u32]) + Sync) {
        if area.is_empty() {
            return;
        }
        let stride = self.width as usize;
        let (x, w, h) = (area.x as usize, area.w as usize, area.h as usize);
        let rows = &mut self.pixels_mut()[area.y as usize * stride..][..h * stride];
        in_bands(rows, stride, w * h, |first, band| {
            for (y, row) in (area.y + first as i32..).zip(band.chunks_exact_mut(stride)) {
                draw(y, &mut row[x..][..w]);
            }
        });
    }

    fn offset(&self, x: i32, y: i32) -> usize {
        y as usize * self.width as usize + x as usize
    }

    /// Fills the part of `area` that is on the surface.
    pub fn fill(&mut self, area: Rect, color: u32) {
        if let Some(r) = area.intersect(self.rect()) {
            for y in r.y..r.y + r.h {
                self.span_mut(r.x, y, r.w).fill(color);
            }
        }
    }

    /// Copies `area` of `src`, alpha included, to `(x, y)`. Both sides are clipped, and
    /// nothing outside `clip` changes.
    pub fn copy_from(&mut self, src: &Surface, area: Rect, x: i32, y: i32, clip: Rect) {
        let Some(from) = area.intersect(src.rect()) else {
            return;
        };
        let x = x.saturating_add(from.x - area.x);
        let y = y.saturating_add(from.y - area.y);
        let to = Rect::new(x, y, from.w, from.h)
            .intersect(clip)
            .and_then(|r| r.intersect(self.rect()));
        if let Some(to) = to {
            for row in 0..to.h {
                let line = src.span(from.x + to.x - x, from.y + to.y - y + row, to.w);
                self.span_mut(to.x, to.y + row, to.w).copy_from_slice(line);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn numbered(width: u32, height: u32) -> Surface {
        Surface::from_pixels(width, height, (0..width * height).collect()).unwrap()
    }

    #[test]
    fn copy_clips_every_side() {
        let src = numbered(4, 4);
        for x in -6..6 {
            for y in -6..6 {
                let mut dst = Surface::new(5, 5, 99);
                let clip = Rect::new(1, 1, 3, 9);
                let area = Rect::new(1, 0, 9, 3);
                dst.copy_from(&src, area, x, y, clip);
                for dy in 0..5 {
                    for dx in 0..5 {
                        let (sx, sy) = (dx - x + 1, dy - y);
                        let inside = (1..4).contains(&dx)
                            && dy >= 1
                            && (1..4).contains(&sx)
                            && (0..3).contains(&sy);
                        let want = if inside { (sy * 4 + sx) as u32 } else { 99 };
                        assert_eq!(dst.pixel(dx as u32, dy as u32), want);
                    }
                }
            }
        }
    }

    #[test]
    fn keys_follow_the_pixels() {
        let mut a = numbered(2, 2);
        let b = a.clone();
        let key = a.key();
        assert_eq!(key, b.key());
        a.pixels_mut()[0] = 7;
        assert_ne!(key, a.key());
        assert_eq!((b.pixel(0, 0), key == b.key()), (0, true));
        drop(b);
        assert!(!key.is_alive());

        // Also when nothing else shares the pixels.
        let key = a.key();
        a.pixels_mut()[0] = 8;
        assert!(key != a.key() && !key.is_alive());
    }

    #[test]
    fn size_checks() {
        assert!(Surface::from_pixels(2, 2, vec![0; 3]).is_none());
        assert!(Surface::from_pixels(MAX_SIDE + 1, 0, vec![]).is_none());
        assert!(size_fits(16_384, 16_384) && size_fits(152_320, 720));
        assert!(!size_fits(16_385, 16_384) && !size_fits(MAX_SIDE, MAX_SIDE));
    }
}
