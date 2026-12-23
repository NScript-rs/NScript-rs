// SPDX-License-Identifier: GPL-2.0-or-later

use nscript_render::{
    AffineArea, BlendMode, Canvas, Filter, Pixels, Place, Rect, Sprite, SpriteBlend, Surface,
    Weight, rgb,
};

use crate::{
    Gpu,
    gpu::{Op, Shader, Sources},
};

/// Rows start at multiples of this, so that a canvas can be copied to a texture.
const ROW_ALIGNMENT: u32 = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT / 4;

/// A picture on the graphics card.
#[derive(Debug)]
pub struct GpuCanvas {
    pub(crate) gpu: Gpu,
    pub(crate) buffer: wgpu::Buffer,
    width: u32,
    height: u32,
    pub(crate) stride: u32,
}

impl GpuCanvas {
    /// # Panics
    /// If a side is 0.
    pub fn new(gpu: &Gpu, width: u32, height: u32, fill: u32) -> Self {
        let mut canvas = Self::empty(gpu, width, height);
        canvas.fill(canvas.rect(), fill);
        canvas
    }

    pub fn from_surface(gpu: &Gpu, surface: &Surface) -> Self {
        let mut canvas = Self::empty(gpu, surface.width(), surface.height());
        let all = canvas.rect();
        canvas.put(surface, all, 0, 0, all);
        canvas
    }

    fn empty(gpu: &Gpu, width: u32, height: u32) -> Self {
        assert!(width > 0 && height > 0, "empty canvas");
        let stride = width.next_multiple_of(ROW_ALIGNMENT);
        let buffer = gpu.0.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("canvas"),
            size: u64::from(stride) * u64::from(height) * 4,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        Self {
            gpu: gpu.clone(),
            buffer,
            width,
            height,
            stride,
        }
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    fn op(&self, area: Rect) -> Op {
        Op {
            area: [area.x, area.y, area.w, area.h],
            stride: self.stride as i32,
            ..Op::default()
        }
    }

    fn push(&self, shader: Shader, op: Op, sources: Sources<'_>) {
        self.gpu.push(shader, op, &self.buffer, sources);
    }

    /// Copies from a buffer with a picture whose size is `size`.
    #[expect(clippy::too_many_arguments)]
    fn copy_buffer(
        &self,
        source: &wgpu::Buffer,
        size: Rect,
        stride: u32,
        area: Rect,
        x: i32,
        y: i32,
        clip: Rect,
    ) {
        let Some((to, source_start)) = clip_copy(size, area, x, y, clip, self.rect()) else {
            return;
        };
        let op = Op {
            source_start,
            source_stride: stride as i32,
            ..self.op(to)
        };
        let sources = Sources {
            source: Some(source),
            ..Sources::default()
        };
        self.push(Shader::Copy, op, sources);
    }

    /// Draws in memory what the card cannot draw, such as a picture that is too large for it.
    fn in_memory(&mut self, draw: impl FnOnce(&mut Surface)) {
        let mut surface = self.read();
        draw(&mut surface);
        *self = Self::from_surface(&self.gpu, &surface);
    }

    fn draw_pixels(&self, pixels: &Pixels<'_>) -> Option<()> {
        let image = self.gpu.image(pixels.image)?;
        let mode = match pixels.blend {
            SpriteBlend::Mode(BlendMode::Normal) => 0,
            SpriteBlend::Mode(BlendMode::Add) => 1,
            SpriteBlend::Mode(BlendMode::Subtract) => 2,
            SpriteBlend::Premultiplied => 3,
        };
        let op = Op {
            source_stride: pixels.image.width() as i32,
            mode,
            weight: pixels.opacity,
            ..Op::default()
        };
        let sources = Sources {
            source: Some(&image),
            ..Sources::default()
        };
        match &pixels.place {
            Place::Straight { area, source } => {
                let op = Op {
                    source_start: *source,
                    area: [area.x, area.y, area.w, area.h],
                    stride: self.stride as i32,
                    ..op
                };
                self.push(Shader::Sprite, op, sources);
            }
            Place::Affine(area) => {
                let place = affine_columns(area);
                let op = Op {
                    inverse: affine_inverse(area, place)?,
                    center: area.center,
                    cell: area.cell.map(|n| n as i32),
                    cell_start: area.cell_start as i32,
                    area: [place.x, place.y, place.w, place.h],
                    stride: self.stride as i32,
                    ..op
                };
                let rows = self.gpu.buffer(bytemuck::cast_slice(&area.rows));
                let sources = Sources {
                    rows: Some(&rows),
                    ..sources
                };
                self.push(Shader::AffineSprite, op, sources);
            }
        }
        Some(())
    }
}

/// The part of the canvas that changes, and the place in the source of its first pixel.
fn clip_copy(
    source: Rect,
    area: Rect,
    x: i32,
    y: i32,
    clip: Rect,
    canvas: Rect,
) -> Option<(Rect, [i32; 2])> {
    let from = area.intersect(source)?;
    let x = x.saturating_add(from.x - area.x);
    let y = y.saturating_add(from.y - area.y);
    let to = Rect::new(x, y, from.w, from.h)
        .intersect(clip)?
        .intersect(canvas)?;
    Some((to, [from.x + to.x - x, from.y + to.y - y]))
}

/// The smallest rectangle around all rows.
fn affine_columns(area: &AffineArea) -> Rect {
    let used = || area.rows.iter().filter(|[left, right]| left < right);
    let left = used().map(|r| r[0]).min().unwrap_or(0);
    let right = used().map(|r| r[1]).max().unwrap_or(0);
    Rect::new(left, area.top, right - left, area.rows.len() as i32)
}

/// The matrix in the 32 bits that shaders have, or `None` if a product would not fit. That
/// takes an extreme shape, such as a sprite squeezed to 1% and stretched to 100,000%.
fn affine_inverse(area: &AffineArea, place: Rect) -> Option<[i32; 4]> {
    let farthest = |start: i32, size: i32, center: i32| {
        let start = i64::from(start) - i64::from(center);
        start.abs().max((start + i64::from(size)).abs())
    };
    let dx = farthest(place.x, place.w, area.center[0]);
    let dy = farthest(place.y, place.h, area.center[1]);
    let [[xx, xy], [yx, yy]] = area.inverse;
    let fits = |factor: i64, distance: i64| {
        // Two products and a size are added after losing 9 bits.
        i32::try_from(distance).is_ok() && factor.saturating_mul(distance).abs() < 1 << 31
    };
    let all = fits(xx, dx) && fits(yx, dx) && fits(xy, dy) && fits(yy, dy);
    all.then_some([xx, xy, yx, yy].map(|n| n as i32))
}

/// A separate canvas with the same contents.
impl Clone for GpuCanvas {
    fn clone(&self) -> Self {
        let mut copy = Self::empty(&self.gpu, self.width, self.height);
        let all = self.rect();
        copy.copy_from(self, all, 0, 0, all);
        copy
    }
}

impl Canvas for GpuCanvas {
    fn rect(&self) -> Rect {
        Rect::new(0, 0, self.width as i32, self.height as i32)
    }

