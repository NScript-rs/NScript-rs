// SPDX-License-Identifier: GPL-2.0-or-later

//! The startup settings written in the comments at the top of a script.
//!
//! Ported from ScriptHandler.cpp in ogapee's ONScripter, Copyright (c) 2001-2020 Ogapee.
//!
//! One tolerant parser reads the settings of every engine. The [`HeaderStyle`] only chooses
//! which lines are read. It differs from ogapee in these ways on purpose:
//!
//! * The single letters `g`, `v`, `s` and `l` are only accepted after `$`. ogapee also takes
//!   them without it, so a comment such as `;gameid` or `;save often` would change settings.
//! * A number setting without digits changes nothing, where ogapee would set zero.
//! * A screen size with a side that is zero or larger than 16384 is ignored.

use crate::Encoding;
use crate::encoding::{is_space, skip_space};

const MAX_SIDE: u32 = 16384;

/// Which lines hold the startup settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeaderStyle {
    /// Settings are in the first comment, wherever it is (NScripter, ogapee).
    FirstComment,
    /// Settings are in the `;` lines that open the script, after blank lines (ONScripter-EN,
    /// Ponscripter, ONScripter-RU).
    LeadingLines,
}

/// The startup settings of a script.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Header {
    /// Screen width in pixels.
    pub width: u32,
    /// Screen height in pixels.
    pub height: u32,
    /// Number of variables that the script asks for. It comes from untrusted text and may be
    /// huge, so bound it before allocating.
    pub variable_count: u32,
    /// Number of the first global variable.
    pub global_start: u32,
    /// Largest number of labels, if the script sets one.
    pub label_limit: Option<u32>,
    /// Name of the save folder, in the encoding of the script.
    pub game_id: Option<Vec<u8>>,
}

impl Default for Header {
    fn default() -> Self {
        Self {
            width: 640,
            height: 480,
            variable_count: 4096,
            global_start: 200,
            label_limit: None,
            game_id: None,
        }
    }
}

impl Header {
    /// Reads the settings from a decoded script. Anything unknown keeps its default.
    pub fn parse(bytes: &[u8], encoding: Encoding, style: HeaderStyle) -> Self {
        let mut header = Self::default();
        match style {
            HeaderStyle::FirstComment => header.read_first_comment(bytes, encoding),
            HeaderStyle::LeadingLines => header.read_leading_lines(bytes),
        }
        header
    }

    fn read_first_comment(&mut self, bytes: &[u8], encoding: Encoding) {
        let mut pos = 0;
        loop {
            match bytes.get(pos) {
                None => return,
                Some(b';') => break,
                Some(&b) => pos += encoding.char_len(b),
            }
        }
        let mut lines = bytes.get(pos + 1..).unwrap_or_default().split(is_newline);
        if let Some(line) = lines.next() {
            self.read_settings(line, false);
        }
        if let Some(line) = lines.next()
            && let Some(comment) = line.get(skip_space(line, 0)..)
            && let Some(body) = comment.strip_prefix(b";")
        {
            self.read_game_id(body);
        }
    }

    fn read_leading_lines(&mut self, bytes: &[u8]) {
        let start = bytes
            .iter()
            .position(|&b| !b.is_ascii_whitespace())
            .unwrap_or(bytes.len());
        let lines = bytes.get(start..).unwrap_or_default().split(is_newline);
        for line in lines {
            if line.is_empty() || line == b"\r" {
                continue;
            }
            let Some(body) = line.strip_prefix(b";") else {
                break;
            };
            if !self.read_game_id(body) && !self.read_settings(body, true) {
                break;
            }
        }
    }

    /// Reads a `gameid NAME` comment. Returns whether the line is one.
    fn read_game_id(&mut self, body: &[u8]) -> bool {
        let Some(rest) = body
            .get(skip_space(body, 0)..)
            .and_then(|b| b.strip_prefix(b"gameid"))
        else {
            return false;
        };
        if !rest.first().is_some_and(|&b| is_space(b)) {
            return false;
        }
        let name = rest.trim_ascii();
        if self.game_id.is_none() && !name.is_empty() {
            self.game_id = Some(name.to_vec());
        }
        true
    }

