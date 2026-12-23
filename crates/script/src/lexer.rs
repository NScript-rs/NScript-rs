// SPDX-License-Identifier: GPL-2.0-or-later

//! Splitting script text into tokens.
//!
//! Ported from ScriptHandler.cpp in ogapee's ONScripter, Copyright (c) 2001-2020 Ogapee, with
//! the differences in ONScripter-EN and Ponscripter described by [`Dialect`].

use crate::{
    Backtick, Dialect, Language, Source, TextEnd,
    encoding::{is_name_byte, is_name_start, skip_space},
};

/// A range of bytes in the text being read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}

impl Span {
    /// The bytes of this span. `text` must be the text that the span came from.
    pub fn of(self, text: &[u8]) -> &[u8] {
        &text[self.start..self.end]
    }
}

/// How the display code must read a run of text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextMode {
    /// Variables are expanded, and all inline codes apply.
    Plain,
    /// Half-width text as written, after `>` or inside backticks.
    HalfWidth,
    /// Ponscripter text after `^`: only `{%n}` and `~tags~` are expanded.
    Marked,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Token {
    /// The end of the script.
    End,
    /// The end of a line. After text this ends the displayed line too.
    Newline,
    /// `:` between commands.
    Colon,
    /// `~`, the target of `jumpf` and `jumpb`.
    Tilde,
    /// From `;` to the end of the line, or a line for the other language.
    Comment(Span),
    /// The name of a label, without its `*`.
    Label(Span),
    /// A command name. `builtin` means that it had a leading `_`, which is not in the span, and
    /// that a user command of the same name must not be called.
    Command { name: Span, builtin: bool },
    /// The inside of a `[tag]` before text.
    Pretext(Span),
    /// Text to display, without its line end and markers. It may hold inline codes.
    Text { span: Span, mode: TextMode },
    /// A character that cannot start anything. Engines warn and go on after it.
    Unknown(u8),
}

/// Walks the text as the engine executes it.
///
/// It is cheap to make, so the engine can keep a position and build a reader for each step.
#[derive(Clone, Debug)]
pub struct Reader<'t> {
    pub(crate) text: &'t [u8],
    pub(crate) dialect: Dialect,
    pub(crate) pos: usize,
    /// Start of the last token or argument.
    pub(crate) start: usize,
    pub(crate) comma: bool,
    pub(crate) source: Source,
    pub(crate) depth: u32,
}

impl<'t> Reader<'t> {
    /// Starts at the byte offset `pos`.
    pub fn new(text: &'t [u8], dialect: Dialect, pos: usize) -> Self {
        let pos = pos.min(text.len());
        Self {
            text,
            dialect,
            pos,
            start: pos,
            comma: false,
            source: Source::None,
            depth: 0,
        }
    }

    /// Offset of the next unread byte.
    pub fn pos(&self) -> usize {
        self.pos
    }

    /// Offset where the last token or argument began, after spaces. The read-text log records
    /// this for tokens.
    pub fn start(&self) -> usize {
        self.start
    }

    /// Whether a comma followed the last thing read, so that another argument is there.
    pub fn has_more(&self) -> bool {
        self.comma
    }

    pub(crate) fn byte(&self, pos: usize) -> Option<u8> {
        self.text.get(pos).copied()
    }

    pub(crate) fn space(&self, pos: usize) -> usize {
        skip_space(self.text, pos)
    }

    /// Ends an item at `pos`: skips spaces and one comma.
    pub(crate) fn finish(&mut self, pos: usize) {
        self.pos = self.space(pos);
        self.comma = self.byte(self.pos) == Some(b',');
        if self.comma {
            self.pos = self.space(self.pos + 1);
        }
    }

    /// End of the name that starts at `pos`.
    pub(crate) fn name_end(&self, mut pos: usize) -> usize {
        while self.byte(pos).is_some_and(is_name_byte) {
            pos += 1;
        }
        pos
    }

    fn line_end(&self, pos: usize) -> usize {
        self.text[pos..]
            .iter()
            .position(|&b| b == b'\n')
            .map_or(self.text.len(), |n| pos + n)
    }

