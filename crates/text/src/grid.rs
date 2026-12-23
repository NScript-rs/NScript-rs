// SPDX-License-Identifier: GPL-2.0-or-later
// Ported from ONScripter (ONScripter_text.cpp, FontInfo.cpp), Copyright (c) 2001-2023
// Ogapee. All rights reserved.

//! NScripter's layout: full-width characters fill a cell and half-width ones half a cell.

use nscript_render::Surface;
use nscript_script::Encoding;

use crate::pen::{Extent, Painter, Pen, Style};

/// Ruby that is waiting for the end of its main text.
pub(crate) struct OpenRuby {
    /// Place of the ruby text in the line, and of what follows it.
    pub text: std::ops::Range<usize>,
    pub next: usize,
    pub pen: Pen,
    pub margin: i32,
}

impl Painter {
    /// Whether the line is full after `margin` more half-width characters.
    pub fn is_line_full(&self, pen: &Pen, margin: f32) -> bool {
        pen.along + margin >= pen.style.cells()[pen.axis()] as f32 * 2.0
    }

    /// A new line inside a paragraph, which `indent` moves to the right.
    pub fn wrap_grid(&self, pen: &mut Pen) {
        self.new_line(pen);
        pen.along += self.rules.indent.clamp(0, 1000) as f32 * 2.0;
    }

    /// Draws a character and moves on. `length` is its length in bytes.
    pub fn put_grid(
        &mut self,
        target: Option<&mut Surface>,
        pen: &mut Pen,
        ch: char,
        length: usize,
    ) {
        if self.is_line_full(pen, 0.0) {
            self.wrap_grid(pen);
        }
        let (x, y) = self.position(pen);
        pen.last = (x, y);
        if let Some(target) = target {
            self.draw(target, pen, ch, x, y);
        }
        pen.along += self.width_grid(pen, ch, length);
    }

    /// Width of a character in half-width characters.
    fn width_grid(&self, pen: &Pen, ch: char, length: usize) -> f32 {
        if self.rules.encoding != Encoding::Utf8 {
            return if length > 1 { 2.0 } else { 1.0 };
        }
        let mut advance = self.fonts.advance(self.look(pen), ch).round();
        if length == 1 {
            advance -= 0.5;
        }
        let axis = pen.axis();
        (advance + pen.style.space[axis] as f32) * 2.0 / pen.style.pitch()[axis] as f32
    }

    /// Whether the word at the start of `text` needs a new line.
    pub fn must_wrap_word(&self, pen: &Pen, text: &[u8]) -> bool {
        let letters = text
            .iter()
            .take_while(|b| b.is_ascii_graphic() && !matches!(b, b'@' | b'\\'))
            .count();
        if letters == 0 || pen.is_line_empty() {
            return false;
        }
        let width: f32 = text[..letters]
            .iter()
            .map(|&b| self.width_grid(pen, b.into(), 1))
            .sum();
        pen.along + width > pen.style.cells()[pen.axis()] as f32 * 2.0
    }

    /// Whether `kinsoku` moves the character at the start of `text` to a new line, so that
    /// what must stay with it does not end up on the other side of the break.
    pub fn must_wrap_kinsoku(&self, pen: &Pen, text: &[u8]) -> bool {
        let rules = &self.rules;
        let Some((first, length)) = rules.decode(text) else {
            return false;
        };
        if !rules.kinsoku || pen.is_line_empty() {
            return false;
        }
        let mut rest = &text[length..];
        if let [b'_', after @ ..] = rest {
            rest = after;
        }
        let blocks = |list: &[char]| {
            let mut rest = rest;
            let mut needed = 2.0;
            while !self.is_line_full(pen, needed) {
                match rules.decode(rest) {
                    Some((_, 1)) => rest = &rest[1..],
                    Some((ch, length)) if list.contains(&ch) => {
                        needed += 2.0;
                        rest = &rest[length..];
                    }
                    _ => break,
                }
            }
            self.is_line_full(pen, needed)
        };
        let next = rules.decode(rest).map(|(ch, _)| ch);
        next.is_some_and(|ch| rules.no_line_start.contains(&ch)) && blocks(&rules.no_line_start)
            || rules.no_line_end.contains(&first) && blocks(&rules.no_line_end)
    }

