// SPDX-License-Identifier: GPL-2.0-or-later
// Ported from Ponscripter (Fontinfo.cpp, encoding.cpp, PonscripterLabel.cpp and
// PonscripterLabel_text.cpp), Copyright (c) 2006-2009 Peter Jolly, based on ONScripter,
// Copyright (c) 2001-2006 Ogapee. All rights reserved.

//! Ponscripter's layout: proportional fonts, with line breaks between words.

use nscript_render::Surface;
use swash::text::Codepoint;

use crate::pen::{Painter, Pen};

/// Replaces `~tags~` by codes from 0x10 to 0x1f, which text itself never contains. Numbers
/// follow as two bytes of seven bits, with the top bit set.
pub(crate) fn translate_tags(text: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len());
    let mut at = 0;
    while let Some(&b) = text.get(at) {
        at += 1;
        if b != b'~' {
            if !(0x10..0x20).contains(&b) {
                out.push(b);
            }
            continue;
        }
        if text.get(at) == Some(&b'~') {
            out.push(b'~');
            at += 1;
            continue;
        }
        while let Some(&tag) = text.get(at) {
            at += 1;
            let sign = match (tag, text.get(at)) {
                (b'x' | b'y', Some(&sign @ (b'+' | b'-'))) => {
                    at += 1;
                    Some(sign)
                }
                _ => None,
            };
            let mut number = |code: u8, scale: i32, base: i32| {
                let mut value = 0i32;
                while let Some(digit @ b'0'..=b'9') = text.get(at) {
                    value = (value * 10 + i32::from(digit - b'0')).min(9999);
                    at += 1;
                }
                let value = (value * scale + base).clamp(0, 0x3fff);
                out.extend([code, 0x80 | (value & 0x7f) as u8, 0x80 | (value >> 7) as u8]);
            };
            match (tag, sign) {
                (b'~', _) => break,
                (b'd', _) => out.push(0x10),
                (b'r', _) => out.push(0x11),
                (b'i', _) => out.push(0x12),
                (b't', _) => out.push(0x13),
                (b'b', _) => out.push(0x14),
                (b'f', _) => out.push(0x15),
                (b's', _) => out.push(0x16),
                (b'=', _) => number(0x17, 1, 0),
                (b'+', _) => number(0x18, 1, 8192),
                (b'-', _) => number(0x18, -1, 8192),
                (b'%', _) => number(0x19, 1, 0),
                (b'x', Some(b'-')) => number(0x1a, -1, 8192),
                (b'x', Some(_)) => number(0x1a, 1, 8192),
                (b'x', None) => number(0x1b, 1, 0),
                (b'y', Some(b'-')) => number(0x1c, -1, 8192),
                (b'y', Some(_)) => number(0x1c, 1, 8192),
                (b'y', None) => number(0x1d, 1, 0),
                (b'c', _) => number(0x1e, 1, 0),
                (b'n', _) => out.extend([0x1f, 0x10]),
                (b'u', _) => out.extend([0x1f, 0x11]),
                _ => {}
            }
        }
    }
    out
}

/// Length of `!s20`, `!sd`, `!w100` or `!d100` at the start of `text`, or 0.
fn wait_len(text: &[u8]) -> usize {
    match text {
        [b'!', b's', b'd', ..] => 3,
        [b'!', b's' | b'w' | b'd', rest @ ..] => {
            2 + rest.iter().take_while(|b| b.is_ascii_digit()).count()
        }
        _ => 0,
    }
}

/// Reads `#RRGGBB`.
pub(crate) fn parse_color(text: &[u8]) -> Option<u32> {
    let digits = text.strip_prefix(b"#")?.get(..6)?;
    let mut value = 0;
    for &digit in digits {
        value = value << 4 | char::from(digit).to_digit(16)?;
    }
    Some(value)
}

impl Painter {
    /// The next character with ligatures applied, and its length in bytes.
    pub fn decode_ligature(&self, pen: &Pen, text: &[u8]) -> Option<(char, usize)> {
        let mut skipped = 0;
        let mut text = text;
        loop {
            match text {
                [b'|', b'|', ..] => return Some(('|', skipped + 2)),
                // These two only keep ligatures apart.
                [b'|', rest @ ..] if !rest.is_empty() => {
                    skipped += 1;
                    text = rest;
                }
                [0xe2, 0x80, 0x8c, rest @ ..] if !rest.is_empty() => {
                    skipped += 3;
                    text = rest;
                }
                _ => break,
            }
        }
        let face = self.look(pen).face;
        let ligature = self
            .rules
            .ligatures
            .find(text, |ch| self.fonts.has(face, ch));
        let (ch, length) = ligature.or_else(|| self.rules.decode(text))?;
        Some((ch, skipped + length))
    }

