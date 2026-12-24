// SPDX-License-Identifier: GPL-2.0-or-later

//! What the Android and iPhone apps share. The apps draw their own screens and pass on touches;
//! everything about games happens here.
//!
//! The apps talk to this crate with [`call`], which takes a request and gives an answer, both
//! as JSON. Only the picture and the touches have functions of their own, in `ffi` for
//! Swift and in `android` for Kotlin.

#[cfg(target_os = "android")]
mod android;
mod api;
mod ffi;
mod gestures;
mod import;
mod library;
// A computer has no phone screen to give to the player.
#[cfg_attr(
    not(any(target_os = "android", target_vendor = "apple")),
    allow(dead_code)
)]
mod player;
mod receiver;
mod saves;
#[cfg_attr(
    not(any(target_os = "android", target_vendor = "apple")),
    allow(dead_code)
)]
mod screen;
mod unpack;

pub use api::call;
pub use ffi::nscript_touch;
