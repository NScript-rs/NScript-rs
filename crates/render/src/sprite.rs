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

    /// `sp_rgb_gradation`: replaces the pixels of the colour `key`, from `upper` in the
    /// highest row that has one to `lower` in the lowest.
    pub fn fill_gradation(&mut self, key: [u8; 3], upper: [i32; 3], lower: [i32; 3], alpha: u8) {
        let width = self.image.width().max(1) as usize;
        let key = crate::rgb(key[0], key[1], key[2]) & 0xff_ffff;
        let is_key = |p: &u32| p & 0xff_ffff == key;
        let rows = || {
            self.image
                .pixels()
                .chunks_exact(width)
                .map(|row| row.iter().any(is_key))
        };
        let Some(first) = rows().position(|has| has) else {
            return;
        };
        let last = rows().rposition(|has| has).unwrap_or(first);
        let height = (last - first).max(1) as i64;
        let rows = self.image.pixels_mut().chunks_exact_mut(width);
        for (i, row) in rows.enumerate().take(last + 1).skip(first) {
            let channel = |n: usize| {
                let (from, to) = (i64::from(upper[n]), i64::from(lower[n]));
                ((to - from) * (i - first) as i64 / height + from) as u8
            };
            let color = u32::from_be_bytes([alpha, channel(0), channel(1), channel(2)]);
            row.iter_mut()
                .filter(|p| is_key(p))
                .for_each(|p| *p = color);
        }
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
            opacity: self.opacity.into(),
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
                if let Place::Straight { area, source } = place {
                    target.rows_mut(*area, |y, out| {
                        let line = self.image.span(source[0], source[1] + y - area.y, area.w);
                        blend_row(out, line, opacity);
                    });
                    return;
                }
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
        let Matrix { inverse, reach } = Matrix::new(affine, w, h)?;
        let [center_x, center_y] = [self.x, self.y].map(i64::from);
        // NScripter starts a little outside the rotated rectangle and adds up from there.
        // Where exactly was found by comparison; it only decides single pixels at the edges.
        let start = [-reach[0].floor() - 3.0, -reach[1].floor() - 4.0];
        let (left, top) = (start[0] as i64 + center_x, start[1] as i64 + center_y);
        let fixed = |n: f64| (n * FIXED_ONE) as i64;
        let steps = inverse.map(|row| row.map(fixed));
        let first = |axis: usize, half: i64| {
            let [across, down] = inverse[axis];
            let relative = fixed(across * start[0] + down * start[1]);
            relative + (half << FIXED_BITS) - steps[axis][0] * left
        };
        // The place in the cell for column 0 of the row `top`.
        let base = [first(0, w / 2), first(1, h / 2)];

        let bottom = center_y + reach[1].ceil() as i64 + 3;
        let min_y = top.max(clip.y.into());
        let max_y = bottom.min(i64::from(clip.y + clip.h) - 1);
        if min_y > max_y {
            return None;
        }
        let origin = [0, 1].map(|axis| base[axis] + steps[axis][1] * (min_y - top));
        let row = |y: i64| {
            let inside = |axis: usize, size: i64| {
                let at = origin[axis] + steps[axis][1] * (y - min_y);
                within(steps[axis][0], -at, (size << FIXED_BITS) - at)
            };
            let (across, down) = (inside(0, w), inside(1, h));
            let from = across.0.max(down.0).max(clip.x.into());
            let to = across.1.min(down.1).min(i64::from(clip.x + clip.w));
            if from < to {
                [from as i32, to as i32]
            } else {
                [0, 0]
            }
        };
        Some(AffineArea {
            top: min_y as i32,
            rows: (min_y..=max_y).map(row).collect(),
            steps,
            origin,
            cell_start: self.cell_start() as u32,
        })
    }

    fn draw_affine(
        &self,
        target: &mut Surface,
        area: &AffineArea,
        blend: impl Fn(u32, u32) -> u32 + Sync,
    ) {
        let (image, stride) = (self.image.pixels(), self.image.width() as usize);
        let stride_out = target.width() as usize;
        let start = area.top as usize * stride_out;
        let rows = &mut target.pixels_mut()[start..][..area.rows.len() * stride_out];
        let work = area.rows.iter().map(|[l, r]| (r - l) as usize).sum();
        in_bands(rows, stride_out, work, |first, band| {
            let lines = band.chunks_exact_mut(stride_out);
            let bounds = &area.rows[first..];
            for ((y, out), &[left, right]) in (first..).zip(lines).zip(bounds) {
                let [mut x, mut y] = area.place(left, y as i32);
                for d in &mut out[left as usize..right as usize] {
                    let column = (x >> FIXED_BITS) as usize + area.cell_start as usize;
                    *d = blend(*d, image[(y >> FIXED_BITS) as usize * stride + column]);
                    x += area.steps[0][0];
                    y += area.steps[1][0];
                }
            }
        });
    }
}