    /// Reads ruby after its `(`, which is at `open`, and makes room for it.
    pub fn open_ruby(&self, pen: &mut Pen, text: &[u8], open: usize) -> OpenRuby {
        let mut at = open + 1;
        let mut slash = None;
        let (mut body, mut above) = (0, 0);
        while let Some((ch, length)) = self.rules.decode(&text[at..]) {
            match ch {
                ')' => break,
                '/' => slash = Some(at),
                _ if slash.is_none() => body += length.min(2) as i32,
                _ => above += length.min(2) as i32,
            }
            at += length;
        }
        let (body, above) = (body / 2, above / 2);
        let axis = pen.axis();
        let room = pen.style.cells()[axis] as f32 - (body as f32 + (pen.along / 2.0).floor());
        if !pen.is_line_empty() && (!pen.vertical && room <= 1.0 || pen.vertical && room < 0.0) {
            self.new_line(pen);
        }

        let mut ruby = pen.clone();
        let mut margin = 0;
        if let Some(size) = self.rules.ruby {
            let size = size.unwrap_or(pen.style.size.map(|v| v / 2));
            let (mut x, mut y) = self.position(pen);
            if pen.vertical {
                x = x.saturating_add(pen.style.size[0]);
            } else {
                y = y.saturating_sub(size[1]);
            }
            let style = Style {
                x,
                y,
                extent: Extent::Cells(1000, 1),
                size,
                space: [0, 0],
                ..pen.style.clone()
            };
            let mut style = style.bounded();
            if pen.vertical {
                style.extent = Extent::Cells(1, 1000);
            }
            let pitch = pen.style.pitch()[axis];
            if self.rules.encoding == Encoding::Utf8 {
                let spare = body * pitch - above * style.size[axis];
                if spare <= 0 {
                    margin = (1 - spare) / 2;
                } else if above > 0 {
                    let side = (spare + above) / (above * 2);
                    *[&mut style.x, &mut style.y][axis] += side;
                    style.space[axis] = side * 2;
                }
            } else if above > 0 {
                // Fitted to the places where NScripter 3.07 puts ruby. ONScripter spreads it
                // a little differently.
                let missing = above * style.size[axis] - body * pen.style.size[axis];
                margin = missing.max(0) / 2;
                let below = body * pitch + margin * 2;
                let step = (below * 2 + pitch) / (above * 2 + 1);
                style.space[axis] = step - style.size[axis];
                *[&mut style.x, &mut style.y][axis] += style.space[axis] / 2;
            }
            ruby = Pen {
                vertical: pen.vertical,
                face: pen.face,
                ..Pen::new(style)
            };
            pen.offset += margin;
        }
        let start = slash.map_or(at, |s| s + 1);
        OpenRuby {
            text: start..at,
            next: (at + 1).min(text.len()),
            pen: ruby,
            margin,
        }
    }

    /// Draws a string without waits, as for menus and sprites.
    pub fn put_string_grid(
        &mut self,
        mut target: Option<&mut Surface>,
        pen: &mut Pen,
        mut text: &[u8],
        backslash_breaks: bool,
    ) {
        let utf8 = self.rules.encoding == Encoding::Utf8;
        let mut skip_spaces = !utf8;
        while let Some((ch, length)) = self.rules.decode(text) {
            match ch {
                ' ' if skip_spaces => {}
                '`' if !utf8 => skip_spaces = false,
                '^' if utf8 => {}
                '\n' => self.new_line(pen),
                '\\' if backslash_breaks => self.new_line(pen),
                '~' if utf8 => {
                    text = &text[self.toggle_style(pen, text)..];
                    continue;
                }
                _ => {
                    if length > 1 && self.must_wrap_kinsoku(pen, text) {
                        self.wrap_grid(pen);
                    }
                    self.put_grid(target.as_deref_mut(), pen, ch, length);
                }
            }
            text = &text[length..];
        }
    }

    /// Reads `~i~`, `~b~` or both together, and returns the length.
    pub fn toggle_style(&self, pen: &mut Pen, text: &[u8]) -> usize {
        for (i, b) in text.iter().enumerate().skip(1) {
            match b {
                b'i' => pen.face ^= 1,
                b'b' => pen.face ^= 2,
                b'~' => return i + 1,
                b'\n' => return i,
                _ => {}
            }
        }
        text.len()
    }
}
