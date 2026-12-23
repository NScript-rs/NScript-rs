// SPDX-License-Identifier: GPL-2.0-or-later

use crate::{Encoding, HeaderStyle};

/// What a backtick means.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Backtick {
    /// Not text. It is skipped with a warning at the start of a token.
    Unused,
    /// An ordinary text character, which can also start text.
    Plain,
    /// Encloses half-width text: `` `Hello` ``. Text ends at the closing one.
    Delimiter,
    /// Switches half-width mode on and off inside a line of text (ONScripter-EN).
    Toggle,
}

/// Where a run of ordinary text stops.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextEnd {
    /// At the end of the line.
    Line,
    /// At the end of the line or the next text marker (Ponscripter).
    Marker,
}

/// The language that the player chose, for ogapee's `langjp` and `langen` line prefixes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Language {
    Japanese,
    English,
}

/// How an engine reads script text. These are the differences between engines that change
/// where tokens begin and end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Dialect {
    pub encoding: Encoding,
    pub header: HeaderStyle,
    pub backtick: Backtick,
    /// `^` starts text, and in UTF-8 scripts switches variable expansion off and on.
    pub caret_marker: bool,
    pub text_end: TextEnd,
    /// `>` at the start of a command position marks the rest of the line as half-width text.
    /// The `english` command turns this on.
    pub english: bool,
    /// `<` starts text, as a text button, and so does `>` unless `english` is on.
    pub angle_text: bool,
    /// `{` starts text, as an inline variable assignment (ONScripter-EN).
    pub brace_text: bool,
    /// `[tag]` before text is a token of its own. The `pretextgosub` command turns this on in
    /// ONScripter-EN.
    pub pretext_token: bool,
    /// `【tag】` is also a pretext tag. The `zenkakko` command turns this on.
    pub zenkakko: bool,
    /// Lines that start with the `lang` prefix of the other language are comments.
    pub language: Option<Language>,
    /// Of two labels with the same name, the first is used (ONScripter-EN). Otherwise the last.
    pub first_label_wins: bool,
    /// A bare word that is not a string alias stands for itself (Ponscripter). Otherwise it is
    /// an empty string.
    pub bare_word_is_string: bool,
}

impl Dialect {
    /// Whether these are Ponscripter's rules.
    pub fn is_ponscripter(&self) -> bool {
        self.text_end == TextEnd::Marker
    }

    /// Chooses the engine for a script. Ponscripter scripts say so in their first line, with
    /// `-*- ponscripter -*-`. The others cannot be told apart and get ogapee's rules.
    pub fn detect(script: &[u8], encoding: Encoding) -> Self {
        const MARK: &[u8] = b"-*- ponscripter -*-";
        let line = script.split(|&b| b == b'\n').next().unwrap_or_default();
        if line
            .windows(MARK.len())
            .any(|w| w.eq_ignore_ascii_case(MARK))
        {
            Self::ponscripter(encoding)
        } else {
            Self::onscripter(encoding)
        }
    }

    /// ogapee's ONScripter, which follows the original NScripter 2.x closely.
    pub const fn onscripter(encoding: Encoding) -> Self {
        Self {
            encoding,
            header: HeaderStyle::FirstComment,
            backtick: Backtick::Plain,
            caret_marker: matches!(encoding, Encoding::Utf8),
            text_end: TextEnd::Line,
            english: false,
            angle_text: true,
            brace_text: false,
            pretext_token: false,
            zenkakko: false,
            language: Some(Language::Japanese),
            first_label_wins: false,
            bare_word_is_string: false,
        }
    }

    pub const fn onscripter_en(encoding: Encoding) -> Self {
        Self {
            header: HeaderStyle::LeadingLines,
            backtick: Backtick::Toggle,
            english: matches!(encoding, Encoding::Utf8),
            brace_text: true,
            first_label_wins: true,
            language: None,
            ..Self::onscripter(encoding)
        }
    }

    pub const fn ponscripter(encoding: Encoding) -> Self {
        Self {
            header: HeaderStyle::LeadingLines,
            backtick: match encoding {
                Encoding::ShiftJis | Encoding::Gbk => Backtick::Delimiter,
                Encoding::Utf8 => Backtick::Unused,
            },
            text_end: TextEnd::Marker,
            angle_text: false,
            language: None,
            bare_word_is_string: true,
            ..Self::onscripter(encoding)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detection() {
        let detect = |text: &[u8]| Dialect::detect(text, Encoding::Utf8);
        let ponscripter = Dialect::ponscripter(Encoding::Utf8);
        assert_eq!(
            detect(b";mode800, -*- ponscripter -*-\n*define"),
            ponscripter
        );
        let other = Dialect::onscripter(Encoding::Utf8);
        assert_eq!(detect(b";mode800\n;-*- ponscripter -*-"), other);
        assert_eq!(detect(b""), other);
    }
}
