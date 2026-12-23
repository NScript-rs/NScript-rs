// SPDX-License-Identifier: GPL-2.0-or-later
// Ported from ONScripter (ONScripter_file.cpp, ONScripter_file2.cpp),
// Copyright (c) 2001-2020 Ogapee. All rights reserved.
// Ported from Ponscripter (PonscripterLabel_file.cpp, PonscripterLabel_file2.cpp), a fork of
// ONScripter, Copyright (c) 2001-2007 Ogapee.

//! The order of the fields of a slot save, one description for reading and writing.

use crate::bytes::{Reader, put_int, put_string};
use crate::{Error, Frame, Limits, Result, Slot};

/// Which layout a slot save has. Versions are major * 100 + minor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    /// No magic, as NScripter and the `sav/` copies. The version names the ONScripter layout.
    Original { version: u16 },
    /// Magic `ONS`. ONScripter writes 2.08, ONScripter-EN 2.06 with the same fields.
    OnScripter { version: u16 },
    /// Magic `PNS`. Ponscripter writes 2.06, 07th's fork 2.07.
    Ponscripter { version: u16 },
}

impl Format {
    /// The newest layout without magic.
    pub const ORIGINAL: Self = Self::Original { version: 208 };
    /// The newest ONScripter layout.
    pub const ONSCRIPTER: Self = Self::OnScripter { version: 208 };
    /// ONScripter-EN's layout.
    pub const ONSCRIPTER_EN: Self = Self::OnScripter { version: 206 };
    /// Ponscripter's layout.
    pub const PONSCRIPTER: Self = Self::Ponscripter { version: 206 };
    /// The layout of 07th's Ponscripter.
    pub const PONSCRIPTER_07TH: Self = Self::Ponscripter { version: 207 };

    pub fn version(self) -> u16 {
        match self {
            Self::Original { version }
            | Self::OnScripter { version }
            | Self::Ponscripter { version } => version,
        }
    }

    fn newest(self) -> u16 {
        match self {
            Self::Ponscripter { .. } => 207,
            _ => 208,
        }
    }

    /// The first integer the engine writes.
    fn revision(self) -> i32 {
        match self {
            Self::Original { version } | Self::OnScripter { version } if version >= 208 => 2,
            _ => 1,
        }
    }
}

/// The distinct magic-less layouts, newest first. 2.06 and 2.07 look like 2.08.
const ORIGINAL_VERSIONS: [u16; 7] = [208, 205, 204, 203, 202, 201, 200];

impl Slot {
    /// Reads a slot save. The last item is the save string some games append.
    ///
    /// Without magic the layouts are tried newest first, and the first one that accounts for
    /// every byte wins.
    pub fn read(data: &[u8], limits: &Limits) -> Result<(Self, Format, Option<Vec<u8>>)> {
        type Make = fn(u16) -> Format;
        let magic: Option<(&[u8], Make)> = if let Some(rest) = data.strip_prefix(b"ONS") {
            Some((rest, |version| Format::OnScripter { version }))
        } else if let Some(rest) = data.strip_prefix(b"PNS") {
            Some((rest, |version| Format::Ponscripter { version }))
        } else {
            None
        };

        if let Some((rest, make)) = magic {
            let [major, minor, body @ ..] = rest else {
                return Err(Error::UnexpectedEof);
            };
            let version = u16::from(*major) * 100 + u16::from(*minor);
            let format = make(version);
            if !(200..=format.newest()).contains(&version) {
                return Err(Error::Version(version));
            }
            let (slot, text) = read_body(body, limits, format)?;
            return Ok((slot, format, text));
        }

        let mut first_error = None;
        for version in ORIGINAL_VERSIONS {
            let format = Format::Original { version };
            match read_body(data, limits, format) {
                Ok((slot, text)) => return Ok((slot, format, text)),
                Err(error) => {
                    first_error.get_or_insert(error);
                }
            }
        }
        Err(first_error.unwrap_or(Error::UnexpectedEof))
    }