    /// Reads the settings of one comment, without its `;`. Returns whether it holds any.
    ///
    /// `leading` is set for [`HeaderStyle::LeadingLines`].
    fn read_settings(&mut self, line: &[u8], leading: bool) -> bool {
        let mut pos = skip_space(line, 0);
        let config = line.get(pos) == Some(&b'$');
        if config {
            pos += 1;
        }
        let mut found = config;
        loop {
            pos = skip_space(line, pos);
            let rest = line.get(pos..).unwrap_or_default();
            let Some(&first) = rest.first() else { break };
            if rest.starts_with(b"-*-") {
                found = true;
                let inner = rest.get(3..).unwrap_or_default();
                let Some(end) = inner.windows(3).position(|w| w == b"-*-") else {
                    break;
                };
                pos = skip_space(line, pos + end + 6);
                if line.get(pos) == Some(&b',') {
                    pos += 1;
                }
                continue;
            }
            if rest.starts_with(b"mode") {
                pos += 4;
                let number = rest.get(4..).unwrap_or_default();
                let digits = number.strip_prefix(b"w").unwrap_or(number);
                found |= digits.first().is_some_and(u8::is_ascii_digit);
                let Some((len, width, height)) = screen_mode(number, leading) else {
                    break;
                };
                pos = skip_canvas(line, pos + len);
                self.set_screen(width, height);
            } else if rest.starts_with(b"value") {
                pos = skip_space(line, pos + 5);
                let Some(value) = number(line, &mut pos) else {
                    break;
                };
                self.global_start = value;
                found = true;
            } else if config && matches!(first.to_ascii_lowercase(), b'g' | b'v' | b'l') {
                pos = skip_space(line, pos + 1);
                // A negative number asks for the engine's maximum, so the default stays.
                let negative = line.get(pos) == Some(&b'-');
                if negative {
                    pos += 1;
                }
                if let Some(value) = number(line, &mut pos)
                    && !negative
                {
                    match first.to_ascii_lowercase() {
                        b'g' => self.global_start = value,
                        b'v' => self.variable_count = value,
                        _ => self.label_limit = Some(value),
                    }
                }
            } else if config && matches!(first, b's' | b'S') {
                pos += 1;
                // `S?` asks ONScripter-EN for a size that the script chooses later.
                if line.get(pos) == Some(&b'?') {
                    pos += 1;
                } else {
                    let Some(width) = number(line, &mut pos) else {
                        break;
                    };
                    while line.get(pos).is_some_and(|&b| b == b',' || is_space(b)) {
                        pos += 1;
                    }
                    let height = number(line, &mut pos).unwrap_or(0);
                    self.set_screen(width, height);
                }
            } else if first != b',' {
                break;
            }
            pos = skip_space(line, pos);
            if line.get(pos) == Some(&b',') {
                pos += 1;
            } else if !config {
                break;
            }
        }
        found
    }

    fn set_screen(&mut self, width: u32, height: u32) {
        if (1..=MAX_SIDE).contains(&width) && (1..=MAX_SIDE).contains(&height) {
            self.width = width;
            self.height = height;
        }
    }
}

/// A NUL ends the text for the C++ engines, so it ends a line here too.
fn is_newline(b: &u8) -> bool {
    *b == b'\n' || *b == 0
}

/// The length and size of the mode name at the start of `text`.
fn screen_mode(text: &[u8], leading: bool) -> Option<(usize, u32, u32)> {
    const MODES: [(&[u8], u32, u32); 9] = [
        (b"w720", 1280, 720),
        (b"1024", 1024, 768),
        (b"1280", 1280, 720),
        (b"1920", 1920, 1080),
        (b"320", 320, 240),
        (b"400", 400, 300),
        (b"480", 480, 272),
        (b"800", 800, 600),
        (b"960", 960, 600),
    ];
    // Only ONScripter-RU knows `mode640`. To NScripter it is unknown, which drops the
    // settings after it.
    let ru = (leading && text.starts_with(b"640")).then_some((3, 640, 480));
    MODES
        .iter()
        .find(|(name, ..)| text.starts_with(name))
        .map(|&(name, width, height)| (name.len(), width, height))
        .or(ru)
}

