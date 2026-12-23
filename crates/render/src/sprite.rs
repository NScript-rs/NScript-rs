// SPDX-License-Identifier: GPL-2.0-or-later
// Ported from ONScripter (AnimationInfo.cpp), Copyright (c) 2001-2023 Ogapee. All rights
// reserved.

use std::cmp::Ordering;

use crate::bands::in_bands;
use crate::blend::blend_premultiplied;
use crate::surface::size_fits;
use crate::tag::parse_rectangle;
use crate::{Animation, BlendMode, DecodedImage, LoopMode, Rect, Surface, Transparency};

/// An image with one or more cells side by side, ready to be drawn.
#[derive(Debug, Clone)]
pub struct Sprite {
    image: Surface,
    /// Colours are already multiplied by alpha. Used for text.
    premultiplied: bool,
    animation: Animation,
    cell: u32,
    backwards: bool,
    next_time: u64,
    /// Top left corner, or the centre if `affine` is set.
    pub x: i32,
    pub y: i32,
    pub visible: bool,
    /// 255 is fully drawn. This multiplies the transparency of the image.
    pub opacity: u8,
    /// Set for extended sprites (`lsp2` and related commands).
    pub affine: Option<Affine>,
    /// How the sprite is combined with what is behind it when `affine` is not set. Only
    /// falling layers use anything but the default.
    pub blend: BlendMode,
}

/// Scaling and rotation around the centre of a sprite.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Affine {
    /// Percent. Negative values mirror the sprite.
    pub scale_x: i32,
    pub scale_y: i32,
    /// Degrees, anticlockwise.
    pub rotation: i32,
    pub blend: BlendMode,
}

impl Sprite {
    /// Applies the transparency of an image string to a decoded image. `mask` is the
    /// decoded file named by [`Transparency::Mask`].
    ///
    /// `None` if the image is too narrow for its cells.
    pub fn new(
        image: DecodedImage,
        transparency: &Transparency,
        mask: Option<&Surface>,
        animation: Animation,
        now: u64,
    ) -> Option<Self> {
        let cells = animation.cells();
        let image = apply_transparency(image, transparency, mask, cells)?;
        Some(Self::from_surface(image, false, animation, now))
    }

    /// Text drawn elsewhere, with colours already multiplied by alpha.
    pub fn from_premultiplied(image: Surface, animation: Animation, now: u64) -> Self {
        Self::from_surface(image, true, animation, now)
    }

    /// The `>width,height,#RRGGBB…` form of an image string. `None` if `name` is not one
    /// or its size is unusable.
    pub fn rectangle(name: &[u8], animation: Animation, now: u64) -> Option<Self> {
        let (w, h, colors) = parse_rectangle(name)?;
        if w == 0 || h == 0 || !size_fits(w, h) {
            return None;
        }
        let mut image = Surface::new(w, h, 0);
        let count = colors.len() as u64;
        let edge = |i: usize| (u64::from(w) * i as u64 / count) as i32;
        for (i, &color) in colors.iter().enumerate() {
            let band = Rect::new(edge(i), 0, edge(i + 1) - edge(i), h as i32);
            image.fill(band, color);
        }
        Some(Self::from_surface(image, false, animation, now))
    }

    fn from_surface(image: Surface, premultiplied: bool, animation: Animation, now: u64) -> Self {
        let next_time = now + u64::from(animation.durations[0]);
        Self {
            image,
            premultiplied,
            animation,
            cell: 0,
            backwards: false,
            next_time,
            x: 0,
            y: 0,
            visible: true,
            opacity: 255,
            affine: None,
            blend: BlendMode::Normal,
        }
    }

    /// Width of one cell.
    pub fn width(&self) -> u32 {
        self.image.width() / self.animation.cells()
    }

    pub fn height(&self) -> u32 {
        self.image.height()
    }

    pub fn cells(&self) -> u32 {
        self.animation.cells()
    }

    pub fn cell(&self) -> u32 {
        self.cell
    }

    /// Out of range values select the nearest cell.
    pub fn set_cell(&mut self, cell: i32) {
        self.cell = cell.clamp(0, self.cells() as i32 - 1) as u32;
    }

