// SPDX-License-Identifier: GPL-2.0-or-later

use std::{fmt, io};

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug)]
#[non_exhaustive]
pub enum Error {
    Io(io::Error),
    /// The input ended before the structure being read was complete.
    UnexpectedEof,
    /// The input is structurally wrong. The text says what was expected.
    Malformed(&'static str),
    /// The data declares a size beyond what the format or this crate allows.
    TooLarge,
    /// An NSA entry uses a compression number that is not known.
    UnknownCompression(u8),
    /// `nscript.___` and `.___` archives need a key table made from the game's EXE.
    KeyTableRequired,
    /// No script file was found in the game directory.
    ScriptNotFound,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => e.fmt(f),
            Self::UnexpectedEof => f.write_str("unexpected end of data"),
            Self::Malformed(what) => write!(f, "malformed data: {what}"),
            Self::TooLarge => f.write_str("declared size is too large"),
            Self::UnknownCompression(n) => write!(f, "unknown compression type {n}"),
            Self::KeyTableRequired => f.write_str("a key table from the game's EXE is required"),
            Self::ScriptNotFound => f.write_str("no script file found"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(e) => Some(e),
            _ => None,
        }
    }
}

impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        if e.kind() == io::ErrorKind::UnexpectedEof {
            Self::UnexpectedEof
        } else {
            Self::Io(e)
        }
    }
}