    /// Writes the slot in `format`, with the save string if there is one.
    ///
    /// Fields that the version lacks are left out. Strings stop at their first NUL.
    pub fn write(&self, format: Format, text: Option<&[u8]>) -> Vec<u8> {
        let mut out = Vec::new();
        let magic: Option<&[u8]> = match format {
            Format::Original { .. } => None,
            Format::OnScripter { .. } => Some(b"ONS"),
            Format::Ponscripter { .. } => Some(b"PNS"),
        };
        if let Some(magic) = magic {
            let version = format.version();
            out.extend_from_slice(magic);
            out.push((version / 100) as u8);
            out.push((version % 100) as u8);
        }
        let mut io = Io::Write(out);
        // Writing changes nothing and cannot fail; the clone satisfies the shared layout.
        let mut slot = self.clone();
        slot.order_text_color(format);
        let written = layout(&mut io, &mut slot, &Limits::default(), format);
        debug_assert!(written.is_ok());
        let Io::Write(mut out) = io else {
            return Vec::new();
        };
        if let Some(text) = text {
            out.push(b'"');
            out.extend_from_slice(text);
            out.extend_from_slice(b"\"*");
        }
        out
    }
}

impl Slot {
    /// NScripter keeps the text colour as red, blue, green, unlike ONScripter. Files without
    /// magic can be from either, and differ in the first of `before_button_image`.
    fn order_text_color(&mut self, format: Format) {
        let is_nscripter = self.unknown.before_button_image[0] != 1;
        if matches!(format, Format::Original { .. }) && is_nscripter {
            self.text_color.swap(1, 2);
        }
    }
}

fn read_body(data: &[u8], limits: &Limits, format: Format) -> Result<(Slot, Option<Vec<u8>>)> {
    let mut io = Io::Read(Reader::new(data));
    let mut slot = Slot::empty();
    // What an old version lacks still gets its full length.
    let lacking = Limits {
        global_border: 0,
        sprites: 0,
        sprites_ex: if format.version() < 204 {
            limits.sprites_ex
        } else {
            0
        },
        params: 0,
        array_elements: if format.version() < 202 {
            limits.array_elements
        } else {
            0
        },
    };
    let full = Slot::new(&lacking, format);
    slot.sprites_ex = full.sprites_ex;
    slot.arrays = full.arrays;
    layout(&mut io, &mut slot, limits, format)?;
    let Io::Read(reader) = io else {
        return Err(Error::Malformed("not reading"));
    };
    slot.order_text_color(format);
    // A file without tags gets an empty one for each page, as ONScripter would write them.
    if matches!(format, Format::Ponscripter { .. }) || format.version() < 205 {
        slot.page_tags = vec![Vec::new(); slot.text_pages.len()];
    }
    let text = match reader.rest() {
        [] => None,
        [b'"', text @ .., b'"', b'*'] => Some(text.to_vec()),
        _ => return Err(Error::TrailingData),
    };
    Ok((slot, text))
}

enum Io<'a> {
    Read(Reader<'a>),
    Write(Vec<u8>),
}

impl Io<'_> {
    fn int(&mut self, value: &mut i32) -> Result<()> {
        match self {
            Self::Read(reader) => *value = reader.int()?,
            Self::Write(out) => put_int(out, *value),
        }
        Ok(())
    }

    fn ints(&mut self, values: &mut [i32]) -> Result<()> {
        values.iter_mut().try_for_each(|value| self.int(value))
    }

    fn byte(&mut self, value: &mut u8) -> Result<()> {
        match self {
            Self::Read(reader) => *value = reader.byte()?,
            Self::Write(out) => out.push(*value),
        }
        Ok(())
    }

    /// Three bytes held as red, green, blue and stored the other way round.
    fn bgr(&mut self, color: &mut [u8; 3]) -> Result<()> {
        color.iter_mut().rev().try_for_each(|c| self.byte(c))
    }

    fn string(&mut self, value: &mut Vec<u8>) -> Result<()> {
        match self {
            Self::Read(reader) => *value = reader.string()?,
            Self::Write(out) => put_string(out, value),
        }
        Ok(())
    }

    /// A count or position, which may not be negative.
    fn count(&mut self, value: &mut u32) -> Result<()> {
        let mut int = i32::try_from(*value).unwrap_or(i32::MAX);
        self.int(&mut int)?;
        *value = u32::try_from(int).map_err(|_| Error::Negative)?;
        Ok(())
    }

    /// A list whose length is known beforehand. Writing takes the list as it is.
    fn list<T: Default>(
        &mut self,
        list: &mut Vec<T>,
        len: usize,
        mut item: impl FnMut(&mut Self, &mut T) -> Result<()>,
    ) -> Result<()> {
        if let Self::Read(_) = self {
            list.clear();
            // Grows only as items are read, whatever `len` claims.
            for _ in 0..len {
                let mut value = T::default();
                item(self, &mut value)?;
                list.push(value);
            }
            Ok(())
        } else {
            list.iter_mut().try_for_each(|value| item(self, value))
        }
    }

    /// A list preceded by its length.
    fn counted<T: Default>(
        &mut self,
        list: &mut Vec<T>,
        item: impl FnMut(&mut Self, &mut T) -> Result<()>,
    ) -> Result<()> {
        let mut len = u32::try_from(list.len()).unwrap_or(u32::MAX);
        self.count(&mut len)?;
        self.list(list, len as usize, item)
    }
}

