// SPDX-License-Identifier: GPL-2.0-or-later

use nscript_render::{Rect, Surface};

use crate::{Gpu, GpuCanvas, GpuError};

/// The matching format for pixels stored as `0xAARRGGBB`.
const PICTURE_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Bgra8Unorm;

/// The contents of a window.
pub struct Screen {
    gpu: Gpu,
    window: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    scaler: Scaler,
}

impl Screen {
    /// `window` is, for example, an `Arc<winit::window::Window>`. The size is in pixels.
    /// `software` is explained at [`Gpu::new`].
    ///
    /// Fails if there is no suitable graphics card. The window can then be used in another way.
    pub fn new<W>(window: W, width: u32, height: u32, software: bool) -> Result<Self, GpuError>
    where
        W: wgpu::wgt::WgpuHasDisplayHandle + wgpu::rwh::HasWindowHandle + Clone + 'static,
    {
        let display = Box::new(window.clone());
        let descriptor = wgpu::InstanceDescriptor::new_with_display_handle_from_env(display);
        let instance = wgpu::Instance::new(descriptor);
        let window = instance
            .create_surface(window)
            .map_err(|e| GpuError::Unavailable(e.to_string()))?;
        Self::from_surface(&instance, window, width, height, software)
    }

    /// As [`Screen::new`], for a surface that was made in another way.
    pub fn from_surface(
        instance: &wgpu::Instance,
        window: wgpu::Surface<'static>,
        width: u32,
        height: u32,
        software: bool,
    ) -> Result<Self, GpuError> {
        let gpu = Gpu::open(instance, Some(&window), software)?;
        let formats = window.get_capabilities(&gpu.0.adapter).formats;
        // Pictures are blended and shown as they are stored, without conversion.
        let format = formats.into_iter().find(|f| {
            use wgpu::TextureFormat::{Bgra8Unorm, Rgba8Unorm};
            matches!(f, Bgra8Unorm | Rgba8Unorm)
        });
        let config = window
            .get_default_config(&gpu.0.adapter, width.max(1), height.max(1))
            .zip(format)
            .map(|(config, format)| wgpu::SurfaceConfiguration {
                format,
                present_mode: wgpu::PresentMode::AutoVsync,
                ..config
            })
            .ok_or_else(|| GpuError::Unavailable("the window has no suitable format".into()))?;
        window.configure(&gpu.0.device, &config);
        let scaler = Scaler::new(&gpu, config.format);
        match gpu.failure() {
            Some(e) => Err(e),
            None => Ok(Self {
                gpu,
                window,
                config,
                scaler,
            }),
        }
    }

    /// The card that shows the window, for making canvases.
    pub fn gpu(&self) -> &Gpu {
        &self.gpu
    }

    /// Whether enlarged pictures are smooth, as they are at first, or show their pixels.
    pub fn set_smooth(&mut self, smooth: bool) {
        self.scaler.sampler = sampler(&self.gpu, smooth);
    }

    /// Follows a new window size in pixels. Sizes of 0 are ignored.
    pub fn resize(&mut self, width: u32, height: u32) {
        let max = self.gpu.0.device.limits().max_texture_dimension_2d;
        let (width, height) = (width.min(max), height.min(max));
        if width > 0 && height > 0 && (width, height) != (self.config.width, self.config.height) {
            (self.config.width, self.config.height) = (width, height);
            self.window.configure(&self.gpu.0.device, &self.config);
        }
    }

    /// Shows a canvas made with [`Screen::gpu`], scaled to `area` of the window, with black
    /// around it. Returns whether the window was drawn: if not, it is hidden or has just
    /// changed, and the next call may succeed.
    pub fn show(&mut self, canvas: &GpuCanvas, area: Rect) -> Result<bool, GpuError> {
        self.scaler.take_canvas(&self.gpu, canvas);
        self.present(area)
    }

    /// As [`Screen::show`], for a picture in memory.
    pub fn show_surface(&mut self, picture: &Surface, area: Rect) -> Result<bool, GpuError> {
        self.scaler.take_surface(&self.gpu, picture);
        self.present(area)
    }

