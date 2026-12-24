// SPDX-License-Identifier: GPL-2.0-or-later

//! Expanding variables in text that is about to be displayed.
//!
//! Ported from `readToken` in ScriptHandler.cpp of ogapee's ONScripter, Copyright (c)
//! 2001-2020 Ogapee, with the rules of ONScripter-EN and Ponscripter where they differ. Other
//! inline codes, such as `@`, `#RRGGBB` and `(ruby/text)`, are left for the display code.

use nscript_script::{Backtick, Dialect, Encoding, Env, Reader, Span, TextEnd, TextMode, VarRef};

use crate::{Memory, Result, calc::full_width};

/// The text in `span`, with the values of its variables. ONScripter-EN can also set variables
/// here, with `{%0,1}`.
pub(crate) fn expand(
    text: &[u8],
    span: Span,
    mode: TextMode,
    dialect: Dialect,
    memory: &mut Memory,
) -> Result<Vec<u8>> {
    let mut expander = Expander {
        text: &text[..span.end],
        dialect,
        pos: span.start,
        out: Vec::with_capacity(span.end - span.start),
    };
    match mode {
        TextMode::Plain => expander.plain(memory)?,
        TextMode::HalfWidth if dialect.backtick == Backtick::Toggle => {
            expander.half_width(memory, false)?;
        }
        TextMode::HalfWidth => expander
            .out
            .extend(span.of(text).iter().filter(|&&b| b != b'\t')),
        TextMode::Marked => expander.marked(memory)?,
    }
    Ok(expander.out)
}

struct Expander<'t> {
    text: &'t [u8],
    dialect: Dialect,
    pos: usize,
    out: Vec<u8>,
}