    /// When [`Sprite::advance`] next has something to do.
    pub fn next_change(&self) -> Option<u64> {
        let animated = self.visible && self.animation.loop_mode != LoopMode::Manual;
        animated.then_some(self.next_time)
    }

    /// Moves the animation on to time `now` and reports whether the cell may have changed.
    pub fn advance(&mut self, now: u64) -> bool {
        if self.next_change().is_none_or(|next| next > now) {
            return false;
        }
        let mut changed = false;
        let mut steps = 0;
        while self.next_time <= now {
            changed = self.step();
            let duration = self.animation.durations[self.cell as usize];
            if duration == 0 {
                self.next_time = now;
                break;
            }
            self.next_time += u64::from(duration);
            steps += 1;
            if steps == 2 * self.cells() && self.next_time <= now {
                // After a long pause, skip whole cycles instead of stepping through them.
                let cycle = self.cycle_time();
                self.next_time += (now - self.next_time) / cycle * cycle;
            }
        }
        changed
    }

    /// How long the animation takes to repeat, once it has been running for a while.
    /// Every duration that is part of it is known not to be 0.
    fn cycle_time(&self) -> u64 {
        let durations = &self.animation.durations;
        let sum: u64 = durations.iter().map(|&d| u64::from(d)).sum();
        let last = u64::from(durations[durations.len() - 1]);
        match self.animation.loop_mode {
            LoopMode::StopAtEnd => last,
            // The first and last cells are shown once per cycle, the others twice.
            LoopMode::PingPong if durations.len() > 1 => 2 * sum - u64::from(durations[0]) - last,
            _ => sum,
        }
    }

    fn step(&mut self) -> bool {
        let last = self.cells() - 1;
        match self.animation.loop_mode {
            LoopMode::Manual => return false,
            LoopMode::Restart => self.cell = if self.cell == last { 0 } else { self.cell + 1 },
            LoopMode::StopAtEnd if self.cell == last => return false,
            LoopMode::StopAtEnd => self.cell += 1,
            LoopMode::PingPong => {
                if self.backwards && self.cell == 0 {
                    self.backwards = false;
                    self.cell = 1.min(last);
                } else if self.backwards {
                    self.cell -= 1;
                } else if self.cell == last {
                    self.backwards = true;
                    self.cell = last.saturating_sub(1);
                } else {
                    self.cell += 1;
                }
            }
        }
        true
    }

    /// The alpha of the current cell under a screen position, for transparent buttons.
    /// Rotation and scaling are ignored, as in ONScripter.
    pub fn alpha_at(&self, x: i32, y: i32) -> u8 {
        let (x, y) = (x.saturating_sub(self.x), y.saturating_sub(self.y));
        let cell = Rect::new(0, 0, self.width() as i32, self.height() as i32);
        if cell.intersect(Rect::new(x, y, 1, 1)).is_none() {
            return 0;
        }
        (self
            .image
            .pixel(x as u32 + self.cell_start() as u32, y as u32)
            >> 24) as u8
    }

    fn cell_start(&self) -> i32 {
        (self.width() * self.cell) as i32
    }