    fn present(&mut self, area: Rect) -> Result<bool, GpuError> {
        use wgpu::CurrentSurfaceTexture::{
            Lost, Occluded, Outdated, Suboptimal, Success, Timeout, Validation,
        };
        let frame = match self.window.get_current_texture() {
            Success(frame) | Suboptimal(frame) => Some(frame),
            Timeout | Occluded => None,
            Outdated | Lost | Validation => {
                self.window.configure(&self.gpu.0.device, &self.config);
                None
            }
        };
        let drawn = frame.is_some();
        if let Some(frame) = frame {
            self.scaler.draw(&self.gpu, &frame.texture, area);
            self.gpu.0.queue.present(frame);
        }
        match self.gpu.failure() {
            Some(e) => Err(e),
            None => Ok(drawn),
        }
    }
}

/// Holds one picture and draws it at any size.
struct Scaler {
    pipeline: wgpu::RenderPipeline,
    sampler: wgpu::Sampler,
    place: wgpu::Buffer,
    picture: Option<wgpu::Texture>,
}

impl Scaler {
    fn new(gpu: &Gpu, format: wgpu::TextureFormat) -> Self {
        let device = &gpu.0.device;
        let module = device.create_shader_module(wgpu::include_wgsl!("show.wgsl"));
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("show"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: None,
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: None,
                compilation_options: Default::default(),
                targets: &[Some(format.into())],
            }),
            multiview_mask: None,
            cache: None,
        });
        let place = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("place"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self {
            pipeline,
            sampler: sampler(gpu, true),
            place,
            picture: None,
        }
    }

    fn picture(&mut self, gpu: &Gpu, width: u32, height: u32) -> &wgpu::Texture {
        let size = wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };
        self.picture.take_if(|p| p.size() != size);
        self.picture.get_or_insert_with(|| {
            gpu.0.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("picture"),
                size,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: PICTURE_FORMAT,
                usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
                texture_binding_view_dimension: None,
            })
        })
    }

    fn take_surface(&mut self, gpu: &Gpu, picture: &Surface) {
        let (width, height) = (picture.width(), picture.height());
        let texture = self.picture(gpu, width, height);
        let data = bytemuck::cast_slice(picture.pixels());
        gpu.0
            .queue
            .write_texture(texture.as_image_copy(), data, layout(width), texture.size());
    }

    fn take_canvas(&mut self, gpu: &Gpu, canvas: &GpuCanvas) {
        gpu.flush();
        let texture = self.picture(gpu, canvas.width(), canvas.height());
        let source = wgpu::TexelCopyBufferInfo {
            buffer: &canvas.buffer,
            layout: layout(canvas.stride),
        };
        let mut encoder = gpu.0.device.create_command_encoder(&Default::default());
        encoder.copy_buffer_to_texture(source, texture.as_image_copy(), texture.size());
        gpu.0.queue.submit([encoder.finish()]);
    }

    fn draw(&self, gpu: &Gpu, target: &wgpu::Texture, area: Rect) {
        let Some(picture) = &self.picture else {
            return;
        };
        let place = [area.x, area.y, area.w, area.h].map(|n| n as f32);
        let queue = &gpu.0.queue;
        queue.write_buffer(&self.place, 0, bytemuck::bytes_of(&place));
        let entry = |binding, resource| wgpu::BindGroupEntry { binding, resource };
        let view = picture.create_view(&Default::default());
        let bindings = gpu.0.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.pipeline.get_bind_group_layout(0),
            entries: &[
                entry(0, self.place.as_entire_binding()),
                entry(1, wgpu::BindingResource::TextureView(&view)),
                entry(2, wgpu::BindingResource::Sampler(&self.sampler)),
            ],
        });
        let mut encoder = gpu.0.device.create_command_encoder(&Default::default());
        {
            let target = target.create_view(&Default::default());
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: Default::default(),
                })],
                ..Default::default()
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &bindings, &[]);
            pass.draw(0..3, 0..1);
        }
        queue.submit([encoder.finish()]);
    }
}

