// SPDX-License-Identifier: GPL-2.0-or-later

//! Readers for the files that NScripter and ONScripter games ship with.
//!
//! This crate turns bytes into bytes. It knows nothing about commands, text or drawing.
//! All input is treated as untrusted: malformed data returns an [`Error`], never a panic.

mod error;

pub use error::{Error, Result};