impl Expander<'_> {
    fn peek(&self) -> Option<u8> {
        self.text.get(self.pos).copied()
    }

    /// Copies one character.
    fn copy(&mut self, lead: u8) {
        let end = self.pos + self.dialect.encoding.char_len(lead);
        let end = end.min(self.text.len());
        self.out.extend(&self.text[self.pos..end]);
        self.pos = end;
    }

    fn plain(&mut self, memory: &mut Memory) -> Result<()> {
        let mut expands = true;
        while let Some(b) = self.peek() {
            match b {
                b'%' | b'?' | b'$' if expands => self.variable(memory)?,
                b'`' if self.dialect.backtick == Backtick::Toggle => {
                    self.copy(b);
                    self.half_width(memory, true)?;
                }
                b'{' if self.dialect.brace_text || self.sets_variable() => {
                    self.assignments(memory)?
                }
                _ => {
                    // In a UTF-8 script `^` switches expansion off and on. The display code
                    // also needs it.
                    if b == b'^'
                        && self.dialect.caret_marker
                        && self.dialect.text_end == TextEnd::Line
                    {
                        expands = !expands;
                    }
                    self.copy(b);
                }
            }
        }
        Ok(())
    }

    /// ONScripter-EN's half-width text, where only strings are expanded and `$$` is a `$`.
    /// It ends after the next backtick if `to_backtick` is set.
    fn half_width(&mut self, memory: &Memory, to_backtick: bool) -> Result<()> {
        while let Some(b) = self.peek() {
            match b {
                b'$' if self.text.get(self.pos + 1) == Some(&b'$') => {
                    self.out.push(b'$');
                    self.pos += 2;
                }
                b'$' => {
                    let mut reader = Reader::new(self.text, self.dialect, self.pos);
                    let Some(var) = reader.read_inline_var(memory)? else {
                        self.copy(b);
                        continue;
                    };
                    self.pos = reader.pos();
                    while self.text[self.pos - 1] == b' ' {
                        self.pos -= 1;
                    }
                    self.value(&var, memory, false)?;
                }
                _ => {
                    self.copy(b);
                    if b == b'`' && to_backtick {
                        break;
                    }
                }
            }
        }
        Ok(())
    }

    /// Ponscripter text after `^`, where `{%0}` stands for a value.
    fn marked(&mut self, memory: &Memory) -> Result<()> {
        while let Some(b) = self.peek() {
            let next = self.text.get(self.pos + 1);
            if b != b'{' || !matches!(next, Some(b'%' | b'$' | b'?')) {
                self.copy(b);
                continue;
            }
            let mut reader = Reader::new(self.text, self.dialect, self.pos + 1);
            if next == Some(&b'$') {
                let value = reader.read_str(memory)?.value;
                self.out.extend(value.strip_prefix(b"^").unwrap_or(&value));
            } else {
                let value = reader.read_int(memory)?.value;
                self.out.extend(value.to_string().bytes());
            }
            if !reader.eat(b"}") {
                let (what, at) = ("`}`", reader.pos());
                return Err(nscript_script::Error::Expected { what, at }.into());
            }
            self.pos = reader.pos();
        }
        Ok(())
    }

    fn variable(&mut self, memory: &Memory) -> Result<()> {
        // Question marks that name no element of an array are text. A translation of
        // Tsukihime has "????" in a sentence.
        if self.peek() == Some(b'?') {
            let name = |b: &&u8| b.is_ascii_alphanumeric() || b"?%_ \t".contains(b);
            let after = self.text[self.pos..].iter().find(|b| !name(b));
            if after != Some(&b'[') {
                self.copy(b'?');
                return Ok(());
            }
        }
        let mut reader = Reader::new(self.text, self.dialect, self.pos);
        match reader.read_inline_var(memory)? {
            Some(var) => {
                self.pos = reader.pos();
                self.value(&var, memory, true)
            }
            None => {
                self.out.push(self.text[self.pos]);
                self.pos += 1;
                Ok(())
            }
        }
    }

    fn value(&mut self, var: &VarRef, memory: &Memory, wide: bool) -> Result<()> {
        if let VarRef::Str(n) = var {
            self.out.extend(memory.str(*n));
            return Ok(());
        }
        let value = memory.number(var)?;
        // Only ogapee's engine has full-width digits in UTF-8 text.
        let ogapee = self.dialect.text_end == TextEnd::Line && !self.dialect.brace_text;
        if wide && (ogapee || self.dialect.encoding != Encoding::Utf8) {
            self.out.extend(full_width(value, self.dialect.encoding));
        } else {
            self.out.extend(value.to_string().bytes());
        }
        Ok(())
    }

    /// Whether an assignment such as `{$50,text}` is next. NScripter has it for the text that
    /// belongs to a text button. ONScripter-EN also takes any other `{` as one.
    fn sets_variable(&self) -> bool {
        let Some([b'{', b'$' | b'%', rest @ ..]) = self.text.get(self.pos..) else {
            return false;
        };
        let digits = rest.iter().take_while(|b| b.is_ascii_digit()).count();
        digits > 0 && rest.get(digits) == Some(&b',')
    }

    /// `{variable,value,...}`. String values are written without quotes. The
    /// variables change together, after the last value.
    fn assignments(&mut self, memory: &mut Memory) -> Result<()> {
        let mut numbers = Vec::new();
        let mut strings = Vec::new();
        self.pos += 1;
        loop {
            let mut reader = Reader::new(self.text, self.dialect, self.pos);
            let Some(var) = reader.read_var(memory)? else {
                break;
            };
            self.pos = reader.pos();
            match var {
                VarRef::Str(n) => {
                    let start = self.pos;
                    let mut quoted = false;
                    while let Some(b) = self.peek() {
                        match b {
                            b'`' => quoted = !quoted,
                            b',' | b'}' if !quoted => break,
                            _ => {}
                        }
                        self.pos += self.dialect.encoding.char_len(b);
                    }
                    self.pos = self.pos.min(self.text.len());
                    strings.push((n, self.text[start..self.pos].to_vec()));
                    let more = self.peek() == Some(b',');
                    self.pos += usize::from(more);
                    if !more {
                        break;
                    }
                }
                var => {
                    let value = reader.read_int(memory)?.value;
                    self.pos = reader.pos();
                    numbers.push((var, value));
                    if !reader.has_more() {
                        break;
                    }
                }
            }
        }
        self.pos += usize::from(self.peek() == Some(b'}'));
        for (var, value) in numbers {
            memory.set_number(&var, 0, value)?;
        }
        for (n, value) in strings {
            memory.set_str(n, value)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn memory() -> Memory {
        let mut m = Memory::default();
        m.set_int(0, -12);
        m.set_str(0, b"abc".to_vec()).unwrap();
        m
    }

    fn check(dialect: Dialect, mode: TextMode, source: &str, expected: &str) {
        let text = source.as_bytes();
        let span = Span {
            start: 0,
            end: text.len(),
        };
        let out = expand(text, span, mode, dialect, &mut memory()).unwrap();
        assert_eq!(String::from_utf8_lossy(&out), expected, "{source}");
    }

    #[test]
    fn plain_text() {
        let ons = Dialect::onscripter(Encoding::Utf8);
        for (source, expected) in [
            ("あ%0  い$0、", "あ－１２いabc、"),
            ("$0,$0@", "abc,abc@"),
            ("^%0^%0", "^%0^－１２"),
            // Engines take a bare `%` as `%0`.
            ("100%", "100－１２"),
            ("あ????い", "あ????い"),
            ("<ア>{$1,イ、\\}ウ", "<ア>ウ"),
            ("{あ}{$0}", "{あ}{abc}"),
        ] {
            check(ons, TextMode::Plain, source, expected);
        }
        let mut sjis = memory();
        let span = Span { start: 0, end: 2 };
        let dialect = Dialect::onscripter(Encoding::ShiftJis);
        let out = expand(b"%0", span, TextMode::Plain, dialect, &mut sjis).unwrap();
        assert_eq!(out, b"\x81\x7c\x82\x50\x82\x51");
        check(dialect, TextMode::HalfWidth, "a\t%0", "a%0");
    }

    #[test]
    fn onscripter_en() {
        let en = Dialect::onscripter_en(Encoding::Utf8);
        check(en, TextMode::Plain, "`%0 $0 $$`%0", "`%0 abc $`-12");
        check(en, TextMode::HalfWidth, "$0 and `$0", "abc and `abc");
        check(en, TextMode::Plain, "{%0,3,$0,x y}%0$0", "3x y");
        check(en, TextMode::Plain, "{", "");
        check(en, TextMode::Plain, "{$0,`a,b", "");
    }

    #[test]
    fn ponscripter() {
        let pons = Dialect::ponscripter(Encoding::Utf8);
        check(
            pons,
            TextMode::Marked,
            "a {%0+2} {$0} %0 {x",
            "a -10 abc %0 {x",
        );
        let text = b"{%0";
        let span = Span { start: 0, end: 3 };
        assert!(expand(text, span, TextMode::Marked, pons, &mut memory()).is_err());
    }
}
