// SPDX-License-Identifier: GPL-2.0-or-later

//! The part of the phone's screen that shows the game.
//!
//! The engine draws the picture in memory. The phone only has to enlarge it, which it can do
//! without the shaders of `nscript-gpu`, and so without the drivers that lack them.

#[cfg(target_os = "android")]
#[path = "android.rs"]
mod system;
#[cfg(target_vendor = "apple")]
#[path = "apple.rs"]
mod system;
#[cfg(target_family = "wasm")]
#[path = "web.rs"]
mod system;
#[cfg(not(any(target_os = "android", target_vendor = "apple", target_family = "wasm")))]
#[path = "nowhere.rs"]
mod system;

pub use system::{Screen, Window};

/// The place for the game's picture, in pixels of the phone. It has the shape of the picture.
pub struct Target {
    // The page has its canvas itself.
    #[cfg_attr(target_family = "wasm", allow(dead_code))]
    pub window: Window,
    pub width: u32,
    pub height: u32,
    /// Pixels of the phone in one of its points.
    pub scale: f32,
}