    /// Applies the code at the start of `text`, if there is one, and returns its length.
    pub fn apply_code(&self, pen: &mut Pen, text: &[u8]) -> Option<usize> {
        let code = *text.first()?;
        let number = || match text {
            [_, low, high, ..] => i32::from(low & 0x7f) | i32::from(high & 0x7f) << 7,
            _ => 0,
        };
        let base = pen.style.size[0].max(pen.style.size[1]);
        match code {
            0x10 => pen.face = 0,
            0x11 => pen.face &= !1,
            0x12 => pen.face ^= 1,
            0x13 => pen.face &= !2,
            0x14 => pen.face ^= 2,
            0x15 => pen.face &= !4,
            0x16 => pen.face ^= 4,
            0x17 => pen.inline_size = number(),
            0x18 => pen.inline_size = (self.look(pen).size + number() - 8192).max(1),
            0x19 => pen.inline_size = base * number() / 100,
            0x1a => pen.along += (number() - 8192) as f32,
            0x1b => pen.along = number() as f32,
            0x1c => pen.across = pen.across.saturating_add(number() - 8192),
            0x1d => pen.across = number(),
            0x1e => pen.face = number() as u8 & 7,
            0x1f if text.get(1) == Some(&0x10) => pen.indent = pen.along,
            0x1f => pen.indent = 0.0,
            _ => return None,
        }
        let length = match code {
            0x10..0x17 => 1,
            0x1f => 2,
            _ => 3,
        };
        Some(length.min(text.len()))
    }

    fn advance_pons(&self, pen: &Pen, ch: char) -> f32 {
        self.fonts.advance(self.look(pen), ch).floor() + pen.style.space[0] as f32
    }

    fn has_room(&self, pen: &Pen, width: f32) -> bool {
        pen.along + width <= pen.style.pixels()[0] as f32
    }

    /// Draws a character and moves on.
    pub fn put_pons(&mut self, target: Option<&mut Surface>, pen: &mut Pen, ch: char) {
        let advance = self.advance_pons(pen, ch);
        // Accents go on top of the character before them.
        if ch.combining_class() != 0 {
            pen.along -= advance;
        }
        if !self.has_room(pen, advance) {
            self.new_line(pen);
        }
        if let Some(target) = target {
            let (x, y) = self.position(pen);
            self.draw(target, pen, ch, x, y);
        }
        pen.along += advance;
    }

    /// Indents the page if it begins with one of the characters for that.
    pub fn set_indent(&self, pen: &mut Pen, text: &[u8]) {
        let first = self.decode_ligature(pen, text).map(|(ch, _)| ch);
        pen.indent = match first {
            Some(ch) if self.rules.indent_chars.contains(&ch) => self.advance_pons(pen, ch),
            _ => 0.0,
        };
    }

    /// Whether to break the line before `text[at..]`, because it starts with a break
    /// character and the word after that does not fit.
    pub fn must_wrap_pons(&self, pen: &Pen, text: &[u8], at: usize) -> bool {
        let breaks = |ch: &char| self.rules.break_chars.contains(ch);
        let Some((first, length)) = self.decode_ligature(pen, &text[at..]) else {
            return false;
        };
        if !breaks(&first) {
            return false;
        }
        let mut width = self.advance_pons(pen, first);
        let mut rest = &text[at + length..];
        let mut pen = pen.clone();
        while let Some((ch, length)) = self.decode_ligature(&pen, rest) {
            let mut looking = pen.clone();
            if let Some(length) = self.apply_code(&mut looking, rest) {
                // Only the look matters here, not where the code moves the pen.
                (pen.face, pen.inline_size) = (looking.face, looking.inline_size);
                rest = &rest[length..];
                continue;
            }
            let command = match parse_color(rest) {
                Some(_) => 7,
                None => wait_len(rest),
            };
            if command > 0 {
                rest = &rest[command..];
                continue;
            }
            if matches!(ch, '\n' | '@' | '\\') || breaks(&ch) {
                break;
            }
            width += self.advance_pons(&pen, ch);
            rest = &rest[length..];
        }
        if at >= 5 && follows_punctuation(&text[..at]) {
            // A short word that begins a sentence should not be left alone at the end of a
            // line, so it counts as four letters.
            width = width.max(self.fonts.advance(self.look(&pen), 'M').floor() * 4.0);
        }
        width > 0.0 && !self.has_room(&pen, width)
    }

    /// Draws a string without waits, as for menus and sprites. Returns how far right it got.
    pub fn put_string_pons(
        &mut self,
        mut target: Option<&mut Surface>,
        pen: &mut Pen,
        text: &[u8],
        backslash_breaks: bool,
    ) -> f32 {
        let text = translate_tags(text);
        let mut text = &text[..];
        let mut widest = pen.along;
        let mut skip_spaces = true;
        while !text.is_empty() {
            if let Some(length) = self.apply_code(pen, text) {
                text = &text[length..];
                continue;
            }
            let Some((ch, length)) = self.decode_ligature(pen, text) else {
                break;
            };
            match text[0] {
                b' ' if skip_spaces => {}
                b'^' => skip_spaces = false,
                b'\n' => self.new_line(pen),
                b'\\' if backslash_breaks => self.new_line(pen),
                _ => self.put_pons(target.as_deref_mut(), pen, ch),
            }
            widest = widest.max(pen.along);
            text = &text[length..];
        }
        widest
    }
}

fn follows_punctuation(text: &[u8]) -> bool {
    let start = text.iter().rposition(|b| b & 0xc0 != 0x80).unwrap_or(0);
    let last = std::str::from_utf8(&text[start..]).ok();
    last.is_some_and(|ch| ".．,，:：;；!！?？".contains(ch) && !ch.is_empty())
}
