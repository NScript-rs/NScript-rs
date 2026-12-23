// SPDX-License-Identifier: GPL-2.0-or-later

//! Reading NScripter script text.
//!
//! The input is a decoded script: bytes with LF line ends, in Shift-JIS or UTF-8. This crate
//! finds the startup settings and labels, splits the text into tokens, and reads command
//! arguments. It does not execute anything.
//!
//! NScripter cannot be parsed ahead of time. The same word can be a number alias in one
//! argument and a string alias in another, and both can be defined while the script runs.
//! So a [`Reader`] walks the bytes as the engine executes them, and the caller asks for the
//! type that the current command expects. Names and variables are resolved through [`Env`].
//!
//! Scripts are untrusted input. Malformed text returns an [`Error`] or an
//! [`Token::Unknown`], never a panic.

mod args;
pub mod commands;
mod dialect;
mod encoding;
mod error;
mod header;
mod labels;
mod lexer;
mod shape;

pub use args::{ArgValue, Env, IntArg, Source, StrArg, VarRef};
pub use dialect::{Backtick, Dialect, Language, TextEnd};
pub use encoding::Encoding;
pub use error::{Error, Result};
pub use header::{Header, HeaderStyle};
pub use labels::{Label, Labels};
pub use lexer::{Reader, Span, TextMode, Token};
pub use shape::{Arg, Form, Shape};
