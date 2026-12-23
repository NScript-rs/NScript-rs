// SPDX-License-Identifier: GPL-2.0-or-later

use std::fmt;

pub type Result<T> = std::result::Result<T, Error>;

/// A script error, with the byte offset in the text where it was found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Error {
    /// A different character was needed. The text names it.
    Expected { what: &'static str, at: usize },
    /// A division or `mod` by zero.
    DivisionByZero { at: usize },
    /// An array was not declared, or an index is outside it.
    BadArrayAccess { array: i32, at: usize },
    /// Brackets or `%%%` chains are nested too deeply.
    TooDeep { at: usize },
    /// No form of the command matches the arguments.
    BadArguments { at: usize },
}

impl Error {
    /// Byte offset in the text being read.
    pub fn offset(&self) -> usize {
        match *self {
            Self::Expected { at, .. }
            | Self::DivisionByZero { at }
            | Self::BadArrayAccess { at, .. }
            | Self::TooDeep { at }
            | Self::BadArguments { at } => at,
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Expected { what, .. } => write!(f, "expected {what}")?,
            Self::DivisionByZero { .. } => f.write_str("division by zero")?,
            Self::BadArrayAccess { array, .. } => write!(f, "bad access to array ?{array}")?,
            Self::TooDeep { .. } => f.write_str("expression is nested too deeply")?,
            Self::BadArguments { .. } => f.write_str("arguments do not fit the command")?,
        }
        write!(f, " at byte {}", self.offset())
    }
}

impl std::error::Error for Error {}