    fn fill(&mut self, area: Rect, color: u32) {
        if let Some(area) = area.intersect(self.rect()) {
            let op = Op {
                color,
                ..self.op(area)
            };
            self.push(Shader::Fill, op, Sources::default());
        }
    }

    fn copy_from(&mut self, src: &Self, area: Rect, x: i32, y: i32, clip: Rect) {
        self.copy_buffer(&src.buffer, src.rect(), src.stride, area, x, y, clip);
    }

    fn put(&mut self, src: &Surface, area: Rect, x: i32, y: i32, clip: Rect) {
        if src.pixels().is_empty() {
            return;
        }
        match self.gpu.image(src) {
            Some(image) => self.copy_buffer(&image, src.rect(), src.width(), area, x, y, clip),
            // `from_surface` would end up here again if not even the canvas fitted.
            None if src.rect() == self.rect() => {}
            None => self.in_memory(|s| s.copy_from(src, area, x, y, clip)),
        }
    }

    fn draw_sprite(&mut self, sprite: &Sprite, clip: Rect) {
        let Some(clip) = clip.intersect(self.rect()) else {
            return;
        };
        if let Some(pixels) = sprite.pixels(clip)
            && self.draw_pixels(&pixels).is_none()
        {
            self.in_memory(|s| sprite.draw(s, clip));
        }
    }

    fn filter(&mut self, area: Rect, filter: Filter) {
        let Some(area) = area.intersect(self.rect()) else {
            return;
        };
        let (mode, [r, g, b]) = match filter {
            Filter::Invert => (0, [0; 3]),
            Filter::Monochrome(tint) => (1, tint),
            Filter::Shade(color) => (2, color),
        };
        let op = Op {
            mode,
            color: rgb(r, g, b),
            ..self.op(area)
        };
        self.push(Shader::ColorFilter, op, Sources::default());
    }

    fn mix(&mut self, from: &Self, to: &Self, area: Rect, weight: Weight<'_>) {
        let mut op = self.op(area);
        let mut image = None;
        match weight {
            Weight::Even(value) => op.weight = value.into(),
            Weight::Mask { mask, value, sharp } => {
                image = self.gpu.image(mask);
                if image.is_none() {
                    let (from, to) = (from.read(), to.read());
                    return self.in_memory(|s| s.mix(&from, &to, area, weight));
                }
                op.mode = if sharp { 2 } else { 1 };
                op.weight = value;
                op.cell = [mask.width() as i32, mask.height() as i32];
            }
        }
        let sources = Sources {
            source: Some(&from.buffer),
            second: Some(&to.buffer),
            mask: image.as_ref(),
            ..Sources::default()
        };
        self.push(Shader::MixPictures, op, sources);
    }

    fn mosaic(&mut self, picture: &Self, block: u32) {
        let op = Op {
            weight: block,
            ..self.op(self.rect())
        };
        let sources = Sources {
            source: Some(&picture.buffer),
            ..Sources::default()
        };
        self.push(Shader::Mosaic, op, sources);
    }

    /// Waits for the card. The result is black if the card has failed.
    fn read(&self) -> Surface {
        self.gpu.flush();
        let device = &self.gpu.0.device;
        let staging = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("read"),
            size: self.buffer.size(),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = device.create_command_encoder(&Default::default());
        encoder.copy_buffer_to_buffer(&self.buffer, 0, &staging, 0, self.buffer.size());
        self.gpu.0.queue.submit([encoder.finish()]);
        staging.map_async(wgpu::MapMode::Read, .., |_| {});
        let ready = device.poll(wgpu::PollType::wait_indefinitely()).is_ok();
        let pixels = ready.then(|| staging.get_mapped_range(..).ok()).flatten();
        let pixels = pixels.and_then(|data| {
            let rows = data.chunks_exact(self.stride as usize * 4);
            let pixels = rows
                .flat_map(|row| row[..self.width as usize * 4].chunks_exact(4))
                .map(bytemuck::pod_read_unaligned)
                .collect();
            Surface::from_pixels(self.width, self.height, pixels)
        });
        pixels.unwrap_or_else(|| Surface::new(self.width, self.height, rgb(0, 0, 0)))
    }
}
