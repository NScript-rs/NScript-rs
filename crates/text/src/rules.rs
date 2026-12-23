// SPDX-License-Identifier: GPL-2.0-or-later
// Ligatures ported from Ponscripter (encoding.cpp), Copyright (c) 2006-2008 Peter Jolly.
// Default line-break characters from ONScripter (ScriptParser.h), Copyright (c) 2001-2020
// Ogapee. All rights reserved.

use nscript_script::Encoding;

/// How characters are placed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Layout {
    /// NScripter and ONScripter. Characters sit in a grid, except that UTF-8 text uses the
    /// widths of the font.
    #[default]
    Grid,
    /// Ponscripter. Positions are in pixels and lines break between words.
    Ponscripter,
}

/// The size of ruby characters set by `rubyon`. `None` is half the size of the text.
pub type RubySize = Option<[i32; 2]>;

/// Settings that stay the same from window to window.
#[derive(Debug, Clone)]
pub struct Rules {
    pub encoding: Encoding,
    pub layout: Layout,
    /// `clickstr`: characters after which text waits for a click.
    pub click_chars: Vec<char>,
    /// `clickstr`: if this many lines or fewer are left, those characters start a new page.
    pub click_page_lines: i32,
    /// `kinsoku`: whether the next two lists are used.
    pub kinsoku: bool,
    /// Characters that must not begin a line.
    pub no_line_start: Vec<char>,
    /// Characters that must not end a line.
    pub no_line_end: Vec<char>,
    /// `rubyon` and `rubyoff`. Without ruby, only the main text is shown.
    pub ruby: Option<RubySize>,
    /// `indent`: full-width spaces at the start of a line that was broken.
    pub indent: i32,
    /// Ponscripter: characters before which a line may break.
    pub break_chars: Vec<char>,
    /// Ponscripter: characters that indent the page if they begin it.
    pub indent_chars: Vec<char>,
    /// Ponscripter: `h_fontstyle`, the style number that text starts with. 1 is italic, 2 bold and
    /// 4 sans serif.
    pub default_face: u8,
    /// Ponscripter: sequences shown as one character.
    pub ligatures: Ligatures,
}

/// The `kinsoku` lists used until the script sets its own: characters that must not begin a
/// line, and characters that must not end one.
pub fn kinsoku_default() -> (Vec<char>, Vec<char>) {
    (
        "」』）］｝、。，．・？！ヽヾゝゞ々ー".chars().collect(),
        "「『（［｛".chars().collect(),
    )
}

impl Rules {
    pub fn new(encoding: Encoding, layout: Layout) -> Self {
        let (no_line_start, no_line_end) = kinsoku_default();
        Self {
            encoding,
            layout,
            click_chars: Vec::new(),
            click_page_lines: 0,
            kinsoku: true,
            no_line_start,
            no_line_end,
            ruby: None,
            indent: 0,
            break_chars: vec![' '],
            indent_chars: Vec::new(),
            default_face: 0,
            ligatures: Ligatures::default(),
        }
    }

    /// The first character and its length in bytes. `None` at the end.
    pub(crate) fn decode(&self, text: &[u8]) -> Option<(char, usize)> {
        let length = self.encoding.char_len(*text.first()?).min(text.len());
        let bytes = &text[..length];
        let codec = match self.encoding {
            Encoding::ShiftJis => encoding_rs::SHIFT_JIS,
            Encoding::Gbk => encoding_rs::GBK,
            Encoding::Utf8 => encoding_rs::UTF_8,
        };
        let (decoded, _) = codec.decode_without_bom_handling(bytes);
        let mut chars = decoded.chars();
        let ch = match (chars.next(), chars.next()) {
            (Some(ch), None) => ch,
            _ => char::REPLACEMENT_CHARACTER,
        };
        Some((ch, length))
    }

    /// Length of the click character at the start of `text`, or 0. Of several in a row only
    /// the last one counts, so that a closing bracket after a full stop is not left behind.
    pub(crate) fn click_len(&self, text: &[u8], ignore_next: bool) -> usize {
        match self.decode(text) {
            Some(('@' | '\\', _)) => 1,
            Some((ch, length)) if self.click_chars.contains(&ch) => {
                if !ignore_next && self.click_len(&text[length..], true) > 0 {
                    0
                } else {
                    length
                }
            }
            _ => 0,
        }
    }
}

/// Sequences that Ponscripter shows as one character, if the font has it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ligatures(Vec<(Vec<u8>, char)>);

const BASIC: &[(&str, char)] = &[
    ("`", '\u{2018}'),
    ("``", '\u{201c}'),
    ("'", '\u{2019}'),
    ("''", '\u{201d}'),
];
const PUNCTUATION: &[(&str, char)] = &[
    ("...", '\u{2026}'),
    ("--", '\u{2013}'),
    ("---", '\u{2014}'),
    ("(c)", '\u{a9}'),
    ("(r)", '\u{ae}'),
    ("(tm)", '\u{2122}'),
    ("++", '\u{2020}'),
    ("+++", '\u{2021}'),
    ("**", '\u{2022}'),
    ("%_", '\u{a0}'),
    ("%.", '\u{2009}'),
    ("%-", '\u{2011}'),
];
const F_LIGATURES: &[(&str, char)] = &[
    ("ff", '\u{fb00}'),
    ("fi", '\u{fb01}'),
    ("fl", '\u{fb02}'),
    ("ffi", '\u{fb03}'),
    ("ffl", '\u{fb04}'),
];
const SPECIALS: &[(&str, char)] = &[
    ("#@", '@'),
    ("#/", '/'),
    ("#\\", '\\'),
    ("#_", '_'),
    ("#^", '^'),
    ("#`", '`'),
    ("#!", '!'),
    ("##", '#'),
];

impl Default for Ligatures {
    fn default() -> Self {
        let mut ligatures = Self::none();
        ligatures.add_set("default");
        ligatures
    }
}

impl Ligatures {
    pub fn none() -> Self {
        Self(Vec::new())
    }

    /// Adds one of the sets that `h_ligate` knows by name, or empties the list for `none`.
    /// Returns whether the name is known.
    pub fn add_set(&mut self, name: &str) -> bool {
        let sets: &[&[(&str, char)]] = match name {
            "none" => {
                self.0.clear();
                &[]
            }
            "all" => &[BASIC, PUNCTUATION, F_LIGATURES, SPECIALS],
            "default" => &[BASIC, SPECIALS],
            "basic" => &[BASIC],
            "punctuation" => &[PUNCTUATION],
            "f_ligatures" => &[F_LIGATURES],
            "specials" => &[SPECIALS],
            _ => return false,
        };
        for (sequence, ch) in sets.iter().copied().flatten() {
            self.add(sequence.as_bytes(), *ch);
        }
        true
    }

    pub fn add(&mut self, sequence: &[u8], ch: char) {
        self.remove(sequence);
        if !sequence.is_empty() {
            self.0.push((sequence.to_vec(), ch));
        }
    }

    pub fn remove(&mut self, sequence: &[u8]) {
        self.0.retain(|(s, _)| s != sequence);
    }

    /// The longest sequence that `text` starts with and `has` accepts.
    pub(crate) fn find(&self, text: &[u8], has: impl Fn(char) -> bool) -> Option<(char, usize)> {
        self.0
            .iter()
            .filter(|(s, ch)| text.starts_with(s) && has(*ch))
            .max_by_key(|(s, _)| s.len())
            .map(|(s, ch)| (*ch, s.len()))
    }
}
