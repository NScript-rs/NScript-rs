// SPDX-License-Identifier: GPL-2.0-or-later

//! Draws the text of a game: fonts, line breaking, ruby, and the waits inside text.
//!
//! [`TextWindow`] is the message window. Give it a line with [`TextWindow::feed`] and call
//! [`TextWindow::step`] until it returns [`Step::Done`]. It draws one character at a time and
//! never waits by itself, so the host decides what a pause or a click means.

mod draw;
mod font;
mod grid;
mod links;
mod pen;
mod ponscripter;
mod rules;
mod window;

pub use font::{Font, Fonts};
pub use links::Link;
pub use pen::{Extent, Style};
pub use rules::{Layout, Ligatures, RubySize, Rules, kinsoku_default};
pub use window::{Choice, PausedLine, PausedPage, Step, TextWindow};
