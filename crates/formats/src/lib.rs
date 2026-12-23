// SPDX-License-Identifier: GPL-2.0-or-later

//! Readers for the files that NScripter and ONScripter games ship with.
//!
//! This crate turns bytes into bytes. It knows nothing about commands, text or drawing.
//! All input is treated as untrusted: malformed data returns an [`Error`], never a panic.
//!
//! Start with [`GameDir`] to load a script, then [`GameFiles`] to read images and sounds.

pub mod archive;
pub mod compress;
mod dir;
mod error;
mod key_table;
mod script_file;

pub use dir::{GameDir, GameFiles};
pub use error::{Error, Result};
pub use key_table::KeyTable;
pub use script_file::{Script, ScriptCipher, ScriptOptions, decrypt_script, load_script};