/// Skips the `@` suffix that ONScripter-RU (`@w,h`) and ONScripter-zero (`@2x`) allow after a
/// mode. The sizes in it are not used.
fn skip_canvas(line: &[u8], mut pos: usize) -> usize {
    if line.get(pos) != Some(&b'@') {
        return pos;
    }
    pos += 1;
    number(line, &mut pos);
    if line.get(pos) == Some(&b',') && line.get(pos + 1).is_some_and(u8::is_ascii_digit) {
        pos += 1;
        number(line, &mut pos);
    }
    if matches!(line.get(pos), Some(b'x' | b'X')) {
        pos += 1;
    }
    pos
}

/// Reads decimal digits, stopping at `u32::MAX`.
fn number(line: &[u8], pos: &mut usize) -> Option<u32> {
    let mut value = None;
    while let Some(&b) = line.get(*pos)
        && b.is_ascii_digit()
    {
        let digit = u32::from(b - b'0');
        value = Some(
            value
                .unwrap_or(0u32)
                .saturating_mul(10)
                .saturating_add(digit),
        );
        *pos += 1;
    }
    value
}

#[cfg(test)]
mod tests {
    use super::*;

    const STYLES: [HeaderStyle; 2] = [HeaderStyle::FirstComment, HeaderStyle::LeadingLines];

    fn parse(text: &str, style: HeaderStyle) -> Header {
        Header::parse(text.as_bytes(), Encoding::ShiftJis, style)
    }

    fn both(text: &str) -> Header {
        let header = parse(text, STYLES[0]);
        assert_eq!(header, parse(text, STYLES[1]), "{text}");
        header
    }

    fn size(text: &str) -> (u32, u32) {
        let header = both(text);
        (header.width, header.height)
    }

    #[test]
    fn defaults() {
        for text in ["", ";", "*define\ngame\n", ";$", "\n\n"] {
            assert_eq!(both(text), Header::default(), "{text}");
        }
    }

    #[test]
    fn modes() {
        for (mode, expected) in [
            ("320", (320, 240)),
            ("400", (400, 300)),
            ("480", (480, 272)),
            ("800", (800, 600)),
            ("960", (960, 600)),
            ("1024", (1024, 768)),
            ("1280", (1280, 720)),
            ("1920", (1920, 1080)),
            ("w720", (1280, 720)),
        ] {
            assert_eq!(size(&format!(";mode{mode}\n")), expected);
        }
    }

    #[test]
    fn unknown_mode_ends_the_line() {
        assert_eq!(both(";mode123,value500\n"), Header::default());
        assert_eq!(
            parse(";mode640,value500", HeaderStyle::FirstComment),
            Header::default()
        );
        assert_eq!(
            parse(";mode640,value500", HeaderStyle::LeadingLines).global_start,
            500
        );
    }

    #[test]
    fn value_and_combinations() {
        assert_eq!(both(";value500\n").global_start, 500);
        assert_eq!(both(";value 0\n").global_start, 0);
        let header = both(";mode800,value500\r\n");
        assert_eq!((header.width, header.global_start), (800, 500));
        let header = both(";value500 , mode400");
        assert_eq!((header.width, header.global_start), (400, 500));
        assert_eq!(both(";mode800 value500").global_start, 200);
        assert_eq!(both(";mode800@1280,720,value500").global_start, 500);
        assert_eq!(both(";value99999999999999999999").global_start, u32::MAX);
    }

    #[test]
    fn config_line() {
        for text in [
            ";$V2000G1000S1024,576L500\n",
            ";$v2000 g1000 s1024 576 l500\n",
            "; $ V 2000, G 1000, S1024,576, L 500",
        ] {
            let header = both(text);
            assert_eq!(
                (header.width, header.height, header.variable_count),
                (1024, 576, 2000),
                "{text}"
            );
            assert_eq!(header.global_start, 1000);
            assert_eq!(header.label_limit, Some(500));
        }
        assert_eq!(both(";$mode800 value50").global_start, 50);
        assert_eq!(both(";$S?G7").global_start, 7);
        let header = both(";$V-1G7L-2");
        assert_eq!((header.variable_count, header.label_limit), (4096, None));
        assert_eq!(header.global_start, 7);
    }

