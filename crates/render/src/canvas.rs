// SPDX-License-Identifier: GPL-2.0-or-later

use crate::{Rect, Sprite, Surface};

/// Something that scenes and transitions can be drawn on.
///
/// [`Surface`] is the reference: any other canvas must give the same pixels. A clone is a
/// separate picture with the same contents.
pub trait Canvas: Clone {
    /// The whole canvas, starting at 0, 0.
    fn rect(&self) -> Rect;

    /// Fills the part of `area` that is on the canvas.
    fn fill(&mut self, area: Rect, color: u32);

    /// Copies `area` of another canvas to `(x, y)`. Both sides are clipped, and nothing
    /// outside `clip` changes.
    fn copy_from(&mut self, src: &Self, area: Rect, x: i32, y: i32, clip: Rect);

    /// As [`Canvas::copy_from`], from a picture in memory.
    fn put(&mut self, src: &Surface, area: Rect, x: i32, y: i32, clip: Rect);

    /// Draws the current cell of a sprite, whether it is visible or not.
    fn draw_sprite(&mut self, sprite: &Sprite, clip: Rect);

    /// Changes the colours of the part of `area` that is on the canvas.
    fn filter(&mut self, area: Rect, filter: Filter);

    /// Mixes two canvases of the same size as this one. The result is opaque. `area` must
    /// lie on the canvas.
    fn mix(&mut self, from: &Self, to: &Self, area: Rect, weight: Weight<'_>);

    /// Fills the canvas with square blocks, aligned to the bottom left corner. Each takes the
    /// colour of its bottom left pixel in `picture`, which has the same size.
    fn mosaic(&mut self, picture: &Self, block: u32);

    /// The present contents. Slow for a canvas that is not in memory.
    fn read(&self) -> Surface;
}

/// A change of colour that looks at one pixel at a time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Filter {
    /// `nega`
    Invert,
    /// `monocro`, with the tint for pure white.
    Monochrome([u8; 3]),
    /// The text window: multiplies by a colour.
    Shade([u8; 3]),
}

/// How much of the second picture [`Canvas::mix`] takes.
#[derive(Debug, Clone, Copy)]
pub enum Weight<'a> {
    /// 0 to 255. Even 0 takes 1/256.
    Even(u8),
    /// From the blue channel of a mask, which is repeated to cover the canvas and not empty.
    /// Dark areas change first as `value` rises.
    Mask {
        mask: &'a Surface,
        value: u32,
        /// Whether each pixel changes at once.
        sharp: bool,
    },
}

impl Canvas for Surface {
    fn rect(&self) -> Rect {
        self.rect()
    }

    fn fill(&mut self, area: Rect, color: u32) {
        self.fill(area, color);
    }

    fn copy_from(&mut self, src: &Self, area: Rect, x: i32, y: i32, clip: Rect) {
        self.copy_from(src, area, x, y, clip);
    }

    fn put(&mut self, src: &Surface, area: Rect, x: i32, y: i32, clip: Rect) {
        self.copy_from(src, area, x, y, clip);
    }

    fn draw_sprite(&mut self, sprite: &Sprite, clip: Rect) {
        sprite.draw(self, clip);
    }

    fn filter(&mut self, area: Rect, filter: Filter) {
        crate::scene::filter(self, area, filter);
    }

    fn mix(&mut self, from: &Self, to: &Self, area: Rect, weight: Weight<'_>) {
        crate::transition::mix_pictures(self, from, to, area, weight);
    }

    fn mosaic(&mut self, picture: &Self, block: u32) {
        crate::transition::mosaic(self, picture, block as i32);
    }

    fn read(&self) -> Surface {
        self.clone()
    }
}
