// SPDX-License-Identifier: GPL-2.0-or-later

/// The character encoding of the script text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Encoding {
    #[default]
    ShiftJis,
    /// Chinese releases. The engines for them treat it like Shift-JIS with other codes.
    Gbk,
    Utf8,
}

impl Encoding {
    /// Tells GBK from Shift-JIS by which of them gives fewer impossible characters. Chinese
    /// text soon breaks the rules of Shift-JIS, and Japanese text those of GBK.
    pub fn detect(text: &[u8]) -> Self {
        if Self::ShiftJis.count_invalid(text) > Self::Gbk.count_invalid(text) {
            Self::Gbk
        } else {
            Self::ShiftJis
        }
    }

    fn count_invalid(self, mut text: &[u8]) -> usize {
        let mut invalid = 0;
        loop {
            let used = match (self, text) {
                (_, []) => return invalid,
                (_, [0..=0x7f, ..]) => 1,
                // Half-width katakana.
                (Self::ShiftJis, [0xa1..=0xdf, ..]) => 1,
                (Self::ShiftJis, [0x81..=0x9f | 0xe0..=0xfc, 0x40..=0x7e | 0x80..=0xfc, ..])
                | (Self::Gbk, [0x81..=0xfe, 0x40..=0x7e | 0x80..=0xfe, ..]) => 2,
                _ => {
                    invalid += 1;
                    1
                }
            };
            text = &text[used..];
        }
    }

    /// Length in bytes of the character that starts with `lead`.
    ///
    /// Like ONScripter, Shift-JIS treats every byte from 0x80 to 0x9F and from 0xE0 as a lead
    /// byte. The result may run past the end of the text, so callers must clamp it.
    pub fn char_len(self, lead: u8) -> usize {
        match (self, lead) {
            (Self::ShiftJis, 0x80..=0x9f | 0xe0..=0xff) => 2,
            (Self::Gbk, 0x81..=0xfe) => 2,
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

#[cfg(test)]
mod tests {
    use super::Encoding;

    #[test]
    fn detects_gbk() {
        // "遠野志貴" and "远野志贵。"
        let japanese = b"*start\n\x89\x93\x96\xec\x8e\x75\x8b\x4d\x81\x42\x82\xcd\n";
        let chinese = b"*start\n\xd4\xb6\xd2\xb0\xd6\xbe\xb9\xf3\xa1\xa3\xfd\x5c\n";
        assert_eq!(Encoding::detect(japanese), Encoding::ShiftJis);
        assert_eq!(Encoding::detect(chinese), Encoding::Gbk);
        assert_eq!(Encoding::detect(b"plain"), Encoding::ShiftJis);
    }
}