fn layout(io: &mut Io, s: &mut Slot, limits: &Limits, format: Format) -> Result<()> {
    let version = format.version();
    let ponscripter = matches!(format, Format::Ponscripter { .. });

    let usual = format.revision();
    let mut revision = s.unknown.revision.unwrap_or(usual);
    io.int(&mut revision)?;
    s.unknown.revision = (revision != usual).then_some(revision);

    if ponscripter {
        if version >= 206 {
            // The length of Ponscripter's block, the encoding included.
            let mut len = u32::try_from(s.unknown.ponscripter_extra.len() + 1).unwrap_or(u32::MAX);
            io.count(&mut len)?;
            if len == 0 {
                return Err(Error::Malformed("empty Ponscripter block"));
            }
            io.int(&mut s.ponscripter_encoding)?;
            io.list(&mut s.unknown.ponscripter_extra, len as usize - 1, Io::int)?;
        } else {
            io.int(&mut s.ponscripter_encoding)?;
        }
    }

    io.int(&mut s.bold)?;
    io.int(&mut s.shadow)?;
    io.int(&mut s.unknown.after_font_style)?;
    io.int(&mut s.rmode)?;
    io.ints(&mut s.text_color)?;
    for cursor in &mut s.cursors {
        io.string(&mut cursor.image)?;
    }
    io.int(&mut s.window_effect)?;
    io.int(&mut s.window_effect_duration)?;
    io.string(&mut s.window_effect_image)?;

    io.int(&mut s.text_x)?;
    io.int(&mut s.text_y)?;
    io.ints(&mut s.text_area)?;
    io.ints(&mut s.font_size)?;
    io.ints(&mut s.pitch)?;
    io.bgr(&mut s.window_color)?;
    io.byte(&mut s.window_alpha)?;
    io.int(&mut s.text_speed_wait)?;
    io.ints(&mut s.window_rect)?;
    io.string(&mut s.window_image)?;

    for cursor in &mut s.cursors {
        io.int(&mut cursor.relative)?;
    }
    for cursor in &mut s.cursors {
        io.int(&mut cursor.x)?;
    }
    for cursor in &mut s.cursors {
        io.int(&mut cursor.y)?;
    }

    io.string(&mut s.background)?;
    for portrait in &mut s.portraits {
        io.string(&mut portrait.image)?;
    }
    for portrait in &mut s.portraits {
        io.int(&mut portrait.x)?;
    }
    for portrait in &mut s.portraits {
        io.int(&mut portrait.y)?;
    }
    io.ints(&mut s.unknown.after_portraits)?;
    if version >= 203 {
        io.ints(&mut s.unknown.before_sprites)?;
    }

    io.list(&mut s.sprites, limits.sprites, |io, sprite| {
        io.string(&mut sprite.image)?;
        io.int(&mut sprite.x)?;
        io.int(&mut sprite.y)?;
        io.int(&mut sprite.visible)?;
        io.int(&mut sprite.cell)?;
        if version >= 203 {
            io.int(&mut sprite.alpha)?;
        }
        Ok(())
    })?;
    io.list(
        &mut s.variables,
        limits.global_border,
        |io, (number, string)| {
            io.int(number)?;
            io.string(string)
        },
    )?;

    call_stack(io, s, ponscripter)?;

    io.int(&mut s.monochrome)?;
    for component in s.monochrome_color.iter_mut().rev() {
        io.int(component)?;
    }
    io.int(&mut s.negative)?;

    io.string(&mut s.midi)?;
    io.string(&mut s.wave)?;
    io.int(&mut s.cd_track)?;
    io.int(&mut s.midi_loop)?;
    io.int(&mut s.wave_loop)?;
    io.int(&mut s.cd_loop)?;
    io.int(&mut s.music_loop)?;
    io.int(&mut s.mp3_save)?;
    io.string(&mut s.music)?;

    io.int(&mut s.erase_window)?;
    io.int(&mut s.unknown.after_erase_window)?;

    // A used and an unused entry take the same room.
    io.list(&mut s.bars, limits.params, |io, bar| {
        io.int(&mut bar.value)?;
        io.int(&mut bar.x)?;
        io.int(&mut bar.y)?;
        io.int(&mut bar.width)?;
        io.int(&mut bar.height)?;
        io.int(&mut bar.max)?;
        io.bgr(&mut bar.color)?;
        io.byte(&mut bar.unknown)
    })?;
    io.list(&mut s.numbers, limits.params, |io, number| {
        io.int(&mut number.value)?;
        io.int(&mut number.x)?;
        io.int(&mut number.y)?;
        io.ints(&mut number.font_size)?;
        io.bgr(&mut number.color)?;
        io.byte(&mut number.unknown)
    })?;

    io.ints(&mut s.unknown.before_button_image)?;
    io.string(&mut s.button_image)?;
    if version >= 202 {
        io.list(&mut s.arrays, limits.array_elements, Io::int)?;
    }

    io.int(&mut s.unknown.after_arrays)?;
    io.byte(&mut s.erase_window_hide)?;
    for byte in &mut s.unknown.after_erase_window_hide {
        io.byte(byte)?;
    }
    for name in &mut s.loop_bgm {
        io.string(name)?;
    }

    if !ponscripter && version >= 201 {
        io.int(&mut s.ruby_on)?;
        io.ints(&mut s.ruby_size)?;
        io.string(&mut s.ruby_font)?;
    }

    if version >= 204 {
        io.int(&mut s.unknown.before_sprites_ex)?;
        io.list(&mut s.sprites_ex, limits.sprites_ex, |io, sprite| {
            io.string(&mut sprite.image)?;
            io.int(&mut sprite.x)?;
            io.int(&mut sprite.y)?;
            io.ints(&mut sprite.scale)?;
            io.int(&mut sprite.rotation)?;
            io.int(&mut sprite.visible)?;
            io.int(&mut sprite.alpha)?;
            io.int(&mut sprite.blend)
        })?;
        if ponscripter {
            io.ints(&mut s.unknown.ponscripter_after_sprites_ex)?;
        } else {
            for (index, value) in s.unknown.after_sprites_ex.iter_mut().enumerate() {
                if index != 2 || version >= 205 {
                    io.int(value)?;
                }
            }
            if version >= 205 {
                io.byte(&mut s.unknown.after_sprites_ex_byte)?;
            }
        }
    }

    if !ponscripter && version >= 206 {
        io.int(&mut s.unknown.before_human_pos)?;
        io.ints(&mut s.human_pos)?;
        io.int(&mut s.underline)?;
    }

    pages(io, &mut s.text_pages, &mut s.unknown.page_bytes, version, 0)?;
    if ponscripter {
        let first = s.text_pages.len();
        pages(
            io,
            &mut s.second_text_pages,
            &mut s.unknown.page_bytes,
            version,
            first,
        )?;
        if version >= 204 {
            io.ints(&mut s.unknown.ponscripter_after_pages)?;
        }
        // 07th's addition sits after the pages.
        if version >= 207 {
            io.ints(&mut s.human_pos)?;
            io.int(&mut s.underline)?;
        }
    } else if version >= 205 {
        io.counted(&mut s.page_tags, Io::string)?;
    } else if version >= 204 {
        io.ints(&mut s.unknown.after_pages)?;
    }

    io.count(&mut s.line)?;
    io.count(&mut s.command)
}