    /// First position from `pos` that holds the one-byte character `stop`, or the line end.
    /// The second byte of a Shift-JIS character does not count.
    pub(crate) fn find_char(&self, mut pos: usize, stop: u8) -> usize {
        let end = self.line_end(pos);
        while pos < end && self.text[pos] != stop {
            pos += self.dialect.encoding.char_len(self.text[pos]);
        }
        pos.min(end)
    }

    /// The character that switches to half-width text, where text can stop at one.
    pub(crate) fn text_marker(&self) -> Option<u8> {
        match (self.dialect.text_end, self.dialect.backtick) {
            (TextEnd::Marker, _) if self.dialect.caret_marker => Some(b'^'),
            (TextEnd::Marker, _) | (_, Backtick::Delimiter) => Some(b'`'),
            _ => None,
        }
    }

    /// Reads the next token.
    ///
    /// After a [`Token::Command`], read its arguments or call [`Reader::skip_command`]. As in
    /// ONScripter, a comma directly after any token except text is skipped.
    pub fn next_token(&mut self) -> Token {
        let start = self.space(self.pos);
        self.start = start;
        self.comma = false;
        self.source = Source::None;
        let Some(first) = self.byte(start) else {
            self.pos = start;
            return Token::End;
        };
        if first == b';' || self.is_other_language(start) {
            let end = self.line_end(start);
            self.pos = end;
            return Token::Comment(Span { start, end });
        }
        if let Some(token) = self.text_token(start, first) {
            return token;
        }
        let (token, end) = match first {
            b'\n' => (Token::Newline, start + 1),
            b':' => (Token::Colon, start + 1),
            b'~' => (Token::Tilde, start + 1),
            b'*' => {
                let name = self.space(start + 1);
                let end = self.name_end(name);
                (Token::Label(Span { start: name, end }), end)
            }
            b if is_name_start(b) => {
                let builtin = b == b'_';
                let end = self.name_end(start);
                let name = Span {
                    start: start + usize::from(builtin),
                    end,
                };
                (Token::Command { name, builtin }, end)
            }
            b => {
                self.pos = start + 1;
                return Token::Unknown(b);
            }
        };
        self.finish(end);
        token
    }

    fn is_other_language(&self, start: usize) -> bool {
        let prefix = match self.dialect.language {
            None => return false,
            Some(Language::Japanese) => b"langen",
            Some(Language::English) => b"langjp",
        };
        self.text[start..].starts_with(prefix)
    }

    fn text_token(&mut self, start: usize, first: u8) -> Option<Token> {
        let dialect = self.dialect;
        if dialect.pretext_token {
            let zenkakko = dialect.zenkakko && self.full_width_bracket(start, false);
            if first == b'[' || zenkakko {
                return Some(self.pretext(start + if zenkakko { self.bracket_len() } else { 1 }));
            }
        }
        if Some(first) == self.text_marker() {
            let span = Span {
                start: start + 1,
                end: self.find_char(start + 1, first),
            };
            self.pos = span.end + usize::from(self.byte(span.end) == Some(first));
            let marked = dialect.text_end == TextEnd::Marker;
            let mode = if marked {
                TextMode::Marked
            } else {
                TextMode::HalfWidth
            };
            return Some(Token::Text { span, mode });
        }
        if first == b'>' && dialect.english && dialect.text_end == TextEnd::Line {
            let span = Span {
                start: start + 1,
                end: self.line_end(start),
            };
            self.pos = span.end;
            return Some(Token::Text {
                span,
                mode: TextMode::HalfWidth,
            });
        }
        let is_text = match first {
            0x80.. | b'0'..=b'9' => true,
            b'@' | b'\\' | b'/' | b'%' | b'?' | b'$' | b'[' | b'(' => true,
            b'!' | b'#' | b',' | b'"' => true,
            b'<' | b'>' => dialect.angle_text,
            b'{' => dialect.brace_text,
            b'^' => dialect.caret_marker,
            b'`' => matches!(dialect.backtick, Backtick::Plain | Backtick::Toggle),
            _ => false,
        };
        if !is_text {
            return None;
        }
        let end = match (dialect.text_end, self.text_marker()) {
            (TextEnd::Marker, Some(marker)) => self.find_char(start, marker),
            _ => self.line_end(start),
        };
        self.pos = end;
        Some(Token::Text {
            span: Span { start, end },
            mode: TextMode::Plain,
        })
    }

