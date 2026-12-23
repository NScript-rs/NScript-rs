// SPDX-License-Identifier: GPL-2.0-or-later

/// The character encoding of the script text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Encoding {
    #[default]
    ShiftJis,
    Utf8,
}

impl Encoding {
    /// Length in bytes of the character that starts with `lead`.
    ///
    /// Like ONScripter, Shift-JIS treats every byte from 0x80 to 0x9F and from 0xE0 as a lead
    /// byte. The result may run past the end of the text, so callers must clamp it.
    pub fn char_len(self, lead: u8) -> usize {
        match (self, lead) {
            (Self::ShiftJis, 0x80..=0x9f | 0xe0..=0xff) => 2,
            (Self::Utf8, 0xc0..=0xdf) => 2,
            (Self::Utf8, 0xe0..=0xef) => 3,
            (Self::Utf8, 0xf0..=0xf7) => 4,
            _ => 1,
        }
    }
}

pub(crate) fn is_space(b: u8) -> bool {
    b == b' ' || b == b'\t'
}

/// First position at or after `pos` that is not a space or tab.
pub(crate) fn skip_space(bytes: &[u8], mut pos: usize) -> usize {
    while bytes.get(pos).is_some_and(|&b| is_space(b)) {
        pos += 1;
    }
    pos
}

pub(crate) fn is_name_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_'
}

pub(crate) fn is_name_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}
