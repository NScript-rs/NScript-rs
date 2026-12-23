// SPDX-License-Identifier: GPL-2.0-or-later

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    fmt,
    rc::Rc,
    sync::{Arc, Mutex},
};

use bytemuck::{Pod, Zeroable};
use nscript_render::{Rect, Surface, SurfaceKey};
use wgpu::util::{BufferInitDescriptor, DeviceExt};

/// Commands collected before they are sent to the card.
const MAX_PENDING: usize = 256;
/// The strictest alignment that a card may ask for.
const OP_STRIDE: usize = 256;
/// Pictures kept on the card, in bytes, before unused ones are dropped.
const MAX_IMAGE_BYTES: u64 = 512 << 20;
const WORKGROUP: u32 = 8;

/// Why the graphics card cannot be used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GpuError {
    /// This computer has no suitable card or driver.
    Unavailable(String),
    /// The card or its driver reported an error.
    Failed(String),
}

impl fmt::Display for GpuError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let (Self::Unavailable(reason) | Self::Failed(reason)) = self;
        f.write_str(reason)
    }
}

impl std::error::Error for GpuError {}

/// A graphics card. Clones stand for the same one.
#[derive(Clone)]
pub struct Gpu(pub(crate) Rc<Inner>);

pub(crate) struct Inner {
    pub adapter: wgpu::Adapter,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    failure: Arc<Mutex<Option<String>>>,
    layout: wgpu::BindGroupLayout,
    pipelines: HashMap<Shader, wgpu::ComputePipeline>,
    ops: wgpu::Buffer,
    /// Bound where a command does not use a buffer.
    unused: wgpu::Buffer,
    max_image: u64,
    pending: RefCell<Vec<Pending>>,
    /// By picture, first column and width.
    images: RefCell<HashMap<(SurfaceKey, i32, i32), Image>>,
    /// Counts the times that commands were sent.
    round: Cell<u64>,
}

struct Image {
    buffer: wgpu::Buffer,
    last_used: u64,
}

struct Pending {
    shader: Shader,
    op: Op,
    bindings: wgpu::BindGroup,
}

/// The entry points of `draw.wgsl`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Shader {
    Fill,
    Copy,
    Sprite,
    AffineSprite,
    ColorFilter,
    MixPictures,
    Mosaic,
}

impl Shader {
    const ALL: [(Self, &str); 7] = [
        (Self::Fill, "fill"),
        (Self::Copy, "copy"),
        (Self::Sprite, "sprite"),
        (Self::AffineSprite, "affine_sprite"),
        (Self::ColorFilter, "color_filter"),
        (Self::MixPictures, "mix_pictures"),
        (Self::Mosaic, "mosaic"),
    ];
}

/// `Op` in `draw.wgsl`.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, Pod, Zeroable)]
pub(crate) struct Op {
    pub area: [i32; 4],
    pub source_start: [i32; 2],
    pub stride: i32,
    pub source_stride: i32,
    pub color: u32,
    pub mode: u32,
    pub weight: u32,
    pub _unused: u32,
    pub inverse: [i32; 4],
    pub center: [i32; 2],
    pub cell: [i32; 2],
}

/// What a command reads, apart from the canvas itself.
#[derive(Default)]
pub(crate) struct Sources<'a> {
    pub source: Option<&'a wgpu::Buffer>,
    pub second: Option<&'a wgpu::Buffer>,
    pub mask: Option<&'a wgpu::Buffer>,
    pub rows: Option<&'a wgpu::Buffer>,
}

impl Gpu {
    /// Opens a card without a window, for drawing only. `software` accepts a driver that
    /// computes on the processor, which is slower than a [`Surface`].
    pub fn new(software: bool) -> Result<Self, GpuError> {
        let descriptor = wgpu::InstanceDescriptor::new_without_display_handle_from_env();
        Self::open(&wgpu::Instance::new(descriptor), None, software)
    }