/// The text pages. In 2.03 each has one more byte, kept in `bytes` from `first` on.
fn pages(
    io: &mut Io,
    pages: &mut Vec<Vec<u8>>,
    bytes: &mut Vec<u8>,
    version: u16,
    first: usize,
) -> Result<()> {
    let mut index = first;
    io.counted(pages, |io, page| {
        io.string(page)?;
        if version == 203 {
            let mut byte = bytes.get(index).copied().unwrap_or(0);
            io.byte(&mut byte)?;
            if index == bytes.len() {
                bytes.push(byte);
            }
            index += 1;
        }
        Ok(())
    })
}

fn call_stack(io: &mut Io, s: &mut Slot, ponscripter: bool) -> Result<()> {
    match io {
        Io::Read(reader) => {
            let count = reader.int()?;
            s.unknown.ponscripter_old_stack = ponscripter && count > 0;
            s.call_stack = if count >= 0 {
                read_words(reader, count.unsigned_abs())?
            } else if ponscripter {
                read_frames(reader, count.unsigned_abs())?
            } else {
                return Err(Error::Negative);
            };
        }
        Io::Write(out) => {
            if ponscripter && !s.unknown.ponscripter_old_stack {
                write_frames(out, &s.call_stack);
            } else {
                write_words(out, &s.call_stack);
            }
        }
    }
    Ok(())
}

