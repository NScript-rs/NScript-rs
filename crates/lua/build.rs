// SPDX-License-Identifier: GPL-2.0-or-later

//! For WebAssembly, finds the two libraries of wasi-sdk that Lua needs. The folder where they
//! are also has a `libc.a`, which must not take the place of the one that comes with Rust, so
//! they are copied to a folder of their own.

use std::{env, error::Error, fs, path::PathBuf};

fn main() -> Result<(), Box<dyn Error>> {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=WASI_SDK_PATH");
    if env::var("CARGO_CFG_TARGET_OS")? != "wasi" {
        return Ok(());
    }
    let sdk = env::var("WASI_SDK_PATH").unwrap_or_else(|_| "/opt/wasi-sdk".into());
    let from = PathBuf::from(sdk).join("share/wasi-sysroot/lib/wasm32-wasip1");
    let to = PathBuf::from(env::var("OUT_DIR")?);
    for name in ["libsetjmp.a", "libwasi-emulated-signal.a"] {
        let file = from.join(name);
        fs::copy(&file, to.join(name)).map_err(|e| format!("{}: {e}", file.display()))?;
    }
    println!("cargo:rustc-link-search=native={}", to.display());
    Ok(())
}