    /// Which pixels the current cell changes and from where it takes them. `None` if there
    /// are none inside `clip`.
    pub fn pixels(&self, clip: Rect) -> Option<Pixels<'_>> {
        let blend = match self.affine {
            None if self.premultiplied => SpriteBlend::Premultiplied,
            None => SpriteBlend::Mode(self.blend),
            Some(affine) => SpriteBlend::Mode(affine.blend),
        };
        let (start, place) = match self.affine {
            None => {
                let place = Rect::new(self.x, self.y, self.width() as i32, self.height() as i32);
                // If the width is not a multiple of the cell count, cells start at the exact
                // fraction here but not below. ONScripter does the same.
                let cells = u64::from(self.cells());
                let start = u64::from(self.image.width()) * u64::from(self.cell) / cells;
                let start = start as i32;
                let area = place.intersect(clip)?;
                let place = Place::Straight {
                    area,
                    source: [area.x - self.x + start, area.y - self.y],
                };
                (start, place)
            }
            Some(affine) => {
                let place = Place::Affine(self.affine_area(clip, affine)?);
                (self.cell_start(), place)
            }
        };
        Some(Pixels {
            image: &self.image,
            cell: Rect::new(start, 0, self.width() as i32, self.height() as i32),
            blend,
            opacity: u32::from(self.opacity) + 1,
            place,
        })
    }

    /// Draws the current cell, changing nothing outside `clip`.
    pub fn draw(&self, target: &mut Surface, clip: Rect) {
        let Some(pixels) = clip
            .intersect(target.rect())
            .and_then(|clip| self.pixels(clip))
        else {
            return;
        };
        // One closure for each mode, so that each loop is compiled for one blend.
        let (place, opacity) = (&pixels.place, pixels.opacity);
        match pixels.blend {
            SpriteBlend::Premultiplied => self.draw_place(target, place, blend_premultiplied),
            SpriteBlend::Mode(BlendMode::Normal) => {
                let blend = |d, s| BlendMode::Normal.blend(d, s, opacity);
                self.draw_place(target, place, blend);
            }
            SpriteBlend::Mode(BlendMode::Add) => {
                let blend = |d, s| BlendMode::Add.blend(d, s, opacity);
                self.draw_place(target, place, blend);
            }
            SpriteBlend::Mode(BlendMode::Subtract) => {
                let blend = |d, s| BlendMode::Subtract.blend(d, s, opacity);
                self.draw_place(target, place, blend);
            }
        }
    }

    fn draw_place(
        &self,
        target: &mut Surface,
        place: &Place,
        blend: impl Fn(u32, u32) -> u32 + Sync,
    ) {
        match place {
            Place::Straight { area, source } => target.rows_mut(*area, |y, out| {
                let line = self.image.span(source[0], source[1] + y - area.y, area.w);
                for (d, &s) in out.iter_mut().zip(line) {
                    *d = blend(*d, s);
                }
            }),
            Place::Affine(area) => self.draw_affine(target, area, blend),
        }
    }

    fn affine_area(&self, clip: Rect, affine: Affine) -> Option<AffineArea> {
        let (w, h) = (i64::from(self.width()), i64::from(self.height()));
        let matrix = Matrix::new(affine)?;
        let corners = matrix.corners(affine, w, h, self.x.into(), self.y.into());
        let (min_y, max_y) = bounds(corners.map(|c| c[1]));
        let (min_x, max_x) = bounds(corners.map(|c| c[0]));
        let min_y = min_y.max(clip.y.into());
        let max_y = max_y.min(i64::from(clip.y + clip.h) - 1);
        let min_x = min_x.max(clip.x.into());
        let max_x = max_x.min(i64::from(clip.x + clip.w) - 1);

        let row = |y: i64| {
            // Narrow the row to what lies between the edges of the rotated rectangle.
            let (mut left, mut right) = (min_x, max_x);
            for i in 0..4 {
                let [ax, ay] = corners[i];
                let [bx, by] = corners[(i + 1) % 4];
                if ay == by {
                    continue;
                }
                let x = (bx - ax) * (y - ay) / (by - ay) + ax;
                if by > ay {
                    left = left.max(x);
                } else {
                    right = right.min(x);
                }
            }
            if left > right {
                [0, 0]
            } else {
                [left as i32, right as i32 + 1]
            }
        };
        let rows: Vec<_> = (min_y..=max_y).map(row).collect();
        (!rows.is_empty()).then_some(AffineArea {
            top: min_y as i32,
            rows,
            inverse: matrix.inverse,
            center: [self.x, self.y],
            cell: [self.width(), self.height()],
            cell_start: self.cell_start() as u32,
        })
    }

    fn draw_affine(
        &self,
        target: &mut Surface,
        area: &AffineArea,
        blend: impl Fn(u32, u32) -> u32 + Sync,
    ) {
        let [[xx, xy], [yx, yy]] = area.inverse;
        let [w, h] = area.cell.map(i64::from);
        let center = i64::from(self.x);
        let (image, stride) = (self.image.pixels(), self.image.width() as usize);
        let stride_out = target.width() as usize;
        let start = area.top as usize * stride_out;
        let rows = &mut target.pixels_mut()[start..][..area.rows.len() * stride_out];
        let work = area.rows.iter().map(|[l, r]| (r - l) as usize).sum();
        in_bands(rows, stride_out, work, |first, band| {
            let lines = band.chunks_exact_mut(stride_out);
            let bounds = &area.rows[first..];
            for ((y, out), &[left, right]) in (first..).zip(lines).zip(bounds) {
                let dy = i64::from(area.top) + y as i64 - i64::from(self.y);
                let row_x = ((xy * dy) >> 9) + w;
                let row_y = ((yy * dy) >> 9) + h;
                // Only the columns that fall inside the cell: `((a * x) >> 9) + row` must
                // be in `0..2 * size`.
                let inside = |a, row: i64, size: i64| within(a, -row << 9, (2 * size - row) << 9);
                let (across, down) = (inside(xx, row_x, w), inside(yx, row_y, h));
                let from = (i64::from(left) - center).max(across.0).max(down.0);
                let to = (i64::from(right) - center).min(across.1).min(down.1);
                if from >= to {
                    continue;
                }
                let (mut along_x, mut along_y) = (xx * from, yx * from);
                for d in &mut out[(from + center) as usize..(to + center) as usize] {
                    let source_x = (((along_x >> 9) + row_x) >> 1) as usize;
                    let source_y = (((along_y >> 9) + row_y) >> 1) as usize;
                    let s = image[source_y * stride + source_x + area.cell_start as usize];
                    *d = blend(*d, s);
                    along_x += xx;
                    along_y += yx;
                }
            }
        });
    }
}

