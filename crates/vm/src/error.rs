// SPDX-License-Identifier: GPL-2.0-or-later

use std::fmt;

pub type Result<T> = std::result::Result<T, Error>;

/// A script error that the interpreter cannot go on from.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Error {
    Script(nscript_script::Error),
    /// A jump to a label that does not exist. The name has no `*`.
    NoLabel(Vec<u8>),
    /// `next` or `break` outside a loop, or `return` or `getparam` outside a subroutine.
    Misplaced(&'static str),
    /// Text to display in the definition section.
    TextInDefinitions,
    /// An array index outside the array, or an array that was not declared.
    BadArrayAccess(i32),
    /// The script needs more memory or deeper calls than this engine allows.
    TooLarge(&'static str),
    /// A saved position that is not in this script.
    BadPosition,
    /// A message from a Lua script.
    Lua(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Script(e) => e.fmt(f),
            Self::NoLabel(name) => write!(f, "no label *{}", String::from_utf8_lossy(name)),
            Self::Misplaced(command) => write!(f, "`{command}` is not allowed here"),
            Self::TextInDefinitions => f.write_str("text before the `game` command"),
            Self::BadArrayAccess(n) => write!(f, "bad access to array ?{n}"),
            Self::TooLarge(what) => write!(f, "{what} is too large"),
            Self::BadPosition => f.write_str("the saved position is not in this script"),
            Self::Lua(message) => write!(f, "Lua: {message}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<nscript_script::Error> for Error {
    fn from(e: nscript_script::Error) -> Self {
        Self::Script(e)
    }
}
