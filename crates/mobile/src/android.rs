// SPDX-License-Identifier: GPL-2.0-or-later

//! The functions for Kotlin, which are in the object `Native` of the app.

#![allow(unsafe_code)]

use std::{fs::File, os::fd::FromRawFd, sync::Once};

use jni::{
    EnvUnowned,
    errors::ThrowRuntimeExAndDefault,
    objects::{JClass, JObject, JString},
    sys::{jfloat, jint, jlong},
};
use ndk::native_window::NativeWindow;

use crate::{
    api,
    ffi::nscript_touch,
    player::Command,
    screen::{Target, Window},
};

/// Tells the audio library about the app. It must be the first call.
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_itscheney_nscript_Native_init<'a>(
    mut env: EnvUnowned<'a>,
    _: JClass<'a>,
    context: JObject<'a>,
) {
    static ONCE: Once = Once::new();
    env.with_env(|env| -> jni::errors::Result<()> {
        let vm = env.get_java_vm()?.get_raw();
        let context = env.new_global_ref(context)?;
        ONCE.call_once(|| {
            // SAFETY: both pointers stay valid as long as the program runs, because the
            // reference is never given back.
            unsafe {
                ndk_context::initialize_android_context(vm.cast(), context.into_raw().cast())
            };
        });
        Ok(())
    })
    .resolve::<ThrowRuntimeExAndDefault>();
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_itscheney_nscript_Native_call<'a>(
    mut env: EnvUnowned<'a>,
    _: JClass<'a>,
    request: JString<'a>,
) -> JString<'a> {
    env.with_env(|env| -> jni::errors::Result<_> {
        let request = request.try_to_string(env)?;
        JString::from_str(env, api::call(&request))
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// Starts to unpack an archive that another app shares. Takes over the file.
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_itscheney_nscript_Native_importFile<'a>(
    mut env: EnvUnowned<'a>,
    _: JClass<'a>,
    file: jint,
    name: JString<'a>,
    games: JString<'a>,
) -> jlong {
    // SAFETY: Kotlin has detached the file descriptor, so nobody else closes it.
    let file = unsafe { File::from_raw_fd(file) };
    env.with_env(|env| -> jni::errors::Result<_> {
        let (name, games) = (name.try_to_string(env)?, games.try_to_string(env)?);
        Ok(api::start_import(file, &name, games.into()) as jlong)
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// Shows the game on a surface, or takes the surface back if it is null. Then it is no longer
/// used when this returns.
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_itscheney_nscript_Native_setSurface<'a>(
    mut env: EnvUnowned<'a>,
    _: JClass<'a>,
    game: jlong,
    surface: JObject<'a>,
    width: jint,
    height: jint,
    scale: jfloat,
) {
    env.with_env(|env| -> jni::errors::Result<()> {
        // SAFETY: both pointers come from the virtual machine for this call.
        let window = (!surface.is_null())
            .then(|| unsafe {
                NativeWindow::from_surface(env.get_raw().cast(), surface.as_raw().cast())
            })
            .flatten();
        let target = window.map(|window| Target {
            window: Window::Android(window),
            width: width.max(1) as u32,
            height: height.max(1) as u32,
            scale,
        });
        if let Some(player) = api::player(game as u64) {
            player.send_and_wait(|done| Command::Screen(target, done));
        }
        Ok(())
    })
    .resolve::<ThrowRuntimeExAndDefault>();
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_itscheney_nscript_Native_touch<'a>(
    _: EnvUnowned<'a>,
    _: JClass<'a>,
    game: jlong,
    phase: jint,
    finger: jint,
    x: jfloat,
    y: jfloat,
) {
    nscript_touch(game as u64, phase, finger, x, y);
}
