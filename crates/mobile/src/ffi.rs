// SPDX-License-Identifier: GPL-2.0-or-later

//! The functions for Swift. `include/nscript.h` describes them.

#![allow(unsafe_code)]

use std::ffi::{CStr, CString, c_char};

use crate::{api, gestures::Phase, player::Command};

/// # Safety
/// `request` must be a string that ends with a zero.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nscript_call(request: *const c_char) -> *mut c_char {
    // SAFETY: the caller promises a string.
    let request = unsafe { CStr::from_ptr(request) }.to_string_lossy();
    // JSON has no zeros in it.
    CString::new(api::call(&request))
        .unwrap_or_default()
        .into_raw()
}

/// # Safety
/// `answer` must come from [`nscript_call`] and must not be used again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nscript_free(answer: *mut c_char) {
    if !answer.is_null() {
        // SAFETY: the pointer comes from `CString::into_raw`.
        drop(unsafe { CString::from_raw(answer) });
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn nscript_touch(game: u64, phase: i32, finger: i32, x: f32, y: f32) {
    let phase = match phase {
        0 => Phase::Down,
        1 => Phase::Move,
        2 => Phase::Up,
        _ => Phase::Cancel,
    };
    if let Some(player) = api::player(game) {
        player.send(Command::Touch {
            phase,
            finger,
            x,
            y,
        });
    }
}

/// # Safety
/// `layer` must be a `CAMetalLayer` that stays alive until the next call, or null.
#[cfg(target_vendor = "apple")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nscript_set_layer(
    game: u64,
    layer: *mut std::ffi::c_void,
    width: u32,
    height: u32,
    scale: f32,
) {
    use crate::screen::{Target, Window};

    let Some(player) = api::player(game) else {
        return;
    };
    // SAFETY: the caller promises a layer.
    let window = std::ptr::NonNull::new(layer).and_then(|layer| unsafe { Window::new(layer) });
    let target = window.map(|window| Target {
        window,
        width,
        height,
        scale,
    });
    player.send_and_wait(|done| Command::Screen(target, done));
}
