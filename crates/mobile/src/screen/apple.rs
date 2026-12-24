// SPDX-License-Identifier: GPL-2.0-or-later

//! Draws pictures on a `CAMetalLayer`.

#![allow(unsafe_code)]

use std::{error::Error, ffi::c_void, ptr::NonNull};

use nscript_render::Surface;
use objc2::{
    rc::{Retained, autoreleasepool},
    runtime::ProtocolObject,
};
use objc2_foundation::NSString;
use objc2_metal::{
    MTLCommandBuffer, MTLCommandEncoder, MTLCommandQueue, MTLCreateSystemDefaultDevice, MTLDevice,
    MTLDrawable, MTLLibrary, MTLLoadAction, MTLOrigin, MTLPixelFormat, MTLPrimitiveType, MTLRegion,
    MTLRenderCommandEncoder, MTLRenderPassDescriptor, MTLRenderPipelineDescriptor,
    MTLRenderPipelineState, MTLSamplerDescriptor, MTLSamplerMinMagFilter, MTLSamplerState, MTLSize,
    MTLStoreAction, MTLTexture, MTLTextureDescriptor,
};
use objc2_quartz_core::{CAMetalDrawable, CAMetalLayer};

use super::Target;

/// One triangle that covers everything, with the picture on it.
const SHADER: &str = "
#include <metal_stdlib>
using namespace metal;

struct Corner {
    float4 position [[position]];
    float2 place;
};

vertex Corner corner(uint i [[vertex_id]]) {
    float2 place = float2((i << 1) & 2, i & 2);
    return { float4(place * float2(2, -2) + float2(-1, 1), 0, 1), place };
}

fragment float4 color(Corner in [[stage_in]], texture2d<float> picture [[texture(0)]],
                      sampler look [[sampler(0)]]) {
    return float4(picture.sample(look, in.place).rgb, 1);
}
";

/// A `CAMetalLayer` that the app has given to us.
pub struct Window(Retained<CAMetalLayer>);

// SAFETY: Metal layers allow drawing from any thread, and the app changes nothing of the layer
// while a game has it.
unsafe impl Send for Window {}

impl Window {
    /// # Safety
    /// `layer` must be a `CAMetalLayer`.
    pub unsafe fn new(layer: NonNull<c_void>) -> Option<Self> {
        // SAFETY: the caller promises a layer.
        unsafe { Retained::retain(layer.as_ptr().cast()) }.map(Self)
    }
}

pub struct Screen {
    layer: Retained<CAMetalLayer>,
    device: Retained<ProtocolObject<dyn MTLDevice>>,
    queue: Retained<ProtocolObject<dyn MTLCommandQueue>>,
    pipeline: Retained<ProtocolObject<dyn MTLRenderPipelineState>>,
    sampler: Retained<ProtocolObject<dyn MTLSamplerState>>,
}

impl Screen {
    pub fn open(target: Target, smooth: bool) -> Result<Self, Box<dyn Error>> {
        let layer = target.window.0;
        let device = MTLCreateSystemDefaultDevice().ok_or("this device has no Metal")?;
        layer.setDevice(Some(&device));
        layer.setPixelFormat(MTLPixelFormat::BGRA8Unorm);
        // Without it a hidden layer would hold the game up for ever.
        layer.setAllowsNextDrawableTimeout(true);
        let queue = device.newCommandQueue().ok_or("Metal has no queue")?;
        let library = device
            .newLibraryWithSource_options_error(&NSString::from_str(SHADER), None)
            .map_err(|e| e.to_string())?;
        let function = |name| library.newFunctionWithName(&NSString::from_str(name));
        let description = MTLRenderPipelineDescriptor::new();
        description.setVertexFunction(function("corner").as_deref());
        description.setFragmentFunction(function("color").as_deref());
        // SAFETY: there always is a first attachment.
        let color = unsafe { description.colorAttachments().objectAtIndexedSubscript(0) };
        color.setPixelFormat(MTLPixelFormat::BGRA8Unorm);
        let pipeline = device
            .newRenderPipelineStateWithDescriptor_error(&description)
            .map_err(|e| e.to_string())?;
        Ok(Self {
            sampler: sampler(&device, smooth).ok_or("Metal has no sampler")?,
            layer,
            device,
            queue,
            pipeline,
        })
    }