    /// Reads a pretext tag from after its bracket. An unclosed tag ends with the line.
    fn pretext(&mut self, start: usize) -> Token {
        let line_end = self.line_end(start);
        let mut half_width = false;
        let mut end = start;
        self.pos = line_end;
        while end < line_end {
            let b = self.text[end];
            if b == b'`' {
                half_width = !half_width;
            } else if !half_width && b == b']' {
                self.pos = end + 1;
                break;
            } else if !half_width && self.dialect.zenkakko && self.full_width_bracket(end, true) {
                self.pos = end + self.bracket_len();
                break;
            }
            end += self.dialect.encoding.char_len(b);
        }
        Token::Pretext(Span {
            start,
            end: end.min(line_end),
        })
    }

    fn full_width_bracket(&self, pos: usize, closing: bool) -> bool {
        let bracket: &[u8] = match (self.dialect.encoding, closing) {
            (crate::Encoding::ShiftJis, false) => b"\x81\x79",
            (crate::Encoding::ShiftJis, true) => b"\x81\x7a",
            (crate::Encoding::Gbk, false) => b"\xa1\xbe",
            (crate::Encoding::Gbk, true) => b"\xa1\xbf",
            (crate::Encoding::Utf8, false) => "【".as_bytes(),
            (crate::Encoding::Utf8, true) => "】".as_bytes(),
        };
        self.text[pos..].starts_with(bracket)
    }

    fn bracket_len(&self) -> usize {
        match self.dialect.encoding {
            crate::Encoding::ShiftJis | crate::Encoding::Gbk => 2,
            crate::Encoding::Utf8 => 3,
        }
    }

    /// Skips the rest of a command that the engine does not know.
    ///
    /// It goes from the start of the last token to the next `:` or `;` outside quotes, or to
    /// the line end. If text is found on the way, the line end is skipped too.
    pub fn skip_command(&mut self) {
        let mut pos = self.start;
        let (mut quoted, mut text) = (false, false);
        while let Some(b) = self.byte(pos) {
            match b {
                b'\n' => break,
                b':' | b';' if !quoted && !text => break,
                b'"' => quoted = !quoted,
                _ => {}
            }
            let len = self.dialect.encoding.char_len(b);
            text |= len > 1 && !quoted;
            pos += len;
        }
        pos = pos.min(self.text.len());
        if text && self.byte(pos) == Some(b'\n') {
            pos += 1;
        }
        self.pos = pos;
        self.comma = false;
    }

