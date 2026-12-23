// SPDX-License-Identifier: GPL-2.0-or-later

//! Draws NScripter scenes into memory.
//!
//! Everything here is integer arithmetic on 32-bit pixels, ported from ONScripter so that
//! results can be compared pixel by pixel. There is no window, clock or file access: the
//! caller supplies image bytes and the current time, and shows the finished [`Surface`].

mod blend;
mod geom;
mod image;
mod resize;
mod scene;
mod sprite;
mod surface;
mod tag;
mod transition;

pub use blend::BlendMode;
pub use geom::Rect;
pub use image::{DecodedImage, ImageError, decode_image};
pub use resize::resize;
pub use scene::{Negative, Scene, Window};
pub use sprite::{Affine, Sprite};
pub use surface::{Surface, rgb};
pub use tag::{Animation, ImageTag, LoopMode, TextTag, Transparency, parse_tag};
pub use transition::{Mask, Quake, Transition, TransitionKind};