    pub fn set_smooth(&mut self, smooth: bool) {
        if let Some(sampler) = sampler(&self.device, smooth) {
            self.sampler = sampler;
        }
    }

    /// Returns whether the picture was shown. If not, the layer is hidden.
    pub fn show(&mut self, picture: &Surface) -> Result<bool, Box<dyn Error>> {
        // Without a pool of its own, a thread would keep every frame.
        autoreleasepool(|_| self.draw(picture))
    }

    fn draw(&self, picture: &Surface) -> Result<bool, Box<dyn Error>> {
        let Some(drawable) = self.layer.nextDrawable() else {
            return Ok(false);
        };
        let texture = self.texture(picture).ok_or("no memory for the picture")?;
        let pass = MTLRenderPassDescriptor::new();
        // SAFETY: there always is a first attachment.
        let color = unsafe { pass.colorAttachments().objectAtIndexedSubscript(0) };
        color.setTexture(Some(&drawable.texture()));
        color.setLoadAction(MTLLoadAction::DontCare);
        color.setStoreAction(MTLStoreAction::Store);
        let commands = self.queue.commandBuffer().ok_or("Metal has stopped")?;
        let encoder = commands.renderCommandEncoderWithDescriptor(&pass);
        let encoder = encoder.ok_or("Metal has stopped")?;
        encoder.setRenderPipelineState(&self.pipeline);
        // SAFETY: the shader has a texture and a sampler at 0, and makes the three corners of
        // its triangle by itself.
        unsafe {
            encoder.setFragmentTexture_atIndex(Some(&texture), 0);
            encoder.setFragmentSamplerState_atIndex(Some(&self.sampler), 0);
            encoder.drawPrimitives_vertexStart_vertexCount(MTLPrimitiveType::Triangle, 0, 3);
        }
        encoder.endEncoding();
        let drawable: &ProtocolObject<dyn MTLDrawable> = ProtocolObject::from_ref(&*drawable);
        commands.presentDrawable(drawable);
        commands.commit();
        Ok(true)
    }

    /// A new one for each picture, because the last one can still be in use.
    fn texture(&self, picture: &Surface) -> Option<Retained<ProtocolObject<dyn MTLTexture>>> {
        let (width, height) = (picture.width() as usize, picture.height() as usize);
        // SAFETY: a picture has pixels, and so many bytes that all of the region is there. The
        // bytes of a pixel are blue, green, red and alpha, as in the format.
        unsafe {
            let description =
                MTLTextureDescriptor::texture2DDescriptorWithPixelFormat_width_height_mipmapped(
                    MTLPixelFormat::BGRA8Unorm,
                    width,
                    height,
                    false,
                );
            let texture = self.device.newTextureWithDescriptor(&description)?;
            let region = MTLRegion {
                origin: MTLOrigin { x: 0, y: 0, z: 0 },
                size: MTLSize {
                    width,
                    height,
                    depth: 1,
                },
            };
            let bytes = NonNull::from(picture.pixels()).cast();
            texture.replaceRegion_mipmapLevel_withBytes_bytesPerRow(region, 0, bytes, width * 4);
            Some(texture)
        }
    }
}

fn sampler(
    device: &ProtocolObject<dyn MTLDevice>,
    smooth: bool,
) -> Option<Retained<ProtocolObject<dyn MTLSamplerState>>> {
    let description = MTLSamplerDescriptor::new();
    // Smaller pictures would lose lines without it.
    description.setMinFilter(MTLSamplerMinMagFilter::Linear);
    description.setMagFilter(match smooth {
        true => MTLSamplerMinMagFilter::Linear,
        false => MTLSamplerMinMagFilter::Nearest,
    });
    device.newSamplerStateWithDescriptor(&description)
}