/// ONScripter's stack: words, told apart from the end. A positive last word is a call, else it
/// ends the four words of a `for`.
fn read_words(reader: &mut Reader, count: u32) -> Result<Vec<Frame>> {
    let mut words = Vec::new();
    for _ in 0..count {
        words.push(reader.int()?);
    }
    let mut frames = Vec::new();
    let mut rest = words.as_slice();
    while let Some((&last, before)) = rest.split_last() {
        if last > 0 {
            frames.push(Frame::Call { offset: last });
            rest = before;
        } else {
            let (before, &[variable, limit, step]) = before
                .split_last_chunk()
                .ok_or(Error::Malformed("broken for frame"))?;
            frames.push(Frame::For {
                variable,
                limit,
                step,
                offset: last.wrapping_neg(),
            });
            rest = before;
        }
    }
    frames.reverse();
    Ok(frames)
}

fn write_words(out: &mut Vec<u8>, frames: &[Frame]) {
    let mut words = Vec::new();
    for frame in frames {
        match *frame {
            Frame::Call { offset } | Frame::TextGosub { offset, .. } => words.push(offset),
            Frame::For {
                variable,
                limit,
                step,
                offset,
            } => words.extend([variable, limit, step, offset.wrapping_neg()]),
        }
    }
    put_int(out, i32::try_from(words.len()).unwrap_or(i32::MAX));
    for word in words {
        put_int(out, word);
    }
}

/// Ponscripter's stack: each frame is its kind, its offset and what the kind adds.
fn read_frames(reader: &mut Reader, count: u32) -> Result<Vec<Frame>> {
    let mut frames = Vec::new();
    for _ in 0..count {
        let kind = reader.int()?;
        let offset = reader.int()?;
        frames.push(match kind {
            0 => Frame::Call { offset },
            1 => Frame::For {
                offset,
                variable: reader.int()?,
                limit: reader.int()?,
                step: reader.int()?,
            },
            2 => Frame::TextGosub {
                offset,
                to: reader.int()?,
            },
            _ => return Err(Error::Malformed("unknown call frame")),
        });
    }
    Ok(frames)
}

fn write_frames(out: &mut Vec<u8>, frames: &[Frame]) {
    let count = i32::try_from(frames.len()).unwrap_or(i32::MAX);
    put_int(out, -count);
    for frame in frames {
        let words: &[i32] = match *frame {
            Frame::Call { offset } => &[0, offset],
            Frame::For {
                variable,
                limit,
                step,
                offset,
            } => &[1, offset, variable, limit, step],
            Frame::TextGosub { offset, to } => &[2, offset, to],
        };
        for &word in words {
            put_int(out, word);
        }
    }
}

#[cfg(test)]
mod tests;
