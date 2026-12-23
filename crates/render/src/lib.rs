// SPDX-License-Identifier: GPL-2.0-or-later

//! Draws NScripter scenes into memory.
//!
//! Everything here is integer arithmetic on 32-bit pixels, ported from ONScripter so that
//! results can be compared pixel by pixel. There is no window, clock or file access: the
//! caller supplies image bytes and the current time, and shows the finished [`Surface`].
//!
//! Another medium, such as a graphics card, can take part by implementing [`Canvas`].

mod bands;
mod blend;
mod canvas;
mod geom;
mod image;
mod resize;
mod scene;
mod sprite;
mod surface;
mod tag;
#[cfg(test)]
mod testing;
mod transition;

pub use blend::BlendMode;
pub use canvas::{Canvas, Filter, Weight};
pub use geom::Rect;
pub use image::{DecodedImage, ImageError, decode_image};
pub use resize::resize;
pub use scene::{Negative, Scene, Window};
pub use sprite::{Affine, AffineArea, Pixels, Place, Sprite, SpriteBlend};
pub use surface::{Surface, SurfaceKey, rgb};
pub use tag::{Animation, ImageTag, LoopMode, TextTag, Transparency, parse_tag};
pub use transition::{Mask, Quake, Transition, TransitionKind};
