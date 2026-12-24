// SPDX-License-Identifier: GPL-2.0-or-later

//! Draws scenes on a graphics card and shows them in a window.
//!
//! [`GpuCanvas`] gives exactly the same pixels as a [`Surface`](nscript_render::Surface): the
//! shaders do the same integer arithmetic on the same 32-bit pixels, held in buffers rather
//! than textures. [`Screen`] shows a canvas or a surface in a window and scales it there.

mod canvas;
mod gpu;
mod screen;

pub use canvas::GpuCanvas;
pub use gpu::{Gpu, GpuError};
pub use screen::Screen;
/// For making a surface that [`Screen::from_surface`] takes.
pub use wgpu;