/// The `x` with `low <= a * x < high`, as the first one and the one after the last.
fn within(a: i64, low: i64, high: i64) -> (i64, i64) {
    // Divides by a positive number, rounding up.
    let up = |n: i64, by: i64| -(-n).div_euclid(by);
    match a.cmp(&0) {
        Ordering::Greater => (up(low, a), up(high, a)),
        Ordering::Less => (up(1 - high, -a), up(1 - low, -a)),
        Ordering::Equal if (low..high).contains(&0) => (i64::MIN, i64::MAX),
        Ordering::Equal => (0, 0),
    }
}

/// The pixels that a sprite changes, for drawing it on something other than a [`Surface`].
#[derive(Debug, Clone)]
pub struct Pixels<'a> {
    pub image: &'a Surface,
    /// The part of the image that is shown.
    pub cell: Rect,
    pub blend: SpriteBlend,
    /// From 1 to 256.
    pub opacity: u32,
    pub place: Place,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpriteBlend {
    Mode(BlendMode),
    /// The colours are already multiplied by alpha, and opacity does not count.
    Premultiplied,
}

#[derive(Debug, Clone)]
pub enum Place {
    /// `area` of the screen shows the image from `source` on.
    Straight {
        area: Rect,
        source: [i32; 2],
    },
    Affine(AffineArea),
}

/// A scaled or rotated cell. For a pixel at `d` from `center`, the place in the cell is
/// `((inverse * d >> 9) + cell) >> 1`, with each product shifted before the sum. Pixels
/// that fall outside the cell do not change.
#[derive(Debug, Clone)]
pub struct AffineArea {
    pub top: i32,
    /// For each row from `top` on, the first column and the one after the last.
    pub rows: Vec<[i32; 2]>,
    pub inverse: [[i64; 2]; 2],
    pub center: [i32; 2],
    pub cell: [u32; 2],
    /// The column of the image where the cell starts.
    pub cell_start: u32,
}

fn bounds(values: [i64; 4]) -> (i64, i64) {
    let [a, b, c, d] = values;
    (a.min(b).min(c).min(d), a.max(b).max(c).max(d))
}

/// Fixed-point transform with 10 fractional bits.
struct Matrix {
    forward: [[i64; 2]; 2],
    inverse: [[i64; 2]; 2],
}

impl Matrix {
    fn new(affine: Affine) -> Option<Self> {
        // Larger scales than this overflow ONScripter's 32-bit integers.
        let limit = |scale: i32| i64::from(scale.clamp(-100_000, 100_000));
        let (sx, sy) = (limit(affine.scale_x), limit(affine.scale_y));
        if sx == 0 || sy == 0 {
            return None;
        }
        let (cos, sin) = if affine.rotation == 0 {
            (1024, 0)
        } else {
            let angle = -std::f64::consts::PI * f64::from(affine.rotation) / 180.0;
            ((1024.0 * angle.cos()) as i64, (1024.0 * angle.sin()) as i64)
        };
        let m = [
            [cos * sx / 100, -sin * sy / 100],
            [sin * sx / 100, cos * sy / 100],
        ];
        let determinant = sx * sy;
        Some(Self {
            forward: m,
            inverse: [
                [
                    m[1][1] * 10_000 / determinant,
                    -m[0][1] * 10_000 / determinant,
                ],
                [
                    -m[1][0] * 10_000 / determinant,
                    m[0][0] * 10_000 / determinant,
                ],
            ],
        })
    }