/// Draws a row. Most of a picture is solid or empty, so eight pixels are looked at together.
fn blend_row(out: &mut [u32], line: &[u32], opacity: u32) {
    let (out, out_rest) = out.as_chunks_mut::<8>();
    let (line, line_rest) = line.as_chunks::<8>();
    let mix = |out: &mut [u32], line: &[u32]| {
        for (d, &s) in out.iter_mut().zip(line) {
            *d = BlendMode::Normal.blend(*d, s, opacity);
        }
    };
    for (out, line) in out.iter_mut().zip(line) {
        if opacity == 255 && line.iter().fold(!0, |all, s| all & s) >= 0xff00_0000 {
            *out = *line;
        } else if line.iter().fold(0, |any, s| any | s) >= 0x0100_0000 {
            mix(out, line);
        } else {
            out.iter_mut().for_each(|d| *d |= 0xff00_0000);
        }
    }
    mix(out_rest, line_rest);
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
    /// From 0 to 255.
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

/// A scaled or rotated cell. The numbers have [`AffineArea::FRACTION_BITS`] bits after the
/// point.
#[derive(Debug, Clone)]
pub struct AffineArea {
    pub top: i32,
    /// For each row from `top` on, the first column and the one after the last. All pixels
    /// between them show a place inside the cell.
    pub rows: Vec<[i32; 2]>,
    /// How far x and y in the cell move for one pixel to the right and for one down.
    pub steps: [[i64; 2]; 2],
    /// The place in the cell for column 0 of the row `top`.
    pub origin: [i64; 2],
    /// The column of the image where the cell starts.
    pub cell_start: u32,
}

const FIXED_BITS: u32 = AffineArea::FRACTION_BITS;
const FIXED_ONE: f64 = (1 << FIXED_BITS) as f64;

impl AffineArea {
    pub const FRACTION_BITS: u32 = 16;

    /// The place in the cell for a column of the screen and a row counted from `top`.
    pub fn place(&self, column: i32, row: i32) -> [i64; 2] {
        let [x, y] = [column, row].map(i64::from);
        [0, 1].map(|axis| {
            let [across, down] = self.steps[axis];
            self.origin[axis] + across * x + down * y
        })
    }
}

struct Matrix {
    /// From a distance on the screen to one in the cell.
    inverse: [[f64; 2]; 2],
    /// How far the rotated cell reaches from its centre, across and down.
    reach: [f64; 2],
}

impl Matrix {
    fn new(affine: Affine, w: i64, h: i64) -> Option<Self> {
        let limit = |scale: i32| f64::from(scale.clamp(-100_000, 100_000)) / 100.0;
        let (sx, sy) = (limit(affine.scale_x), limit(affine.scale_y));
        let (width, height) = (w as f64 * sx.abs(), h as f64 * sy.abs());
        // NScripter shows nothing of a sprite that is less than a pixel wide or high.
        if width < 1.0 || height < 1.0 {
            return None;
        }
        // Slightly less than pi. NScripter treats quarter turns as if they fell just short.
        const NEARLY_PI: f64 = std::f64::consts::PI - 3.2e-15;
        let angle = f64::from(affine.rotation % 360) * NEARLY_PI / 180.0;
        let (sin, cos) = angle.sin_cos();
        let reach = |a: f64, b: f64| (a.abs() * width + b.abs() * height) / 2.0;
        Some(Self {
            inverse: [[cos / sx, -sin / sx], [sin / sy, cos / sy]],
            reach: [reach(cos, sin), reach(sin, cos)],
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
                for (row, &[left, right]) in (0..).zip(&area.rows) {
                    for column in left..right {
                        let [x, y] = area.place(column, row).map(|n| (n >> FIXED_BITS) as u32);
                        assert!(x < sprite.width() && y < sprite.height());
                        put(column, area.top + row, x + area.cell_start, y);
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