    #[test]
    fn bad_screen_sizes_are_ignored() {
        for text in [
            ";$S0,600",
            ";$S800,0",
            ";$S800",
            ";$S16385,600",
            ";$S99999999999,1",
        ] {
            assert_eq!(size(text), (640, 480), "{text}");
        }
        assert_eq!(size(";$S16384,16384"), (16384, 16384));
    }

    #[test]
    fn prose_keeps_the_defaults() {
        for text in [
            "; A game about ghosts\n",
            ";save often\n",
            ";gallery script\n",
            ";values are stored in %1\n",
            ";model of the world\n",
            ";version 2, last edit\n",
            ";large update\n;mode800 is not used",
        ] {
            let header = parse(text, HeaderStyle::LeadingLines);
            assert_eq!(header, Header::default(), "{text}");
        }
        for text in [";save often", ";gallery", ";values", ";s800,600", ";g5"] {
            assert_eq!(both(text), Header::default(), "{text}");
        }
    }

    #[test]
    fn modeline_is_skipped() {
        assert_eq!(size(";-*- coding: utf-8 -*- mode800"), (800, 600));
        assert_eq!(size(";-*- x -*-,mode800"), (800, 600));
        assert_eq!(size(";-*- mode800"), (640, 480));
        let header = parse(";-*- x -*-\n;gameid a", HeaderStyle::LeadingLines);
        assert_eq!(header.game_id.as_deref(), Some(&b"a"[..]));
    }

    #[test]
    fn game_id() {
        let header = both(";mode800\n;gameid My Game  \t\r\n;gameid other\n");
        assert_eq!(header.game_id.as_deref(), Some(&b"My Game"[..]));
        assert_eq!(header.width, 800);
        let spaced = ";mode800\n\n;gameid x";
        assert_eq!(parse(spaced, HeaderStyle::FirstComment).game_id, None);
        assert!(parse(spaced, HeaderStyle::LeadingLines).game_id.is_some());
        assert_eq!(both(";mode800\n;gameid   ").game_id, None);
    }

    #[test]
    fn styles_read_different_lines() {
        let text = "*define\nmov %0,1 ;mode800\n";
        assert_eq!(parse(text, HeaderStyle::FirstComment).width, 800);
        assert_eq!(parse(text, HeaderStyle::LeadingLines).width, 640);

        let text = "\n \n;mode800\n\n;value500\n;$V9\n;gameid x\n";
        let first = parse(text, HeaderStyle::FirstComment);
        assert_eq!((first.width, first.global_start), (800, 200));
        assert_eq!(first.game_id, None);
        let leading = parse(text, HeaderStyle::LeadingLines);
        assert_eq!((leading.global_start, leading.variable_count), (500, 9));
        assert_eq!(leading.game_id.as_deref(), Some(&b"x"[..]));

        let only_id = ";gameid x\n";
        assert_eq!(parse(only_id, HeaderStyle::FirstComment).game_id, None);
        assert!(parse(only_id, HeaderStyle::LeadingLines).game_id.is_some());
    }

    #[test]
    fn two_byte_characters_are_skipped() {
        let bytes = b"\x81;\n;mode800";
        let header = Header::parse(bytes, Encoding::ShiftJis, HeaderStyle::FirstComment);
        assert_eq!(header.width, 800);
    }

    #[test]
    fn every_prefix_parses() {
        let sample =
            b"\n;$V2000G1000S800,600L10000 -*- a -*-\n;mode800@2x,value5\n;gameid \x82\xa0\n\x81";
        for end in 0..=sample.len() {
            for style in STYLES {
                for encoding in [Encoding::ShiftJis, Encoding::Utf8] {
                    Header::parse(&sample[..end], encoding, style);
                }
            }
        }
    }
}