    /// Screen positions of the corners, in an order that keeps the inside on one side.
    fn corners(&self, affine: Affine, w: i64, h: i64, x: i64, y: i64) -> [[i64; 2]; 4] {
        let m = self.forward;
        [[-w, -h], [-w, h], [w, h], [w, -h]].map(|[cx, cy]| {
            let (cx, cy) = (cx / 2, cy / 2);
            let cx = if affine.scale_x < 0 { -cx } else { cx };
            let cy = if affine.scale_y < 0 { -cy } else { cy };
            [
                (m[0][0] * cx + m[0][1] * cy) / 1024 + x,
                (m[1][0] * cx + m[1][1] * cy) / 1024 + y,
            ]
        })
    }
}

fn with_alpha(pixel: u32, alpha: u32) -> u32 {
    pixel & 0x00ff_ffff | alpha << 24
}

fn apply_transparency(
    decoded: DecodedImage,
    transparency: &Transparency,
    mask: Option<&Surface>,
    cells: u32,
) -> Option<Surface> {
    let DecodedImage {
        mut surface,
        has_alpha,
        palette,
    } = decoded;
    let (w, h) = (surface.width(), surface.height());
    if h == 0 || w < cells {
        return None;
    }

    let key = match transparency {
        Transparency::Alpha if has_alpha => return Some(surface),
        Transparency::Alpha => return split_mask(&surface, cells),
        Transparency::Mask(_) => {
            if let Some(mask) = mask.filter(|m| m.width() > 0 && m.height() > 0) {
                let cell = w / cells;
                for (y, row) in (0u32..).zip(surface.pixels_mut().chunks_exact_mut(w as usize)) {
                    for (x, pixel) in (0u32..).zip(row) {
                        let m = mask.pixel(x % cell % mask.width(), y % mask.height());
                        *pixel = with_alpha(*pixel, m & 0xff ^ 0xff);
                    }
                }
            }
            return Some(surface);
        }
        Transparency::TopLeft => Some(surface.pixel(0, 0)),
        Transparency::TopRight => Some(surface.pixel(w - 1, 0)),
        Transparency::Color(color) => Some(*color),
        Transparency::Palette(entry) => palette.get(*entry as usize).copied(),
        Transparency::Copy => None,
    };
    let key = key.map(|k| k & 0x00ff_ffff);
    for pixel in surface.pixels_mut() {
        let transparent = key == Some(*pixel & 0x00ff_ffff);
        *pixel = with_alpha(*pixel, if transparent { 0 } else { 0xff });
    }
    Some(surface)
}

