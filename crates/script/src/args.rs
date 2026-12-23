// SPDX-License-Identifier: GPL-2.0-or-later

//! Reading command arguments, one at a time, as the type that the command expects.
//!
//! Ported from ScriptHandler.cpp and ScriptParser_command.cpp in ogapee's ONScripter,
//! Copyright (c) 2001-2020 Ogapee. Odd results are kept where scripts can depend on them, and
//! are noted where they happen.

use std::cmp::Ordering;

use crate::{
    Backtick, Error, Reader, Result,
    encoding::{is_name_byte, is_name_start},
    shape::{Arg, Form, Shape},
};

/// Nesting limit for brackets and `%%n`, so that a script cannot overflow the stack.
const MAX_DEPTH: u32 = 64;
/// Most dimensions an array can have in ONScripter.
const MAX_INDEXES: usize = 20;

/// What the engine knows while a script runs.
///
/// Alias names arrive in lower case.
pub trait Env {
    /// Value of `%n`.
    fn int(&self, n: i32) -> i32;
    /// Value of `$n`.
    fn str(&self, n: i32) -> &[u8];
    /// Value of an array element, or `None` if there is no such element. Missing trailing
    /// indexes count as 0.
    fn array(&self, n: i32, indexes: &[i32]) -> Option<i32>;
    fn num_alias(&self, name: &[u8]) -> Option<i32>;
    fn str_alias(&self, name: &[u8]) -> Option<&[u8]>;
    /// Whether the file is in the file log.
    fn file_viewed(&self, name: &[u8]) -> bool;
    /// Whether the label, given without `*`, is in the label log.
    fn label_visited(&self, name: &[u8]) -> bool;
}

/// A variable that is named, not read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VarRef {
    /// `%n`
    Int(i32),
    /// `$n`
    Str(i32),
    /// `?n[i][j]`
    Array { n: i32, indexes: Vec<i32> },
}

/// Where a value came from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    /// Nothing usable was there, and the value is 0 or empty.
    None,
    /// A literal, an alias or a calculation.
    Const,
    /// Just a variable, so a command can also write to it.
    Var(VarRef),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IntArg {
    pub value: i32,
    pub source: Source,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StrArg {
    pub value: Vec<u8>,
    pub source: Source,
}

/// An argument read by [`Reader::read_args`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ArgValue {
    Int(IntArg),
    Str(StrArg),
    Var(VarRef),
    /// A `getparam` target. `by_ref` is set for `i%n` and `s%n`, which receive the number of
    /// the variable that the caller passed.
    Param {
        target: VarRef,
        by_ref: bool,
    },
    /// Without its `*`, in lower case.
    Label(Vec<u8>),
    Color([u8; 3]),
    Effect {
        number: i32,
        duration: Option<i32>,
        mask: Option<Vec<u8>>,
    },
    /// A name or a fixed word, in lower case.
    Name(Vec<u8>),
}

#[derive(Clone, Copy, PartialEq)]
enum Op {
    Add,
    Sub,
    Mul,
    Div,
    Mod,
}

impl Op {
    fn binds_tightly(self) -> bool {
        !matches!(self, Self::Add | Self::Sub)
    }
}

