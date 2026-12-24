// SPDX-License-Identifier: GPL-2.0-or-later

//! The part of the phone's screen that shows the game.

use nscript_gpu::{GpuError, Screen, wgpu};

/// Where the phone lets us draw.
pub enum Window {
    #[cfg(target_os = "android")]
    Android(ndk::native_window::NativeWindow),
    /// A `CAMetalLayer`. It must stay alive until the player lets go of it.
    #[cfg(target_vendor = "apple")]
    Layer(Layer),
    /// For tests on a computer.
    #[cfg(not(any(target_os = "android", target_vendor = "apple")))]
    Nowhere,
}

#[cfg(target_vendor = "apple")]
pub struct Layer(pub *mut std::ffi::c_void);

// SAFETY: only Metal uses the layer, which allows drawing from any thread.
#[cfg(target_vendor = "apple")]
#[allow(unsafe_code)]
unsafe impl Send for Layer {}

/// The place for the game's picture, in pixels of the phone.
pub struct Target {
    pub window: Window,
    pub width: u32,
    pub height: u32,
    /// Pixels of the phone in one of its points.
    pub scale: f32,
}

/// Draws on a phone's screen, or `None` on a computer.
pub fn open(target: Target) -> Result<Option<Screen>, GpuError> {
    let mut settings = wgpu::InstanceDescriptor::new_without_display_handle();
    // Otherwise wgpu tries out a feature that we do not use, and the iPhone simulator ends the
    // app for it.
    if cfg!(target_vendor = "apple") {
        settings.flags |= wgpu::InstanceFlags::STRICT_WEBGPU_COMPLIANCE;
    }
    let instance = wgpu::Instance::new(settings);
    let Some(surface) = surface(&instance, target.window)? else {
        return Ok(None);
    };
    Screen::from_surface(&instance, surface, target.width, target.height, true).map(Some)
}

#[cfg(target_os = "android")]
fn surface(
    instance: &wgpu::Instance,
    window: Window,
) -> Result<Option<wgpu::Surface<'static>>, GpuError> {
    let Window::Android(window) = window;
    let window = AndroidWindow(window);
    let surface = instance.create_surface(window);
    surface.map(Some).map_err(unavailable)
}

/// Keeps the window as long as the surface.
#[cfg(target_os = "android")]
struct AndroidWindow(ndk::native_window::NativeWindow);

#[cfg(target_os = "android")]
impl wgpu::rwh::HasWindowHandle for AndroidWindow {
    fn window_handle(&self) -> Result<wgpu::rwh::WindowHandle<'_>, wgpu::rwh::HandleError> {
        self.0.window_handle()
    }
}

#[cfg(target_os = "android")]
impl wgpu::rwh::HasDisplayHandle for AndroidWindow {
    fn display_handle(&self) -> Result<wgpu::rwh::DisplayHandle<'_>, wgpu::rwh::HandleError> {
        Ok(wgpu::rwh::DisplayHandle::android())
    }
}

#[cfg(target_vendor = "apple")]
#[allow(unsafe_code)]
fn surface(
    instance: &wgpu::Instance,
    window: Window,
) -> Result<Option<wgpu::Surface<'static>>, GpuError> {
    let Window::Layer(Layer(layer)) = window;
    // SAFETY: the app keeps the layer until it has taken it back with a call that waits until
    // the surface is gone.
    let surface = unsafe {
        instance.create_surface_unsafe(wgpu::SurfaceTargetUnsafe::CoreAnimationLayer(layer))
    };
    surface.map(Some).map_err(unavailable)
}

#[cfg(not(any(target_os = "android", target_vendor = "apple")))]
fn surface(_: &wgpu::Instance, window: Window) -> Result<Option<wgpu::Surface<'static>>, GpuError> {
    let Window::Nowhere = window;
    Ok(None)
}

#[cfg(any(target_os = "android", target_vendor = "apple"))]
fn unavailable(e: wgpu::CreateSurfaceError) -> GpuError {
    GpuError::Unavailable(e.to_string())
}