/// The right half of each cell is a mask for the left half: white is transparent.
fn split_mask(image: &Surface, cells: u32) -> Option<Surface> {
    let cell = image.width() / cells;
    let half = cell / 2;
    if half == 0 {
        return None;
    }
    let mut pixels = Vec::with_capacity((half * cells) as usize * image.height() as usize);
    for y in 0..image.height() {
        for c in 0..cells {
            for x in c * cell..c * cell + half {
                let alpha = image.pixel(x + half, y) & 0xff ^ 0xff;
                pixels.push(with_alpha(image.pixel(x, y), alpha));
            }
        }
    }
    Surface::from_pixels(half * cells, image.height(), pixels)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Random;

    const RED: u32 = 0xffff_0000;
    const BLUE: u32 = 0xff00_00ff;
    const WHITE: u32 = 0xffff_ffff;
    const BLACK: u32 = 0xff00_0000;

    fn decoded(width: u32, pixels: &[u32]) -> DecodedImage {
        let height = pixels.len() as u32 / width;
        DecodedImage {
            surface: Surface::from_pixels(width, height, pixels.to_vec()).unwrap(),
            has_alpha: false,
            palette: Vec::new(),
        }
    }

    fn cells(n: usize) -> Animation {
        Animation {
            durations: vec![0; n],
            loop_mode: LoopMode::Manual,
        }
    }

    fn sprite(width: u32, pixels: &[u32], transparency: Transparency) -> Sprite {
        Sprite::new(decoded(width, pixels), &transparency, None, cells(1), 0).unwrap()
    }

    fn drawn(sprite: &Sprite, w: u32, h: u32) -> Vec<u32> {
        let mut target = Surface::new(w, h, BLACK);
        let all = target.rect();
        sprite.draw(&mut target, all);
        target.pixels().to_vec()
    }

    #[test]
    fn colour_keys() {
        let pixels = [RED, WHITE, BLUE];
        for (transparency, want) in [
            (Transparency::TopLeft, [BLACK, WHITE, BLUE]),
            (Transparency::TopRight, [RED, WHITE, BLACK]),
            (Transparency::Color(WHITE), [RED, BLACK, BLUE]),
            (Transparency::Copy, pixels),
            (Transparency::Palette(7), pixels),
        ] {
            assert_eq!(drawn(&sprite(3, &pixels, transparency), 3, 1), want);
        }
        let mut image = decoded(3, &pixels);
        image.palette = vec![WHITE, BLUE];
        let s = Sprite::new(image, &Transparency::Palette(1), None, cells(1), 0).unwrap();
        assert_eq!(drawn(&s, 3, 1), [RED, WHITE, BLACK]);
    }

    #[test]
    fn mask_in_right_half_of_each_cell() {
        // Two cells of two colour and two mask pixels, plus one stray column.
        let row = [RED, RED, BLACK, WHITE, BLUE, BLUE, WHITE, BLACK, RED];
        let mut s = Sprite::new(decoded(9, &row), &Transparency::Alpha, None, cells(2), 0).unwrap();
        assert_eq!((s.width(), s.cells()), (2, 2));
        assert_eq!(drawn(&s, 2, 1), [RED, BLACK]);
        s.set_cell(9);
        assert_eq!(drawn(&s, 2, 1), [BLACK, BLUE]);
        assert_eq!((s.alpha_at(0, 0), s.alpha_at(1, 0)), (0, 255));
        assert_eq!((s.alpha_at(2, 0), s.alpha_at(-1, 0)), (0, 0));

        let mut own = decoded(2, &[0x00ff_0000, BLUE]);
        own.has_alpha = true;
        let s = Sprite::new(own, &Transparency::Alpha, None, cells(1), 0).unwrap();
        assert_eq!(drawn(&s, 2, 1), [BLACK, BLUE]);
    }

    #[test]
    fn separate_mask_is_tiled_per_cell() {
        let mask = Surface::from_pixels(2, 1, vec![BLACK, WHITE]).unwrap();
        let s = Sprite::new(
            decoded(6, &[RED; 6]),
            &Transparency::Mask(None),
            Some(&mask),
            cells(2),
            0,
        )
        .unwrap();
        assert_eq!(drawn(&s, 3, 1), [RED, BLACK, RED]);
    }

    #[test]
    fn too_narrow_for_its_cells() {
        let image = decoded(2, &[RED; 2]);
        assert!(Sprite::new(image.clone(), &Transparency::Copy, None, cells(3), 0).is_none());
        assert!(Sprite::new(image, &Transparency::Alpha, None, cells(2), 0).is_none());
    }

    #[test]
    fn clipping_and_opacity() {
        let mut s = sprite(2, &[RED, BLUE, BLUE, RED], Transparency::Copy);
        (s.x, s.y) = (-1, 1);
        assert_eq!(drawn(&s, 2, 2), [BLACK, BLACK, BLUE, BLACK]);
        s.opacity = 127;
        assert_eq!(drawn(&s, 2, 2)[2], 0xff00_007f);
        (s.x, s.y) = (i32::MIN, i32::MAX);
        assert_eq!(drawn(&s, 2, 2), [BLACK; 4]);
    }

    #[test]
    fn rectangles() {
        let s = Sprite::rectangle(b">3,1,#ff0000#0000ff", cells(1), 0).unwrap();
        assert_eq!(drawn(&s, 3, 1), [RED, BLUE, BLUE]);
        assert!(Sprite::rectangle(b">0,5,#ff0000", cells(1), 0).is_none());
        assert!(Sprite::rectangle(b">300000,5,#ff0000", cells(1), 0).is_none());
    }

    #[test]
    fn affine_identity_and_quarter_turn() {
        let pixels: Vec<u32> = (0..16).map(|i| BLACK | (i * 10 + 1)).collect();
        let mut s = sprite(4, &pixels, Transparency::Copy);
        let affine = Affine {
            scale_x: 100,
            scale_y: 100,
            rotation: 0,
            blend: BlendMode::Normal,
        };
        s.affine = Some(affine);
        (s.x, s.y) = (2, 2);
        assert_eq!(drawn(&s, 4, 4), pixels);

        for scale_x in [0, 1, -100, 250, i32::MIN, i32::MAX] {
            for rotation in [0, 1, 90, -45, i32::MIN, i32::MAX] {
                for x in [2, i32::MIN, i32::MAX] {
                    s.affine = Some(Affine {
                        scale_x,
                        rotation,
                        ..affine
                    });
                    s.x = x;
                    drawn(&s, 8, 8);
                }
            }
        }
    }

    fn animated(durations: &[u32], loop_mode: LoopMode) -> Sprite {
        let animation = Animation {
            durations: durations.to_vec(),
            loop_mode,
        };
        let image = decoded(durations.len() as u32, &vec![RED; durations.len()]);
        Sprite::new(image, &Transparency::Copy, None, animation, 0).unwrap()
    }

    fn cells_over_time(durations: &[u32], loop_mode: LoopMode, times: &[u64]) -> Vec<u32> {
        let mut s = animated(durations, loop_mode);
        let mut at = |&t| {
            s.advance(t);
            s.cell()
        };
        times.iter().map(&mut at).collect()
    }

    #[test]
    fn animation_modes() {
        let times: Vec<u64> = (0..7).map(|t| t * 10).collect();
        for (mode, want) in [
            (LoopMode::Restart, [0, 1, 2, 0, 1, 2, 0]),
            (LoopMode::StopAtEnd, [0, 1, 2, 2, 2, 2, 2]),
            (LoopMode::PingPong, [0, 1, 2, 1, 0, 1, 2]),
            (LoopMode::Manual, [0; 7]),
        ] {
            assert_eq!(cells_over_time(&[10; 3], mode, &times), want, "{mode:?}");
        }
        let one = cells_over_time(&[10], LoopMode::PingPong, &times);
        assert_eq!(one, [0; 7]);
    }

    #[test]
    fn long_pauses_land_on_the_same_cell() {
        for mode in [LoopMode::Restart, LoopMode::PingPong, LoopMode::StopAtEnd] {
            let mut stepped = animated(&[7, 3, 5, 11], mode);
            for t in 0..5000 {
                stepped.advance(t);
            }
            let mut jumped = animated(&[7, 3, 5, 11], mode);
            jumped.advance(4999);
            assert_eq!(jumped.cell(), stepped.cell(), "{mode:?}");
            assert_eq!(jumped.next_change(), stepped.next_change(), "{mode:?}");
            jumped.advance(u64::from(u32::MAX) * 1000);
        }
    }

    /// The plain form of [`Sprite::draw`], to compare with.
    fn draw_slowly(sprite: &Sprite, target: &mut Surface, clip: Rect) {
        let Some(pixels) = clip
            .intersect(target.rect())
            .and_then(|clip| sprite.pixels(clip))
        else {
            return;
        };
        let mut put = |x: i32, y: i32, source_x: u32, source_y: u32| {
            let at = y as usize * target.width() as usize + x as usize;
            let d = &mut target.pixels_mut()[at];
            let s = sprite.image.pixel(source_x, source_y);
            *d = match pixels.blend {
                SpriteBlend::Premultiplied => blend_premultiplied(*d, s),
                SpriteBlend::Mode(mode) => mode.blend(*d, s, pixels.opacity),
            };
        };
        match &pixels.place {
            Place::Straight { area, source } => {
                for row in 0..area.h {
                    for column in 0..area.w {
                        let (sx, sy) = (source[0] + column, source[1] + row);
                        put(area.x + column, area.y + row, sx as u32, sy as u32);
                    }
                }
            }
            Place::Affine(area) => {
                let inverse = area.inverse;
                let [w, h] = area.cell.map(i64::from);
                for (y, &[left, right]) in (area.top..).zip(&area.rows) {
                    let dy = i64::from(y) - i64::from(sprite.y);
                    let row_x = ((inverse[0][1] * dy) >> 9) + w;
                    let row_y = ((inverse[1][1] * dy) >> 9) + h;
                    for column in left..right {
                        let x = i64::from(column) - i64::from(sprite.x);
                        let source_x = (((inverse[0][0] * x) >> 9) + row_x) >> 1;
                        let source_y = (((inverse[1][0] * x) >> 9) + row_y) >> 1;
                        if (0..w).contains(&source_x) && (0..h).contains(&source_y) {
                            let source_x = source_x as u32 + area.cell_start;
                            put(column, y, source_x, source_y as u32);
                        }
                    }
                }
            }
        }
    }

    fn random_sprite(random: &mut Random, width: u32, height: u32, screen: [u32; 2]) -> Sprite {
        let count = 1 + random.below(3);
        let image = random.surface(width, height);
        let premultiplied = random.below(4) == 0;
        let mut s = Sprite::from_surface(image, premultiplied, cells(count as usize), 0);
        s.set_cell(random.below(3) as i32);
        s.opacity = random.pick(&[0, 1, 127, 254, 255, 255]);
        let mut place = |side: u32| match random.below(16) {
            0 => i32::MIN + random.below(3) as i32,
            1 => i32::MAX - random.below(3) as i32,
            2 => random.pick(&[-1_000_000, -5000, 5000, 1_000_000]),
            _ => random.below(2 * side + 9) as i32 - side as i32 / 2 - 4,
        };
        (s.x, s.y) = (place(screen[0]), place(screen[1]));
        if random.below(2) == 0 {
            let mut scale = || match random.below(4) {
                0 => random.pick(&[i32::MIN, -100_000, -1, 0, 1, 2, 100_000, i32::MAX]),
                1 => 100,
                _ => random.below(601) as i32 - 300,
            };
            let (scale_x, scale_y) = (scale(), scale());
            s.affine = Some(Affine {
                scale_x,
                scale_y,
                rotation: match random.below(3) {
                    0 => random.pick(&[i32::MIN, -90, 0, 90, 180, 270, i32::MAX]),
                    _ => random.next() as i32 % 720,
                },
                blend: random.pick(&[BlendMode::Normal, BlendMode::Add, BlendMode::Subtract]),
            });
        }
        s
    }

    fn compare(random: &mut Random, sprite: &Sprite, width: u32, height: u32, clip: Rect) {
        let screen = random.surface(width, height);
        let (mut got, mut want) = (screen.clone(), screen);
        sprite.draw(&mut got, clip);
        draw_slowly(sprite, &mut want, clip);
        let affine = sprite.affine;
        let at = (sprite.x, sprite.y);
        assert!(got == want, "{at:?} {affine:?} {width}x{height} {clip:?}");
    }

    #[test]
    fn drawing_is_the_same_as_the_plain_form() {
        let mut random = Random(3);
        for _ in 0..4000 {
            let (w, h) = (random.side(), random.side());
            let size = [random.side(), random.side().max(1)];
            let sprite = random_sprite(&mut random, size[0].max(3), size[1], [w, h]);
            let clip = match random.below(2) {
                0 => Rect::new(0, 0, w as i32, h as i32),
                _ => random.rect(w, h),
            };
            compare(&mut random, &sprite, w, h, clip);
        }
        // Large enough for several threads.
        for _ in 0..12 {
            let mut sprite = random_sprite(&mut random, 620, 590, [600, 560]);
            (sprite.x, sprite.y) = (300, 280);
            if let Some(affine) = &mut sprite.affine {
                (affine.scale_x, affine.scale_y) = (130, -120);
            }
            (sprite.opacity, sprite.cell) = (255, 0);
            compare(&mut random, &sprite, 640, 600, Rect::new(1, 2, 635, 590));
        }
    }

    #[test]
    fn ranges_of_a_line() {
        for a in -7..=7 {
            for low in -20..20 {
                for high in -20..20 {
                    let (first, end) = within(a, low, high);
                    for x in -50..50 {
                        let want = (low..high).contains(&(a * x));
                        assert_eq!((first..end).contains(&x), want, "{a} {x} {low} {high}");
                    }
                }
            }
        }
    }
}