impl Reader<'_> {
    fn begin(&mut self) -> usize {
        self.pos = self.space(self.pos);
        self.start = self.pos;
        self.comma = false;
        self.source = Source::None;
        self.pos
    }

    /// Goes back to the start of the last argument, to read it again as another type.
    pub fn reread(&mut self) {
        self.pos = self.start;
        self.comma = false;
    }

    /// Reads a number expression.
    ///
    /// If nothing there is a number, the value is 0, the source is [`Source::None`] and nothing
    /// is consumed. An unknown alias counts as nothing.
    pub fn read_int(&mut self, env: &dyn Env) -> Result<IntArg> {
        let mut pos = self.begin();
        let value = self.expression(&mut pos, env)?;
        self.finish(pos);
        Ok(IntArg {
            value,
            source: self.source.clone(),
        })
    }

    /// Reads a string expression.
    pub fn read_str(&mut self, env: &dyn Env) -> Result<StrArg> {
        self.begin();
        let mut value = Vec::new();
        let mut parts = 0;
        let mut comma = false;
        loop {
            let mut pos = self.pos;
            value.extend(self.str_term(&mut pos, env)?);
            parts += 1;
            self.finish(pos);
            comma |= self.comma;
            if self.byte(self.pos) != Some(b'+') {
                break;
            }
            self.pos += 1;
        }
        self.comma = comma;
        if parts > 1 && self.source != Source::None {
            self.source = Source::Const;
        }
        Ok(StrArg {
            value,
            source: self.source.clone(),
        })
    }

    /// Reads a bare word or `*label` as written, in lower case, or the contents of a `$n`.
    /// The result is empty if none of these is there.
    pub fn read_name(&mut self, env: &dyn Env) -> Result<Vec<u8>> {
        let mut pos = self.begin();
        let name = match self.byte(pos) {
            Some(b'$') => self.str_term(&mut pos, env)?,
            Some(b'*') => self.star_name(&mut pos),
            Some(b) if is_name_start(b) => self.word(&mut pos),
            _ => Vec::new(),
        };
        self.finish(pos);
        Ok(name)
    }

    /// Reads a variable that the command will write to. Nothing is consumed if none is there.
    pub fn read_var(&mut self, env: &dyn Env) -> Result<Option<VarRef>> {
        let mut pos = self.begin();
        let var = self.var_ref(&mut pos, env)?;
        self.finish(pos);
        Ok(var)
    }

    /// Reads a variable inside displayed text, and the spaces after it. Unlike the other
    /// readers this does not skip a comma, which is part of the text.
    pub fn read_inline_var(&mut self, env: &dyn Env) -> Result<Option<VarRef>> {
        let mut pos = self.begin();
        let var = self.var_ref(&mut pos, env)?;
        self.pos = self.space(pos);
        Ok(var)
    }

    /// Reads a `getparam` target. The flag is set for `i%n` and `s%n`.
    pub fn read_param(&mut self, env: &dyn Env) -> Result<Option<(VarRef, bool)>> {
        let start = self.begin();
        let by_ref = matches!(self.byte(start), Some(b'i' | b's'));
        let mut pos = start + usize::from(by_ref);
        let var = self.var_ref(&mut pos, env)?;
        self.finish(if var.is_some() { pos } else { start });
        Ok(var.map(|var| (var, by_ref)))
    }

    /// Reads a whole `if` condition, up to the command that follows it.
    ///
    /// A false result can leave the rest of the condition unread, so the caller must then skip
    /// the line. `negate` is for `notif`, which negates each comparison and not the whole.
    pub fn read_condition(&mut self, env: &dyn Env, negate: bool) -> Result<bool> {
        let mut any = false;
        let mut joined_by = None;
        loop {
            let holds = self.comparison(env)? != negate;
            any |= holds;
            let next = self.byte(self.pos);
            let joiner = next.filter(|b| matches!(b, b'&' | b'|'));
            if joiner.is_some() && joined_by.is_some() && joiner != joined_by {
                let what = "only one of `&` and `|` in a condition";
                return Err(Error::Expected { what, at: self.pos });
            }
            if joiner.is_none() {
                return Ok(if joined_by == Some(b'|') { any } else { holds });
            }
            if joiner == Some(b'&') && !holds {
                return Ok(false);
            }
            joined_by = joiner;
            while self.byte(self.pos) == joiner {
                self.pos += 1;
            }
        }
    }

    fn comparison(&mut self, env: &dyn Env) -> Result<bool> {
        if self.eat(b"fchk") {
            let file = self.read_str(env)?.value;
            return Ok(env.file_viewed(&file));
        }
        if self.eat(b"lchk") {
            let label = self.read_str(env)?.value;
            return Ok(env.label_visited(label.strip_prefix(b"*").unwrap_or(&label)));
        }
        let left = self.read_int(env)?;
        let (order, operator) = if left.source == Source::None {
            self.reread();
            let left = self.read_str(env)?.value;
            let operator = self.comparison_operator();
            (left.cmp(&self.read_str(env)?.value), operator)
        } else {
            let operator = self.comparison_operator();
            (left.value.cmp(&self.read_int(env)?.value), operator)
        };
        Ok(match operator {
            b">=" => order != Ordering::Less,
            b"<=" => order != Ordering::Greater,
            b"==" | b"=" => order == Ordering::Equal,
            b"!=" | b"<>" => order != Ordering::Equal,
            b"<" => order == Ordering::Less,
            b">" => order == Ordering::Greater,
            // `if %0 mov ...` is false in ONScripter.
            _ => false,
        })
    }

    fn comparison_operator(&mut self) -> &'static [u8] {
        const OPERATORS: [&[u8]; 8] = [b">=", b"<=", b"==", b"!=", b"<>", b"<", b">", b"="];
        let rest = &self.text[self.pos..];
        let found = OPERATORS
            .into_iter()
            .find(|o| rest.starts_with(o))
            .unwrap_or_default();
        self.pos += found.len();
        found
    }

    /// Whether `word`, in lower case, is next, in any case. Like ONScripter this does not
    /// check that the word ends there.
    pub fn peek(&self, word: &[u8]) -> bool {
        let rest = &self.text[self.space(self.pos)..];
        rest.get(..word.len())
            .is_some_and(|w| w.eq_ignore_ascii_case(word))
    }

    /// Skips `word`, such as the `=`, `to` and `step` of a `for`, if it is next.
    pub fn eat(&mut self, word: &[u8]) -> bool {
        let found = self.peek(word);
        if found {
            self.pos = self.space(self.pos) + word.len();
        }
        found
    }

    fn nested<T>(&mut self, at: usize, f: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        if self.depth == MAX_DEPTH {
            return Err(Error::TooDeep { at });
        }
        self.depth += 1;
        let result = f(self);
        self.depth -= 1;
        result
    }

    /// Reads the letters, digits and `_` at `pos`, in lower case.
    fn word(&self, pos: &mut usize) -> Vec<u8> {
        let start = *pos;
        *pos = self.name_end(start);
        self.text[start..*pos].to_ascii_lowercase()
    }

    fn star_name(&self, pos: &mut usize) -> Vec<u8> {
        *pos = self.space(*pos + 1);
        let mut name = vec![b'*'];
        name.extend(self.word(pos));
        name
    }

    /// Reads operations in the order that ONScripter does: `*`, `/` and `mod` first, and
    /// otherwise from the left.
    ///
    /// If an operator is not followed by a number, it is left unread, and the source is
    /// [`Source::None`] even though the value so far is returned. `if` depends on this.
    fn expression(&mut self, pos: &mut usize, env: &dyn Env) -> Result<i32> {
        let mut total = self.operand(pos, env)?.unwrap_or(0);
        let Some((mut op, mut right)) = self.next_operation(pos, env)? else {
            return Ok(total);
        };
        while let Some((next_op, next)) = self.next_operation(pos, env)? {
            if !op.binds_tightly() && next_op.binds_tightly() {
                right = calculate(right, next_op, next, *pos)?;
            } else {
                total = calculate(total, op, right, *pos)?;
                op = next_op;
                right = next;
            }
        }
        self.source = Source::Const;
        calculate(total, op, right, *pos)
    }

    fn next_operation(&mut self, pos: &mut usize, env: &dyn Env) -> Result<Option<(Op, i32)>> {
        let start = self.space(*pos);
        *pos = start;
        let op = match self.byte(start) {
            Some(b'+') => Op::Add,
            Some(b'-') => Op::Sub,
            Some(b'*') => Op::Mul,
            Some(b'/') => Op::Div,
            Some(b'm') if self.is_mod(start) => Op::Mod,
            _ => return Ok(None),
        };
        *pos += if op == Op::Mod { 3 } else { 1 };
        let value = self.operand(pos, env)?;
        if value.is_none() {
            *pos = start;
        }
        Ok(value.map(|value| (op, value)))
    }

    fn is_mod(&self, pos: usize) -> bool {
        self.text[pos..].starts_with(b"mod")
            && matches!(
                self.byte(pos + 3),
                Some(b' ' | b'\t' | b'$' | b'%' | b'?' | b'0'..=b'9')
            )
    }

    /// Reads a number or a bracket. Nothing is consumed if neither is there.
    fn operand(&mut self, pos: &mut usize, env: &dyn Env) -> Result<Option<i32>> {
        let start = self.space(*pos);
        *pos = start;
        let minus = self.byte(start) == Some(b'-');
        if minus {
            *pos = self.space(start + 1);
        }
        let value = if self.byte(*pos) == Some(b'(') {
            let open = *pos;
            *pos += 1;
            let value = self.nested(open, |r| r.expression(pos, env))?;
            self.expect(pos, b')', "`)`")?;
            if self.source != Source::None {
                self.source = Source::Const;
            }
            value
        } else {
            let value = self.int_term(pos, env)?;
            if self.source == Source::None {
                *pos = start;
                return Ok(None);
            }
            value
        };
        if minus && self.source != Source::None {
            self.source = Source::Const;
        }
        Ok(Some(if minus { value.wrapping_neg() } else { value }))
    }

    fn expect(&self, pos: &mut usize, byte: u8, what: &'static str) -> Result<()> {
        *pos = self.space(*pos);
        if self.byte(*pos) != Some(byte) {
            return Err(Error::Expected { what, at: *pos });
        }
        *pos += 1;
        Ok(())
    }

    /// Reads a number, a number alias, `%n` or `?n[i]`.
    fn int_term(&mut self, pos: &mut usize, env: &dyn Env) -> Result<i32> {
        *pos = self.space(*pos);
        let start = *pos;
        match self.byte(start) {
            Some(b'%' | b'?') => {
                let var = self.var_ref(pos, env)?;
                let value = match &var {
                    Some(VarRef::Int(n)) => env.int(*n),
                    Some(VarRef::Array { n, indexes }) => {
                        env.array(*n, indexes).ok_or(Error::BadArrayAccess {
                            array: *n,
                            at: start,
                        })?
                    }
                    _ => 0,
                };
                self.source = var.map_or(Source::None, Source::Var);
                Ok(value)
            }
            Some(b'0'..=b'9') => {
                let mut value = 0i32;
                while let Some(digit @ b'0'..=b'9') = self.byte(*pos) {
                    value = value.wrapping_mul(10).wrapping_add(i32::from(digit - b'0'));
                    *pos += 1;
                }
                self.source = Source::Const;
                Ok(value)
            }
            _ => {
                let word = self.word(pos);
                let value = if word.is_empty() {
                    None
                } else {
                    env.num_alias(&word)
                };
                self.source = if value.is_some() {
                    Source::Const
                } else {
                    Source::None
                };
                if value.is_none() {
                    *pos = start;
                }
                Ok(value.unwrap_or(0))
            }
        }
    }

    fn var_ref(&mut self, pos: &mut usize, env: &dyn Env) -> Result<Option<VarRef>> {
        let start = *pos;
        let kind = match self.byte(start) {
            Some(kind @ (b'%' | b'$' | b'?')) => kind,
            _ => return Ok(None),
        };
        *pos += 1;
        let n = self.nested(start, |r| r.int_term(pos, env))?;
        Ok(Some(match kind {
            b'%' => VarRef::Int(n),
            b'$' => VarRef::Str(n),
            _ => VarRef::Array {
                n,
                indexes: self.indexes(pos, env)?,
            },
        }))
    }

    fn indexes(&mut self, pos: &mut usize, env: &dyn Env) -> Result<Vec<i32>> {
        *pos = self.space(*pos);
        let mut indexes = Vec::new();
        while self.byte(*pos) == Some(b'[') {
            let open = *pos;
            if indexes.len() == MAX_INDEXES {
                return Err(Error::TooDeep { at: open });
            }
            *pos += 1;
            indexes.push(self.nested(open, |r| r.expression(pos, env))?);
            self.expect(pos, b']', "`]`")?;
        }
        Ok(indexes)
    }

    /// Reads one part of a string expression and sets the source.
    fn str_term(&mut self, pos: &mut usize, env: &dyn Env) -> Result<Vec<u8>> {
        *pos = self.space(*pos);
        let start = *pos;
        let Some(first) = self.byte(start) else {
            self.source = Source::None;
            return Ok(Vec::new());
        };
        // ONScripter keeps the opening marker, which tells the display code to use half-width
        // text.
        let marker = self
            .text_marker()
            .or((self.dialect.backtick == Backtick::Toggle).then_some(b'`'));
        let value = match first {
            b'(' => return self.nested(start, |r| r.viewed_choice(pos, env)),
            b'$' => {
                let var = self.var_ref(pos, env)?;
                let value = match &var {
                    Some(VarRef::Str(n)) => env.str(*n).to_vec(),
                    _ => Vec::new(),
                };
                self.source = var.map_or(Source::None, Source::Var);
                return Ok(value);
            }
            b'"' => {
                let end = self.text[start + 1..]
                    .iter()
                    .position(|&b| b == b'"' || b == b'\n')
                    .map_or(self.text.len(), |n| start + 1 + n);
                *pos = end + usize::from(self.byte(end) == Some(b'"'));
                self.text[start + 1..end].to_vec()
            }
            b if Some(b) == marker => {
                let end = self.find_char(start + 1, b);
                *pos = end + usize::from(self.byte(end) == Some(b));
                self.text[start..end].to_vec()
            }
            b'#' => {
                let digits = self.text[start + 1..].iter().take(6);
                *pos += 1 + digits.take_while(|b| b.is_ascii_hexdigit()).count();
                self.text[start..*pos].to_vec()
            }
            b'*' => self.star_name(pos),
            b'0'..=b'9' => {
                return Err(Error::Expected {
                    what: "a string",
                    at: start,
                });
            }
            b if is_name_byte(b) => {
                let word = self.word(pos);
                match env.str_alias(&word) {
                    Some(value) => value.to_vec(),
                    None if self.dialect.bare_word_is_string => word,
                    None => Vec::new(),
                }
            }
            _ => {
                self.source = Source::None;
                return Ok(Vec::new());
            }
        };
        self.source = Source::Const;
        Ok(value)
    }

    /// Reads `("file") "a" "b"`: `a` if the file has been viewed, and otherwise `b`.
    fn viewed_choice(&mut self, pos: &mut usize, env: &dyn Env) -> Result<Vec<u8>> {
        *pos += 1;
        let file = self.str_term(pos, env)?;
        self.expect(pos, b')', "`)`")?;
        let viewed = self.str_term(pos, env)?;
        let unviewed = self.str_term(pos, env)?;
        self.source = Source::Const;
        Ok(if env.file_viewed(&file) {
            viewed
        } else {
            unviewed
        })
    }

    /// Reads all arguments of a command by its [`Shape`].
    ///
    /// The forms are tried in order, first those that end where the command ends and then any
    /// that fit. Arguments that are left out do not appear in the result. The result
    /// is `None` for a shape without forms, and then nothing is read.
    ///
    /// ONScripter accepts a missing comma between two arguments, so its dialects get a second
    /// try without that rule, which must use up the whole command. It is still stricter than
    /// the engines, which often accept a missing argument too.
    pub fn read_args(&mut self, shape: &Shape, env: &dyn Env) -> Result<Option<Vec<ArgValue>>> {
        let passes: &[Pass] = match self.dialect.is_ponscripter() {
            true => &[Pass::Strict],
            false => &[Pass::Strict, Pass::Lax],
        };
        self.read_forms(shape, env, passes)
    }

    /// Like [`Self::read_args`] for a command that ends too early: gives the arguments that are
    /// there. To the original engines the missing ones are 0 or empty.
    pub fn read_short_args(
        &mut self,
        shape: &Shape,
        env: &dyn Env,
    ) -> Result<Option<Vec<ArgValue>>> {
        self.read_forms(shape, env, &[Pass::Short])
    }

    fn read_forms(
        &mut self,
        shape: &Shape,
        env: &dyn Env,
        passes: &[Pass],
    ) -> Result<Option<Vec<ArgValue>>> {
        let Shape::Forms(forms) = shape else {
            return Ok(None);
        };
        let begin = self.clone();
        let mut fits = None;
        for &pass in passes {
            for form in forms {
                *self = begin.clone();
                let mut values = Vec::new();
                if !matches!(self.form(form, env, &mut values, pass), Ok(true)) {
                    continue;
                }
                if self.command_ends() && (!self.comma || pass == Pass::Short) {
                    return Ok(Some(values));
                }
                if pass == Pass::Strict {
                    fits.get_or_insert((self.clone(), values));
                }
            }
        }
        *self = begin;
        let (reader, values) = fits.ok_or(Error::BadArguments { at: self.pos })?;
        *self = reader;
        Ok(Some(values))
    }

    fn command_ends(&self) -> bool {
        matches!(self.byte(self.pos), None | Some(b'\n' | b':' | b';'))
    }

    /// Reads the arguments of `form`, which are at the current position.
    fn form(
        &mut self,
        form: &Form,
        env: &dyn Env,
        values: &mut Vec<ArgValue>,
        pass: Pass,
    ) -> Result<bool> {
        for arg in form {
            let ready = pass == Pass::Lax || values.is_empty() || self.comma;
            match arg {
                _ if pass == Pass::Short && self.command_ends() => return Ok(true),
                Arg::Optional(group) | Arg::Repeat(group) => {
                    let mut again = ready;
                    while again {
                        let (before, count) = (self.clone(), values.len());
                        if !self.form(group, env, values, pass)? {
                            values.truncate(count);
                            *self = before;
                            break;
                        }
                        again = matches!(arg, Arg::Repeat(_)) && self.comma && values.len() > count;
                    }
                }
                _ if !ready => return Ok(false),
                Arg::Lines(group) => {
                    let mut found = false;
                    loop {
                        let (before, count) = (self.clone(), values.len());
                        self.comma |= !found;
                        self.next_line();
                        if !self.comma || !self.form(group, env, values, pass)? {
                            values.truncate(count);
                            *self = before;
                            break;
                        }
                        found = true;
                    }
                    if !found {
                        return Ok(false);
                    }
                }
                _ => {
                    let Some(value) = self.arg(arg, env)? else {
                        return Ok(false);
                    };
                    values.push(value);
                }
            }
        }
        Ok(true)
    }

    /// Skips line ends and the commas after them.
    fn next_line(&mut self) {
        while self.byte(self.pos) == Some(b'\n') {
            let comma = self.comma;
            self.finish(self.pos + 1);
            self.comma |= comma;
        }
    }

    fn arg(&mut self, arg: &Arg, env: &dyn Env) -> Result<Option<ArgValue>> {
        Ok(match arg {
            Arg::Int => Some(self.read_int(env)?)
                .filter(|v| v.source != Source::None)
                .map(ArgValue::Int),
            Arg::Str => Some(self.read_str(env)?)
                .filter(|v| v.source != Source::None)
                .map(ArgValue::Str),
            Arg::IntVar | Arg::StrVar | Arg::Var | Arg::Array => {
                let var = self.read_var(env)?;
                var.filter(|var| match var {
                    VarRef::Int(_) => matches!(arg, Arg::IntVar | Arg::Var),
                    VarRef::Str(_) => matches!(arg, Arg::StrVar | Arg::Var),
                    VarRef::Array { .. } => !matches!(arg, Arg::StrVar),
                })
                .map(ArgValue::Var)
            }
            Arg::ParamVar => self
                .read_param(env)?
                .map(|(target, by_ref)| ArgValue::Param { target, by_ref }),
            Arg::Label => {
                let label = self.read_str(env)?.value;
                label
                    .strip_prefix(b"*")
                    .map(|name| ArgValue::Label(name.to_ascii_lowercase()))
            }
            Arg::Color => parse_color(&self.read_str(env)?.value).map(ArgValue::Color),
            Arg::Effect => {
                let number = self.read_int(env)?;
                if number.source == Source::None {
                    return Ok(None);
                }
                let duration = if self.comma {
                    Some(self.read_int(env)?.value)
                } else {
                    None
                };
                let mask = match duration {
                    Some(_) if self.comma => Some(self.read_str(env)?.value),
                    _ => None,
                };
                Some(ArgValue::Effect {
                    number: number.value,
                    duration,
                    mask,
                })
            }
            Arg::Name => Some(self.read_name(env)?)
                .filter(|n| !n.is_empty())
                .map(ArgValue::Name),
            Arg::Word(words) => {
                let name = self.read_name(env)?;
                words
                    .iter()
                    .any(|w| w.as_bytes() == name)
                    .then_some(ArgValue::Name(name))
            }
            Arg::Either(args) => {
                for arg in args {
                    let before = self.clone();
                    if let Ok(Some(value)) = self.arg(arg, env)
                        && !(*arg == Arg::Str && self.is_unknown_alias(&before, env))
                    {
                        return Ok(Some(value));
                    }
                    *self = before;
                }
                None
            }
            Arg::Optional(_) | Arg::Repeat(_) | Arg::Lines(_) => None,
        })
    }

    /// Whether the argument at `before` is a bare word that is not a string alias, so that it
    /// may be a number alias.
    fn is_unknown_alias(&self, before: &Self, env: &dyn Env) -> bool {
        let mut pos = before.space(before.pos);
        let word = before.word(&mut pos);
        !word.is_empty() && env.str_alias(&word).is_none()
    }
}

