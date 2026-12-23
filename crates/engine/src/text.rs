// SPDX-License-Identifier: GPL-2.0-or-later

//! The text window, without glyphs.
//!
//! This keeps the position of the text and finds the waits in it. Drawing characters, ruby and
//! line-break rules are still to come from a text crate, which will replace this.

use nscript_render::Rect;
use nscript_script::{Encoding, TextMode};

/// The numbers of `setwindow`, up to the shadow flag.
#[derive(Clone, Debug)]
pub(crate) struct Style {
    pub x: i32,
    pub y: i32,
    pub columns: i32,
    /// Character size plus space.
    pub pitch: [i32; 2],
}

impl Default for Style {
    fn default() -> Self {
        // ONScripter's window before `setwindow`.
        Self {
            x: 8,
            y: 16,
            columns: 23,
            pitch: [26, 28],
        }
    }
}

/// What the text needs before it can go on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Step {
    /// `@`. `at_end` is set if nothing follows on the line.
    Click {
        at_end: bool,
    },
    /// `\`: a click, then a new page.
    NewPage,
    /// `!w` and `!d`, in milliseconds. A click ends the second.
    Wait {
        duration: i32,
        click_ends: bool,
    },
    Done,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct TextBox {
    pub style: Style,
    /// Position in half-width characters and in lines.
    pub column: i32,
    pub row: i32,
    text: Vec<u8>,
    pos: usize,
    half_width: bool,
}

impl TextBox {
    pub fn feed(&mut self, text: Vec<u8>, mode: TextMode) {
        self.text = text;
        self.pos = 0;
        self.half_width = mode == TextMode::HalfWidth;
    }

    /// Goes on with text that a subroutine interrupted, at the present position.
    pub fn resume(&mut self, interrupted: Self) {
        self.text = interrupted.text;
        self.pos = interrupted.pos;
        self.half_width = interrupted.half_width;
    }

    /// Goes on to the next wait.
    pub fn step(&mut self, encoding: Encoding) -> Step {
        while let Some(&b) = self.text.get(self.pos) {
            let length = encoding.char_len(b);
            self.pos += length;
            let next = self.text.get(self.pos).copied();
            match b {
                b'@' => {
                    return Step::Click {
                        at_end: self.at_end(),
                    };
                }
                b'\\' => return Step::NewPage,
                // `_` makes the character after it an ordinary one.
                b'_' if matches!(next, Some(b'@' | b'\\')) => self.pos += 1,
                b'!' if !self.half_width && matches!(next, Some(b'w' | b'd')) => {
                    self.pos += 1;
                    let click_ends = next == Some(b'd');
                    return Step::Wait {
                        duration: self.number(),
                        click_ends,
                    };
                }
                b'!' if !self.half_width && next == Some(b's') => {
                    self.pos += 1;
                    self.number();
                }
                b'#' if !self.half_width => self.pos += 6,
                b' ' | b'\t' if !self.half_width => {}
                _ => self.advance(if length > 1 { 2 } else { 1 }),
            }
        }
        Step::Done
    }

    fn at_end(&self) -> bool {
        let rest = self.text.get(self.pos..).unwrap_or_default();
        rest.iter().all(|b| matches!(b, b' ' | b'\t'))
    }

    fn number(&mut self) -> i32 {
        let mut value = 0i32;
        while let Some(digit @ b'0'..=b'9') = self.text.get(self.pos) {
            value = value
                .saturating_mul(10)
                .saturating_add(i32::from(digit - b'0'));
            self.pos += 1;
        }
        value
    }

    fn advance(&mut self, half_widths: i32) {
        if self.column + half_widths > self.style.columns.saturating_mul(2) {
            self.new_line();
        }
        self.column += half_widths;
    }

    /// Ends a line of text. An empty line does not count.
    pub fn end_line(&mut self) {
        if self.column > 0 {
            self.new_line();
        }
    }

    pub fn new_line(&mut self) {
        self.column = 0;
        self.row = self.row.saturating_add(1);
    }

    pub fn clear(&mut self) {
        (self.column, self.row) = (0, 0);
    }

    /// Position of the next character on the screen.
    pub fn cursor(&self) -> (i32, i32) {
        let [width, height] = self.style.pitch;
        let x = self.column.saturating_mul(width) / 2;
        (
            self.style.x.saturating_add(x),
            self.style.y.saturating_add(self.row.saturating_mul(height)),
        )
    }

    /// Reserves space for a choice at the present position, and moves below it.
    pub fn place_choice(&mut self, text: &[u8]) -> Rect {
        let (x, y) = self.cursor();
        let (column, row) = (self.column, self.row);
        for _ in 0..text.len() {
            self.advance(1);
        }
        let columns = if self.row == row {
            self.column - column
        } else {
            self.style.columns * 2
        };
        let [width, height] = self.style.pitch;
        self.row += 1;
        let area = Rect::new(
            x,
            y,
            columns.saturating_mul(width) / 2,
            (self.row - row) * height,
        );
        self.column = column;
        area
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waits() {
        let mut text = TextBox::default();
        text.feed("あ@い!w20う_@!d5#ff0000え@ ".into(), TextMode::Plain);
        let steps: Vec<_> = (0..5).map(|_| text.step(Encoding::Utf8)).collect();
        assert_eq!(
            steps,
            [
                Step::Click { at_end: false },
                Step::Wait {
                    duration: 20,
                    click_ends: false
                },
                Step::Wait {
                    duration: 5,
                    click_ends: true
                },
                Step::Click { at_end: true },
                Step::Done,
            ]
        );
        assert_eq!((text.column, text.row), (8, 0));
        text.feed(b"!w\\".to_vec(), TextMode::HalfWidth);
        assert_eq!(text.step(Encoding::Utf8), Step::NewPage);
    }

    #[test]
    fn choices_go_down_the_page() {
        let mut text = TextBox {
            column: 4,
            ..TextBox::default()
        };
        let areas = [b"abcd", b"efgh"].map(|t| text.place_choice(t));
        assert_eq!(
            areas,
            [Rect::new(60, 16, 52, 28), Rect::new(60, 44, 52, 28)]
        );
    }
}
