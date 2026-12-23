// SPDX-License-Identifier: GPL-2.0-or-later

//! The save files of NScripter, ONScripter and Ponscripter as plain data.
//!
//! Strings are raw bytes: their encoding depends on the game.
//!
//! | File | Here |
//! |---|---|
//! | `saveN.dat`, `sav/saveN.dat` | [`Slot`] |
//! | `gloval.sav`, `global.sav` | [`read_globals`], [`write_globals`] |
//! | `envdata` | [`Envdata`] |
//! | `kidoku.dat` | [`Kidoku`] |
//! | `NScrflog.dat`, `NScrllog.dat` | [`read_log`], [`write_log`] |
//!
//! [`Engine`] gives the names each engine uses.

mod bytes;
mod envdata;
mod files;
mod globals;
mod logs;
mod slot;
mod slot_layout;

use std::fmt;

pub use envdata::Envdata;
pub use files::{ENVDATA_FILE, Engine, FILE_LOG_FILE, KIDOKU_FILE, LABEL_LOG_FILE};
pub use globals::{read_globals, write_globals};
pub use logs::{Kidoku, read_log, write_log};
pub use slot::{
    Bar, Cursor, Frame, Limits, Number, Portrait, Slot, Sprite, SpriteEx, Unknown, Variable,
};
pub use slot_layout::Format;

/// Why a file could not be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// The file ends in the middle of something.
    UnexpectedEof,
    /// A count or position is negative.
    Negative,
    /// The version in the magic is one no engine reads.
    Version(u16),
    /// Bytes are left after the data.
    TrailingData,
    /// The data breaks a rule of the format.
    Malformed(&'static str),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnexpectedEof => f.write_str("unexpected end of file"),
            Self::Negative => f.write_str("negative count in save file"),
            Self::Version(v) => write!(f, "unsupported save version {}.{}", v / 100, v % 100),
            Self::TrailingData => f.write_str("unexpected data after the end of the save"),
            Self::Malformed(what) => f.write_str(what),
        }
    }
}

impl std::error::Error for Error {}

pub type Result<T> = std::result::Result<T, Error>;