    pub(crate) fn open(
        instance: &wgpu::Instance,
        window: Option<&wgpu::Surface<'_>>,
        software: bool,
    ) -> Result<Self, GpuError> {
        let options = wgpu::RequestAdapterOptions {
            compatible_surface: window,
            ..Default::default()
        };
        let adapter = pollster::block_on(instance.request_adapter(&options))
            .map_err(|e| GpuError::Unavailable(e.to_string()))?;
        let info = adapter.get_info();
        if info.device_type == wgpu::DeviceType::Cpu && !software {
            return Err(GpuError::Unavailable(format!(
                "{} is not a graphics card",
                info.name
            )));
        }
        let flags = adapter.get_downlevel_capabilities().flags;
        if !flags.contains(wgpu::DownlevelFlags::COMPUTE_SHADERS) {
            return Err(GpuError::Unavailable(format!(
                "{} has no compute shaders",
                info.name
            )));
        }
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            required_limits: adapter.limits(),
            ..Default::default()
        }))
        .map_err(|e| GpuError::Unavailable(e.to_string()))?;

        let failure = Arc::new(Mutex::new(None));
        let report = |failure: &Mutex<Option<String>>, message| {
            // The first error is the cause of the others.
            if let Ok(mut failure) = failure.lock() {
                failure.get_or_insert(message);
            }
        };
        let shared = Arc::clone(&failure);
        device.on_uncaptured_error(Arc::new(move |e: wgpu::Error| {
            report(&shared, e.to_string());
        }));
        let shared = Arc::clone(&failure);
        device.set_device_lost_callback(move |_, message| report(&shared, message));

        let storage = |binding, read_only| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Storage { read_only },
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let op = wgpu::BindGroupLayoutEntry {
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: true,
                min_binding_size: wgpu::BufferSize::new(size_of::<Op>() as u64),
            },
            ..storage(0, true)
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[
                op,
                storage(1, false),
                storage(2, true),
                storage(3, true),
                storage(4, true),
                storage(5, true),
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let module = device.create_shader_module(wgpu::include_wgsl!("draw.wgsl"));
        let pipelines = Shader::ALL
            .map(|(shader, name)| {
                let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                    label: Some(name),
                    layout: Some(&pipeline_layout),
                    module: &module,
                    entry_point: Some(name),
                    compilation_options: Default::default(),
                    cache: None,
                });
                (shader, pipeline)
            })
            .into();
        let ops = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("commands"),
            size: (MAX_PENDING * OP_STRIDE) as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let unused = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("unused"),
            size: 16,
            usage: wgpu::BufferUsages::STORAGE,
            mapped_at_creation: false,
        });
        let limits = device.limits();
        let gpu = Self(Rc::new(Inner {
            adapter,
            device,
            queue,
            failure,
            layout,
            pipelines,
            ops,
            unused,
            max_image: limits
                .max_storage_buffer_binding_size
                .min(limits.max_buffer_size),
            pending: RefCell::default(),
            images: RefCell::default(),
            round: Cell::new(0),
        }));
        match gpu.failure() {
            Some(e) => Err(e),
            None => Ok(gpu),
        }
    }

    /// The name of the card and of the system it is used through.
    pub fn name(&self) -> String {
        let info = self.0.adapter.get_info();
        format!("{} ({})", info.name, info.backend)
    }

    /// What went wrong, if the card has stopped working. Nothing drawn since then can be
    /// relied on, and the picture has to be drawn again in another way.
    pub fn failure(&self) -> Option<GpuError> {
        let failure = self.0.failure.lock().ok()?;
        failure.clone().map(GpuError::Failed)
    }

    /// Waits until everything drawn so far is finished. Only measurements need this.
    pub fn wait(&self) {
        self.flush();
        // An error here is reported by `failure`.
        let _ = self.0.device.poll(wgpu::PollType::wait_indefinitely());
    }

    pub(crate) fn buffer(&self, data: &[u8]) -> wgpu::Buffer {
        self.0.device.create_buffer_init(&BufferInitDescriptor {
            label: None,
            contents: data,
            usage: wgpu::BufferUsages::STORAGE,
        })
    }

    /// Some columns of a picture on the card, or `None` if they are too large. Animations are
    /// uploaded one cell at a time this way.
    pub(crate) fn image(&self, surface: &Surface, part: Rect) -> Option<wgpu::Buffer> {
        let part = part.intersect(surface.rect())?;
        let size = part.w as u64 * surface.height() as u64 * 4;
        if size > self.0.max_image {
            return None;
        }
        let mut images = self.0.images.borrow_mut();
        let image = images
            .entry((surface.key(), part.x, part.w))
            .or_insert_with(|| {
                let buffer = if part.w == surface.rect().w {
                    self.buffer(bytemuck::cast_slice(surface.pixels()))
                } else {
                    let rows = surface.pixels().chunks_exact(surface.width() as usize);
                    let cell = rows.flat_map(|row| &row[part.x as usize..][..part.w as usize]);
                    let cell: Vec<u32> = cell.copied().collect();
                    self.buffer(bytemuck::cast_slice(&cell))
                };
                Image {
                    buffer,
                    last_used: 0,
                }
            });
        image.last_used = self.0.round.get();
        Some(image.buffer.clone())
    }

    /// Adds a command. `op.area` must lie on the canvas.
    pub(crate) fn push(&self, shader: Shader, op: Op, canvas: &wgpu::Buffer, sources: Sources<'_>) {
        if op.area[2] <= 0 || op.area[3] <= 0 {
            return;
        }
        let inner = &self.0;
        let or_unused = |b: Option<&wgpu::Buffer>| b.unwrap_or(&inner.unused).clone();
        let buffers = [
            canvas.clone(),
            or_unused(sources.source),
            or_unused(sources.second),
            or_unused(sources.mask),
            or_unused(sources.rows),
        ];
        let op_binding = wgpu::BindGroupEntry {
            binding: 0,
            resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                buffer: &inner.ops,
                offset: 0,
                size: wgpu::BufferSize::new(size_of::<Op>() as u64),
            }),
        };
        let entries: Vec<_> = std::iter::once(op_binding)
            .chain(
                (1..)
                    .zip(&buffers)
                    .map(|(binding, b)| wgpu::BindGroupEntry {
                        binding,
                        resource: b.as_entire_binding(),
                    }),
            )
            .collect();
        let bindings = inner.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &inner.layout,
            entries: &entries,
        });
        let count = {
            let mut pending = inner.pending.borrow_mut();
            pending.push(Pending {
                shader,
                op,
                bindings,
            });
            pending.len()
        };
        if count == MAX_PENDING {
            self.flush();
        }
    }

    /// Sends the collected commands to the card.
    pub(crate) fn flush(&self) {
        let inner = &self.0;
        let pending = inner.pending.take();
        if pending.is_empty() {
            return;
        }
        let mut data = vec![0u8; pending.len() * OP_STRIDE];
        for (slot, command) in data.chunks_exact_mut(OP_STRIDE).zip(&pending) {
            slot[..size_of::<Op>()].copy_from_slice(bytemuck::bytes_of(&command.op));
        }
        inner.queue.write_buffer(&inner.ops, 0, &data);
        let mut encoder = inner.device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_compute_pass(&Default::default());
            for (i, command) in pending.iter().enumerate() {
                let [_, _, w, h] = command.op.area.map(|n| n as u32);
                pass.set_pipeline(&inner.pipelines[&command.shader]);
                pass.set_bind_group(0, &command.bindings, &[(i * OP_STRIDE) as u32]);
                pass.dispatch_workgroups(w.div_ceil(WORKGROUP), h.div_ceil(WORKGROUP), 1);
            }
        }
        inner.queue.submit([encoder.finish()]);
        self.drop_old_images();
    }

    /// Forgets pictures that no longer exist in memory, then the least recently used ones
    /// until the rest is small enough. The card keeps what it still needs by itself.
    fn drop_old_images(&self) {
        let round = self.0.round.get();
        self.0.round.set(round + 1);
        let mut images = self.0.images.borrow_mut();
        images.retain(|(key, ..), _| key.is_alive());
        let mut bytes: u64 = images.values().map(|i| i.buffer.size()).sum();
        if bytes <= MAX_IMAGE_BYTES {
            return;
        }
        let mut old: Vec<_> = images
            .iter()
            .filter(|(_, i)| i.last_used < round)
            .map(|(key, i)| (i.last_used, i.buffer.size(), key.clone()))
            .collect();
        old.sort_by_key(|(last_used, ..)| *last_used);
        for (_, size, key) in old {
            if bytes <= MAX_IMAGE_BYTES {
                break;
            }
            images.remove(&key);
            bytes -= size;
        }
    }
}

impl fmt::Debug for Gpu {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_tuple("Gpu").field(&self.name()).finish()
    }
}