/// How strict [`Reader::form`] is.
#[derive(Clone, Copy, PartialEq)]
enum Pass {
    /// Everything but the first argument must follow a comma.
    Strict,
    /// Commas may be missing.
    Lax,
    /// Arguments may be missing at the end.
    Short,
}

fn parse_color(text: &[u8]) -> Option<[u8; 3]> {
    let digits = text.strip_prefix(b"#").filter(|d| d.len() == 6)?;
    let digit = |i: usize| char::from(digits[i]).to_digit(16);
    let mut color = [0; 3];
    for (i, part) in color.iter_mut().enumerate() {
        *part = u8::try_from(digit(2 * i)? * 16 + digit(2 * i + 1)?).ok()?;
    }
    Some(color)
}

fn calculate(left: i32, op: Op, right: i32, at: usize) -> Result<i32> {
    Ok(match op {
        Op::Add => left.wrapping_add(right),
        Op::Sub => left.wrapping_sub(right),
        Op::Mul => left.wrapping_mul(right),
        Op::Div | Op::Mod if right == 0 => return Err(Error::DivisionByZero { at }),
        Op::Div => left.wrapping_div(right),
        Op::Mod => left.wrapping_rem(right),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Dialect, Encoding};

    /// `%n` is 10n, `$n` is `s` and n, and `?1` is a 3 by 4 array of 10i + j.
    struct TestEnv(Vec<Vec<u8>>);

    impl TestEnv {
        fn new() -> Self {
            let mut strings: Vec<_> = (0..10).map(|n| format!("s{n}").into_bytes()).collect();
            strings[8] = b"*Lab".to_vec();
            strings[9] = b"#0a0B0c".to_vec();
            Self(strings)
        }
    }

    impl Env for TestEnv {
        fn int(&self, n: i32) -> i32 {
            n.wrapping_mul(10)
        }
        fn str(&self, n: i32) -> &[u8] {
            usize::try_from(n)
                .ok()
                .and_then(|n| self.0.get(n))
                .map_or(&[], |s| s)
        }
        fn array(&self, n: i32, indexes: &[i32]) -> Option<i32> {
            let index = |i: usize| indexes.get(i).copied().unwrap_or(0);
            let inside = (0..3).contains(&index(0)) && (0..4).contains(&index(1));
            (n == 1 && inside).then(|| index(0) * 10 + index(1))
        }
        fn num_alias(&self, name: &[u8]) -> Option<i32> {
            (name == b"both").then_some(7)
        }
        fn str_alias(&self, name: &[u8]) -> Option<&[u8]> {
            (name == b"both").then_some(b"text")
        }
        fn file_viewed(&self, name: &[u8]) -> bool {
            name == b"seen.bmp"
        }
        fn label_visited(&self, name: &[u8]) -> bool {
            name == b"seen"
        }
    }

    fn reader(text: &str) -> Reader<'_> {
        Reader::new(text.as_bytes(), Dialect::onscripter(Encoding::Utf8), 0)
    }

    /// The value, whether it is usable, and the unread text.
    fn int(text: &str) -> (i32, bool, &str) {
        let mut r = reader(text);
        let arg = r.read_int(&TestEnv::new()).unwrap();
        (arg.value, arg.source != Source::None, &text[r.pos()..])
    }

    fn string(text: &str) -> (String, &str) {
        let mut r = reader(text);
        let arg = r.read_str(&TestEnv::new()).unwrap();
        (String::from_utf8(arg.value).unwrap(), &text[r.pos()..])
    }

    #[test]
    fn number_expressions() {
        for (text, value) in [
            ("12", 12),
            ("-3", -3),
            ("- 3 - -4", 1),
            ("2+3*4", 14),
            ("2*3+4", 10),
            ("20-3-2", 15),
            ("2+3*4*5-1", 61),
            ("(2+3)*4", 20),
            ("-(2+3)", -5),
            ("17 mod 5", 2),
            ("17 mod%1", 7),
            ("100/7/2", 7),
            ("%1", 10),
            ("%%1", 100),
            ("%both", 70),
            ("BOTH+1", 8),
            ("?1[2][3]", 23),
            ("?1[%0+1]", 10),
            ("4294967297", 1),
            ("2147483647+1", i32::MIN),
            ("(0-2147483647-1)/-1", i32::MIN),
        ] {
            assert_eq!(int(text), (value, true, ""), "{text}");
        }
    }

    #[test]
    fn numbers_stop_where_they_must() {
        assert_eq!(int("1 , 2"), (1, true, "2"));
        assert_eq!(int("1mov"), (1, true, "mov"));
        assert_eq!(int("1 modx"), (1, true, "modx"));
        assert_eq!(int("nope,1"), (0, false, "nope,1"));
        assert_eq!(int("\"a\""), (0, false, "\"a\""));
        // The operator stays unread if no number follows it.
        assert_eq!(int("5 + nope"), (5, false, "+ nope"));
    }

    #[test]
    fn number_errors() {
        let error = |text: &str| reader(text).read_int(&TestEnv::new()).unwrap_err();
        assert_eq!(error("1/0"), Error::DivisionByZero { at: 3 });
        assert_eq!(error("1 mod 0"), Error::DivisionByZero { at: 7 });
        assert_eq!(error("1+?1[3]"), Error::BadArrayAccess { array: 1, at: 2 });
        assert!(matches!(error("(1"), Error::Expected { at: 2, .. }));
        assert!(matches!(error("?1[1"), Error::Expected { at: 4, .. }));
        for deep in ["(", "%", "?1[", "-("] {
            assert!(
                matches!(error(&deep.repeat(100_000)), Error::TooDeep { .. }),
                "{deep}"
            );
        }
        let deep = "(".repeat(100_000);
        let error = reader(&deep).read_str(&TestEnv::new()).unwrap_err();
        assert!(matches!(error, Error::TooDeep { .. }));
    }

    #[test]
    fn string_expressions() {
        for (text, value, rest) in [
            ("\"a b\",1", "a b", "1"),
            ("\"a\" + $1 + both", "as1text", ""),
            ("\"open\nx", "open", "\nx"),
            ("#FFffFF:x", "#FFffFF", ":x"),
            ("#ff\nx", "#ff", "\nx"),
            ("* Foo_1,2", "*foo_1", "2"),
            ("nope,1", "", "1"),
            ("$%0", "s0", ""),
            ("(\"seen.bmp\") \"a\" \"b\",1", "a", "1"),
            ("(\"new.bmp\") \"a\" \"b\"", "b", ""),
            ("%1", "", "%1"),
        ] {
            assert_eq!(string(text), (value.into(), rest), "{text}");
        }
        assert!(reader("1").read_str(&TestEnv::new()).is_err());
    }

    #[test]
    fn half_width_strings_keep_their_marker() {
        let env = TestEnv::new();
        let read = |text: &'static str, dialect| {
            Reader::new(text.as_bytes(), dialect, 0)
                .read_str(&env)
                .unwrap()
                .value
        };
        assert_eq!(
            read("`a\"b`", Dialect::onscripter_en(Encoding::ShiftJis)),
            b"`a\"b"
        );
        assert_eq!(
            read("^a\"b^", Dialect::ponscripter(Encoding::Utf8)),
            b"^a\"b"
        );
        assert_eq!(read("nope", Dialect::ponscripter(Encoding::Utf8)), b"nope");
    }

    #[test]
    fn sources_and_reread() {
        let env = TestEnv::new();
        let mut r = reader("%1,%1+1,?1[2],both,$1,$1+$2");
        assert_eq!(
            r.read_int(&env).unwrap().source,
            Source::Var(VarRef::Int(1))
        );
        assert!(r.has_more());
        assert_eq!(r.read_int(&env).unwrap().source, Source::Const);
        let array = VarRef::Array {
            n: 1,
            indexes: vec![2],
        };
        assert_eq!(r.read_int(&env).unwrap().source, Source::Var(array.clone()));
        r.reread();
        assert_eq!(r.read_var(&env).unwrap(), Some(array));
        assert_eq!(r.read_int(&env).unwrap().value, 7);
        r.reread();
        assert_eq!(r.read_str(&env).unwrap().value, b"text");
        assert_eq!(
            r.read_str(&env).unwrap().source,
            Source::Var(VarRef::Str(1))
        );
        assert_eq!(r.read_str(&env).unwrap().source, Source::Const);
        assert!(!r.has_more());
    }

    #[test]
    fn names_and_parameters() {
        let env = TestEnv::new();
        let mut r = reader("Foo,*Bar,$1,i%1,s$2,%3,x");
        assert_eq!(r.read_name(&env).unwrap(), b"foo");
        assert_eq!(r.read_name(&env).unwrap(), b"*bar");
        assert_eq!(r.read_name(&env).unwrap(), b"s1");
        assert_eq!(r.read_param(&env).unwrap(), Some((VarRef::Int(1), true)));
        assert_eq!(r.read_param(&env).unwrap(), Some((VarRef::Str(2), true)));
        assert_eq!(r.read_param(&env).unwrap(), Some((VarRef::Int(3), false)));
        assert_eq!(r.read_param(&env).unwrap(), None);
        assert!(r.peek(b"x"));
    }

    #[test]
    fn conditions() {
        let env = TestEnv::new();
        for (text, expected) in [
            ("%1=10 x", true),
            ("%1 == 11 x", false),
            ("%1>=10 && %1 <= 10 x", true),
            ("%1<>10 & 1=1 x", false),
            ("1=2 | 2=2 x", true),
            ("1=1 || 1=2 | 1=3 x", true),
            ("1=2 | 1=3 x", false),
            ("$1=\"s1\" x", true),
            ("$1 < \"s2\" & $1 != \"s1\" x", false),
            ("fchk \"seen.bmp\" x", true),
            ("lchk *Seen & fchk \"new.bmp\" x", false),
            ("%1 x", false),
        ] {
            let mut r = reader(text);
            assert_eq!(r.read_condition(&env, false), Ok(expected), "{text}");
            if expected {
                assert_eq!(&text[r.pos()..], "x", "{text}");
            }
        }
        assert_eq!(reader("1=2 & 1=2 x").read_condition(&env, true), Ok(true));
        assert!(
            reader("1=1 & 1=1 | 1=1 x")
                .read_condition(&env, false)
                .is_err()
        );
    }

    #[test]
    fn for_keywords() {
        let env = TestEnv::new();
        let mut r = reader("%0 = 1 TO 5 step 2");
        assert_eq!(r.read_var(&env).unwrap(), Some(VarRef::Int(0)));
        assert!(r.eat(b"=") && !r.eat(b"to"));
        assert_eq!(r.read_int(&env).unwrap().value, 1);
        assert!(r.eat(b"to"));
        assert_eq!(r.read_int(&env).unwrap().value, 5);
        assert!(r.eat(b"step"));
        assert_eq!(r.read_int(&env).unwrap().value, 2);
    }

    #[test]
    fn short_args() {
        let shape = "int,str,[int],int,int".parse().unwrap();
        for (text, count) in [
            ("1,\"a\"", 2),
            ("1,\"a\", :x", 2),
            ("", 0),
            ("1,\"a\",2,3", 4),
        ] {
            let mut r = reader(text);
            let values = r.read_short_args(&shape, &TestEnv::new()).unwrap();
            assert_eq!(values.unwrap().len(), count, "{text}");
        }
        assert!(
            reader("1,2")
                .read_short_args(&shape, &TestEnv::new())
                .is_err()
        );
    }

    /// The arguments in a compact form, then `>` and the unread text.
    fn args(shape: &str, text: &str) -> String {
        let mut r = reader(text);
        let Ok(values) = r.read_args(&shape.parse().unwrap(), &TestEnv::new()) else {
            assert_eq!(r.pos(), 0);
            return "error".into();
        };
        let lossy = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
        let show = |value: &ArgValue| match value {
            ArgValue::Int(v) => v.value.to_string(),
            ArgValue::Str(v) => format!("{:?}", lossy(&v.value)),
            ArgValue::Var(v) => format!("{v:?}"),
            ArgValue::Param { target, by_ref } => format!("{target:?} {by_ref}"),
            ArgValue::Label(l) => format!("*{}", lossy(l)),
            ArgValue::Color(c) => format!("{c:?}"),
            ArgValue::Effect {
                number,
                duration,
                mask,
            } => {
                format!("{number}/{duration:?}/{:?}", mask.as_deref().map(lossy))
            }
            ArgValue::Name(n) => lossy(n),
        };
        let values: Vec<_> = values.unwrap().iter().map(show).collect();
        format!("{}>{}", values.join(" "), &text[r.pos()..])
    }

    #[test]
    fn commands_that_scripts_write_loosely() {
        let env = TestEnv::new();
        for (line, count) in [("vsp 300 0", 2), ("vsp 30", 1), ("bg black", 1)] {
            let (name, args) = line.split_once(' ').unwrap();
            let shape = &crate::commands::find(name.as_bytes()).unwrap().shape;
            let mut r = reader(args);
            let values = r.read_args(shape, &env).unwrap().unwrap();
            assert_eq!((values.len(), r.pos()), (count, args.len()), "{line}");
        }
    }

    #[test]
    fn ponscripter_needs_commas() {
        let mut r = Reader::new(b"1 2", Dialect::ponscripter(Encoding::Utf8), 0);
        let shape = "int,int".parse().unwrap();
        assert!(r.read_args(&shape, &TestEnv::new()).is_err());
    }

    #[test]
    fn shaped_arguments() {
        for (shape, text, expected) in [
            ("-", ":x", ">:x"),
            ("ivar,int | svar,str", "%1,2", "Int(1) 2>"),
            ("ivar,int | svar,str", "$1,both", "Str(1) \"text\">"),
            ("int,[int]", "1", "1>"),
            ("int,[int]", "1,2:x", "1 2>:x"),
            ("int,[int,[str]]", "1,2,\"a\"", "1 2 \"a\">"),
            ("[int,int,[str]]", "\nx", ">\nx"),
            ("[label]", "*a", "*a>"),
            (
                "<str,label>...",
                "\"a\",*x,\n\"b\",$8\nc",
                "\"a\" *x \"b\" *lab>\nc",
            ),
            (
                "<str,label>...",
                "\n\n \"a\",*x\n,\"b\",*y,\nc",
                "\"a\" *x \"b\" *y>\nc",
            ),
            (
                "ivar,<str>...",
                "%1,\"a\"\n\n,\"b\" c",
                "Int(1) \"a\" \"b\">c",
            ),
            ("<str,label>...", "\"a\",*x mov", "\"a\" *x>mov"),
            ("<str,label>...", "\nmov", "error"),
            ("int,int", "1,\n2", "error"),
            (
                "{black white},effect | color,effect | str,effect",
                "White,1",
                "white 1/None/None>",
            ),
            (
                "{black white},effect | color,effect | str,effect",
                "$9,2,3",
                "[10, 11, 12] 2/Some(3)/None>",
            ),
            (
                "{black white},effect | color,effect | str,effect",
                "$1,2,3,both",
                "\"s1\" 2/Some(3)/Some(\"text\")>",
            ),
            ("str/int,[str/int]...", "\"a\",1,both", "\"a\" 1 \"text\">"),
            ("str,[{pos},int],[{loop}]", "\"a\",loop", "\"a\" loop>"),
            (
                "str,[{pos},int],[{loop}]",
                "\"a\",pos,1,loop",
                "\"a\" pos 1 loop>",
            ),
            ("arr,int", "?1[2],3", "Array { n: 1, indexes: [2] } 3>"),
            ("pvar,[pvar]...", "i%1,$2", "Int(1) true Str(2) false>"),
            ("int", "1 mov", "1>mov"),
            ("int | int,int", "1,2", "1 2>"),
            ("int,int", "1", "error"),
            ("int,int", "1 2", "1 2>"),
            ("int,int", "1 2 3", "error"),
            ("int,[int,[int]]", "300 0", "300 0>"),
            ("int,[int,[int]]", "30", "30>"),
            (
                "{black white},[effect] | color,[effect] | str,[effect]",
                "black",
                "black>",
            ),
            ("ivar", "1", "error"),
            ("label", "\"a\"", "error"),
        ] {
            assert_eq!(args(shape, text), expected, "{shape} on {text}");
        }
        let special = reader("1").read_args(&Shape::Special, &TestEnv::new());
        assert_eq!(special, Ok(None));
    }
}