fn sampler(gpu: &Gpu, smooth: bool) -> wgpu::Sampler {
    let filter = match smooth {
        true => wgpu::FilterMode::Linear,
        false => wgpu::FilterMode::Nearest,
    };
    gpu.0.device.create_sampler(&wgpu::SamplerDescriptor {
        mag_filter: filter,
        min_filter: wgpu::FilterMode::Linear,
        ..Default::default()
    })
}

fn layout(stride: u32) -> wgpu::TexelCopyBufferLayout {
    wgpu::TexelCopyBufferLayout {
        offset: 0,
        bytes_per_row: Some(stride * 4),
        rows_per_image: None,
    }
}

#[cfg(test)]
mod tests {
    use nscript_render::{Canvas, rgb};

    use super::*;

    /// What a window of the given size would show.
    fn shown(gpu: &Gpu, scaler: &Scaler, width: u32, height: u32, area: Rect) -> Surface {
        let device = &gpu.0.device;
        let target = device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: PICTURE_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        scaler.draw(gpu, &target, area);
        let mut canvas = GpuCanvas::new(gpu, width, height, 0);
        canvas.buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: canvas.buffer.size(),
            usage: wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut encoder = device.create_command_encoder(&Default::default());
        let to = wgpu::TexelCopyBufferInfo {
            buffer: &canvas.buffer,
            layout: layout(canvas.stride),
        };
        encoder.copy_texture_to_buffer(target.as_image_copy(), to, target.size());
        gpu.0.queue.submit([encoder.finish()]);
        canvas.read()
    }

    #[test]
    fn scaling() {
        let gpu = match Gpu::new(true) {
            Err(GpuError::Unavailable(e)) => return eprintln!("skipped: {e}"),
            gpu => gpu.unwrap(),
        };
        let mut scaler = Scaler::new(&gpu, PICTURE_FORMAT);
        let pixels = (0..50 * 30).map(|i| rgb(i as u8, (i / 7) as u8, (i / 50) as u8));
        let picture = Surface::from_pixels(50, 30, pixels.collect()).unwrap();

        // At its own size, the picture is not changed.
        let mut want = Surface::new(60, 40, rgb(0, 0, 0));
        want.copy_from(&picture, picture.rect(), 4, 6, want.rect());
        let place = Rect::new(4, 6, 50, 30);
        scaler.take_surface(&gpu, &picture);
        assert!(shown(&gpu, &scaler, 60, 40, place) == want);
        scaler.take_canvas(&gpu, &GpuCanvas::from_surface(&gpu, &picture));
        assert!(shown(&gpu, &scaler, 60, 40, place) == want);

        // Enlarged: two halves with a soft edge between them.
        let mut halves = Surface::new(8, 2, rgb(200, 0, 40));
        halves.fill(Rect::new(4, 0, 4, 2), rgb(0, 100, 40));
        scaler.take_surface(&gpu, &halves);
        let large = shown(&gpu, &scaler, 80, 30, Rect::new(0, 5, 80, 20));
        assert_eq!(large.pixel(79, 4), rgb(0, 0, 0));
        assert_eq!(large.pixel(0, 5), rgb(200, 0, 40));
        assert_eq!(large.pixel(79, 24), rgb(0, 100, 40));
        assert_eq!(large.pixel(79, 25), rgb(0, 0, 0));
        let [_, r, g, b] = large.pixel(40, 12).to_be_bytes();
        assert!((90..=100).contains(&r) && (50..=55).contains(&g) && b == 40);

        // Shrunk: every column counts, so fine stripes become grey.
        let mut stripes = Surface::new(240, 8, rgb(0, 0, 0));
        for x in (0..240).step_by(4) {
            stripes.fill(Rect::new(x, 0, 1, 8), rgb(200, 200, 200));
        }
        scaler.take_surface(&gpu, &stripes);
        let small = shown(&gpu, &scaler, 60, 2, Rect::new(0, 0, 60, 2));
        for p in small.pixels() {
            assert!((48..=52).contains(&(p & 0xff)), "{p:08x}");
        }
        assert_eq!(gpu.failure(), None);
    }
}