    /// Skips to the start of the next line, as a false `if` does.
    pub fn skip_line(&mut self) {
        self.pos = (self.line_end(self.pos) + 1).min(self.text.len());
        self.comma = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Encoding;

    /// Tokens in a compact form, with a `|` between them.
    fn lex(text: &[u8], dialect: Dialect) -> String {
        let mut reader = Reader::new(text, dialect, 0);
        let mut out = Vec::new();
        loop {
            let show = |s: Span| String::from_utf8_lossy(s.of(text)).into_owned();
            out.push(match reader.next_token() {
                Token::End => break,
                Token::Newline => "NL".into(),
                Token::Colon => ":".into(),
                Token::Tilde => "~".into(),
                Token::Comment(s) => format!("comment {}", show(s)),
                Token::Label(s) => format!("label {}", show(s)),
                Token::Command { name, builtin } => {
                    let name = show(name);
                    reader.skip_command();
                    format!("{}{name}", if builtin { "builtin " } else { "cmd " })
                }
                Token::Pretext(s) => format!("tag {}", show(s)),
                Token::Text { span, mode } => format!("{mode:?} {}", show(span)),
                Token::Unknown(b) => format!("?{}", b as char),
            });
        }
        out.join("|")
    }

    fn ons(text: &str) -> String {
        lex(text.as_bytes(), Dialect::onscripter(Encoding::Utf8))
    }

    #[test]
    fn commands_labels_and_separators() {
        assert_eq!(
            ons("*Start\n  mov %0,1:_wait 5 ; x\n"),
            "label Start|NL|cmd mov|:|builtin wait|comment ; x|NL"
        );
        assert_eq!(ons("~\n* foo:cl a,1"), "~|NL|label foo|:|cmd cl");
        assert_eq!(ons("caption \"a:b;c\":x"), "cmd caption|:|cmd x");
        assert_eq!(ons("&=a"), "?&|?=|cmd a");
    }

    #[test]
    fn text_runs_to_the_line_end() {
        assert_eq!(ons("あ:b;c@\nx"), "Plain あ:b;c@|NL|cmd x");
        for start in [
            "1", "@", "\\", "/", "%0", "?1", "$0", "[", "(", "<", ">", "!s0", "#fff", "\"", "^",
            "`",
        ] {
            assert_eq!(ons(start), format!("Plain {start}"));
        }
    }

    #[test]
    fn leading_comma_after_a_token_is_skipped() {
        assert_eq!(ons(",a"), "Plain ,a");
        assert_eq!(ons("\n,a"), "NL|cmd a");
    }

    #[test]
    fn shift_jis_trail_bytes_are_not_markers() {
        // The second byte of this character is 0x5E, which is `^`, and then 0x60, a backtick.
        let mut dialect = Dialect::ponscripter(Encoding::ShiftJis);
        assert_eq!(
            lex(b"\x83\x60\x83\x5e`a`b", dialect).matches('|').count(),
            2
        );
        dialect.zenkakko = true;
        dialect.pretext_token = true;
        assert_eq!(lex(b"\x81\x79n/x\x81\x7a%0", dialect), "tag n/x|Plain %0");
    }

    #[test]
    fn half_width_text() {
        let mut dialect = Dialect::onscripter(Encoding::Utf8);
        dialect.english = true;
        assert_eq!(lex(b">Hi `x`\na", dialect), "HalfWidth Hi `x`|NL|cmd a");
        dialect.backtick = Backtick::Delimiter;
        assert_eq!(
            lex(b"`Hi: %0`mov\n`open\n", dialect),
            "HalfWidth Hi: %0|cmd mov|NL|HalfWidth open|NL"
        );
    }

    #[test]
    fn ponscripter_text_stops_at_markers() {
        let dialect = Dialect::ponscripter(Encoding::Utf8);
        assert_eq!(
            lex(b"^Hi {%0}@^@/\n", dialect),
            "Marked Hi {%0}@|Plain @/|NL"
        );
        assert_eq!(lex(b"!s0^Hi^ \n", dialect), "Plain !s0|Marked Hi|NL");
        assert_eq!(lex(b"<`>", dialect), "?<|?`|?>");
    }

    #[test]
    fn onscripter_en_text() {
        let mut dialect = Dialect::onscripter_en(Encoding::ShiftJis);
        assert_eq!(
            lex(b"`Hi`@:x\n{%0,1}\n[a]b\n", dialect),
            "Plain `Hi`@:x|NL|Plain {%0,1}|NL|Plain [a]b|NL"
        );
        dialect.pretext_token = true;
        assert_eq!(
            lex(b"[a`]`]`b`\n[open\n", dialect),
            "tag a`]`|Plain `b`|NL|tag open|NL"
        );
    }

    #[test]
    fn other_language_is_a_comment() {
        let mut dialect = Dialect::onscripter(Encoding::Utf8);
        assert_eq!(
            lex(b"langenHello\nlangjp\n", dialect),
            "comment langenHello|NL|cmd langjp|NL"
        );
        dialect.language = None;
        assert_eq!(lex(b"langen", dialect), "cmd langen");
    }

    #[test]
    fn skip_command_takes_the_line_end_after_text() {
        assert_eq!(ons("foo あ:b\nx"), "cmd foo|cmd x");
        assert_eq!(ons("foo \"あ\":b\nx"), "cmd foo|:|cmd b|NL|cmd x");
    }
}
