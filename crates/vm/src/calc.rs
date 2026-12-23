// SPDX-License-Identifier: GPL-2.0-or-later

//! Commands that calculate and that work on strings.
//!
//! Ported from ScriptParser_command.cpp, ONScripter_command.cpp and ScriptHandler.cpp in
//! ogapee's ONScripter, Copyright (c) 2001-2020 Ogapee. Odd results are kept where scripts can
//! depend on them. Where the C code reads or writes outside a buffer, the text is cut at its
//! end instead.

use std::f64::consts::PI;

use nscript_script::{Encoding, Reader, VarRef};

use crate::{Error, Memory, Result};

/// A small generator (splitmix64), so that runs with the same seed repeat.
#[derive(Clone, Debug)]
pub struct Random {
    state: u64,
}

impl Random {
    pub fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    fn next(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// A number from `low` to `high`, both included, or `low` if `high` is less.
    fn between(&mut self, low: i32, high: i32) -> i32 {
        if high <= low {
            return low;
        }
        // At most 2^32, so the product below fits.
        let count = u64::from(high.abs_diff(low)) + 1;
        let offset = ((self.next() >> 32) * count) >> 32;
        low.wrapping_add(offset as i32)
    }
}

/// Runs a calculation or string command. Returns false if `name` is not one.
///
/// The name is in lower case without a leading `_`, and the reader is just after it. The caller
/// checks that `dim`, `intlimit` and the aliases are in the definition section.
pub(crate) fn run(
    name: &[u8],
    reader: &mut Reader<'_>,
    memory: &mut Memory,
    random: &mut Random,
    encoding: Encoding,
) -> Result<bool> {
    match name {
        b"mov" => mov(reader, memory, 1, "mov")?,
        b"mov3" => mov(reader, memory, 3, "mov3")?,
        b"mov4" => mov(reader, memory, 4, "mov4")?,
        b"mov5" => mov(reader, memory, 5, "mov5")?,
        b"mov6" => mov(reader, memory, 6, "mov6")?,
        b"mov7" => mov(reader, memory, 7, "mov7")?,
        b"mov8" => mov(reader, memory, 8, "mov8")?,
        b"mov9" => mov(reader, memory, 9, "mov9")?,
        b"mov10" => mov(reader, memory, 10, "mov10")?,
        b"movl" => mov(reader, memory, i32::MAX, "movl")?,
        b"movz" => mov_and_clear(reader, memory)?,
        b"add" => add(reader, memory)?,
        b"sub" => arithmetic(reader, memory, "sub", |a, b| Some(a.wrapping_sub(b)))?,
        b"mul" => arithmetic(reader, memory, "mul", |a, b| Some(a.wrapping_mul(b)))?,
        b"div" => arithmetic(reader, memory, "div", |a, b| {
            (b != 0).then(|| a.wrapping_div(b))
        })?,
        b"mod" => arithmetic(reader, memory, "mod", |a, b| {
            (b != 0).then(|| a.wrapping_rem(b))
        })?,
        b"inc" => step(reader, memory, "inc", 1)?,
        b"dec" => step(reader, memory, "dec", -1)?,
        b"rnd" => {
            let target = number_target(reader, memory, "rnd")?;
            let count = reader.read_int(memory)?.value;
            let value = random.between(0, count.saturating_sub(1));
            memory.set_number(&target, 0, value)?;
        }
        b"rnd2" => {
            let target = number_target(reader, memory, "rnd2")?;
            let low = reader.read_int(memory)?.value;
            let high = reader.read_int(memory)?.value;
            memory.set_number(&target, 0, random.between(low, high))?;
        }
        b"cmp" => {
            let target = number_target(reader, memory, "cmp")?;
            let left = reader.read_str(memory)?.value;
            let right = reader.read_str(memory)?.value;
            memory.set_number(&target, 0, left.cmp(&right) as i32)?;
        }
        b"len" => {
            let target = number_target(reader, memory, "len")?;
            let length = reader.read_str(memory)?.value.len();
            memory.set_number(&target, 0, i32::try_from(length).unwrap_or(i32::MAX))?;
        }
        b"mid" => mid(reader, memory, encoding)?,
        b"atoi" => {
            let target = number_target(reader, memory, "atoi")?;
            let text = reader.read_str(memory)?.value;
            memory.set_number(&target, 0, atoi(&text))?;
        }
        b"itoa" => {
            let target = string_target(reader, memory, "itoa")?;
            let value = reader.read_int(memory)?.value;
            memory.set_str(target, value.to_string().into_bytes())?;
        }
        b"itoa2" => {
            let target = string_target(reader, memory, "itoa2")?;
            let value = reader.read_int(memory)?.value;
            let text = match encoding {
                Encoding::ShiftJis | Encoding::Gbk => full_width(value, encoding),
                Encoding::Utf8 => value.to_string().into_bytes(),
            };
            memory.set_str(target, text)?;
        }
        b"sin" => trigonometry(reader, memory, "sin", f64::sin)?,
        b"cos" => trigonometry(reader, memory, "cos", f64::cos)?,
        b"tan" => trigonometry(reader, memory, "tan", f64::tan)?,
        b"intlimit" => {
            let n = reader.read_int(memory)?.value;
            let low = reader.read_int(memory)?.value;
            let high = reader.read_int(memory)?.value;
            memory.set_limits(n, low, high);
        }
        b"dim" => match reader.read_var(memory)? {
            Some(VarRef::Array { n, indexes }) => memory.declare(n, &indexes)?,
            _ => return Err(Error::Misplaced("dim")),
        },
        b"numalias" => {
            let alias = reader.read_name(memory)?;
            let value = reader.read_int(memory)?.value;
            memory.add_num_alias(alias, value);
        }
        b"stralias" => {
            let alias = reader.read_name(memory)?;
            let value = reader.read_str(memory)?.value;
            memory.add_str_alias(alias, value);
        }
        b"split" | b"splitstring" => split(reader, memory, encoding)?,
        _ => return Ok(false),
    }
    Ok(true)
}

/// Decimal digits as full-width characters, as ONScripter shows numbers in Japanese text.
pub(crate) fn full_width(value: i32, encoding: Encoding) -> Vec<u8> {
    let mut text = Vec::new();
    for digit in value.to_string().bytes() {
        match (encoding, digit) {
            (Encoding::ShiftJis, b'-') => text.extend([0x81, 0x7c]),
            (Encoding::ShiftJis, _) => text.extend([0x82, 0x4f + (digit - b'0')]),
            (Encoding::Gbk, b'-') => text.extend([0xa3, 0xad]),
            (Encoding::Gbk, _) => text.extend([0xa3, 0xb0 + (digit - b'0')]),
            (Encoding::Utf8, b'-') => text.extend("\u{ff0d}".bytes()),
            // U+FF10 to U+FF19.
            (Encoding::Utf8, _) => text.extend([0xef, 0xbc, 0x90 + (digit - b'0')]),
        }
    }
    text
}

fn number_target(
    reader: &mut Reader<'_>,
    memory: &Memory,
    command: &'static str,
) -> Result<VarRef> {
    match reader.read_var(memory)? {
        Some(target @ (VarRef::Int(_) | VarRef::Array { .. })) => Ok(target),
        _ => Err(Error::Misplaced(command)),
    }
}

fn string_target(reader: &mut Reader<'_>, memory: &Memory, command: &'static str) -> Result<i32> {
    match reader.read_var(memory)? {
        Some(VarRef::Str(n)) => Ok(n),
        _ => Err(Error::Misplaced(command)),
    }
}

/// `mov` and its longer forms, which fill up to `count` variables or elements. A string
/// variable takes one string, whatever the form.
fn mov(
    reader: &mut Reader<'_>,
    memory: &mut Memory,
    count: i32,
    command: &'static str,
) -> Result<()> {
    match reader.read_var(memory)? {
        Some(VarRef::Str(n)) => {
            let value = reader.read_str(memory)?.value;
            memory.set_str(n, value)
        }
        Some(target) => {
            let mut offset = 0;
            while offset < count && reader.has_more() {
                let value = reader.read_int(memory)?.value;
                memory.set_number(&target, offset, value)?;
                offset += 1;
            }
            Ok(())
        }
        None => Err(Error::Misplaced(command)),
    }
}

/// Ponscripter's `movz`: like `movl`, with 0 for the elements that have no value.
fn mov_and_clear(reader: &mut Reader<'_>, memory: &mut Memory) -> Result<()> {
    let target = number_target(reader, memory, "movz")?;
    for offset in 0..memory.elements_from(&target) {
        let value = match reader.has_more() {
            true => reader.read_int(memory)?.value,
            false => 0,
        };
        memory.set_number(&target, offset, value)?;
    }
    Ok(())
}

fn add(reader: &mut Reader<'_>, memory: &mut Memory) -> Result<()> {
    match reader.read_var(memory)? {
        Some(VarRef::Str(n)) => {
            let tail = reader.read_str(memory)?.value;
            let mut value = nscript_script::Env::str(memory, n).to_vec();
            value.extend(tail);
            memory.set_str(n, value)
        }
        Some(target) => {
            let left = memory.number(&target)?;
            let right = reader.read_int(memory)?.value;
            memory.set_number(&target, 0, left.wrapping_add(right))
        }
        None => Err(Error::Misplaced("add")),
    }
}

/// `sub`, `mul`, `div` and `mod`. `calculate` returns `None` for a division by zero.
fn arithmetic(
    reader: &mut Reader<'_>,
    memory: &mut Memory,
    command: &'static str,
    calculate: fn(i32, i32) -> Option<i32>,
) -> Result<()> {
    let target = number_target(reader, memory, command)?;
    let left = memory.number(&target)?;
    let right = reader.read_int(memory)?.value;
    let at = reader.start();
    let value = calculate(left, right).ok_or(nscript_script::Error::DivisionByZero { at })?;
    memory.set_number(&target, 0, value)
}

fn step(
    reader: &mut Reader<'_>,
    memory: &mut Memory,
    command: &'static str,
    by: i32,
) -> Result<()> {
    let target = number_target(reader, memory, command)?;
    let value = memory.number(&target)?.wrapping_add(by);
    memory.set_number(&target, 0, value)
}

/// `sin`, `cos` and `tan` of an angle in degrees, times 1000 and cut toward zero.
fn trigonometry(
    reader: &mut Reader<'_>,
    memory: &mut Memory,
    command: &'static str,
    function: fn(f64) -> f64,
) -> Result<()> {
    let target = number_target(reader, memory, command)?;
    let degrees = reader.read_int(memory)?.value;
    let value = function(PI * f64::from(degrees) / 180.0) * 1000.0;
    memory.set_number(&target, 0, value as i32)
}

/// `mid $n,source,start,length`. Shift-JIS and GBK count bytes and can cut a character in half.
/// UTF-8 counts characters. Both numbers are unsigned, so a negative start gives an empty
/// string and a negative length reaches the end.
fn mid(reader: &mut Reader<'_>, memory: &mut Memory, encoding: Encoding) -> Result<()> {
    let target = string_target(reader, memory, "mid")?;
    let source = reader.read_str(memory)?.value;
    let start = reader.read_int(memory)?.value as u32 as usize;
    let length = reader.read_int(memory)?.value as u32 as usize;
    let (from, to) = match encoding {
        Encoding::ShiftJis | Encoding::Gbk => (start, start.saturating_add(length)),
        Encoding::Utf8 => {
            let from = skip_chars(&source, 0, start, encoding);
            (from, skip_chars(&source, from, length, encoding))
        }
    };
    let from = from.min(source.len());
    let to = to.min(source.len());
    memory.set_str(target, source[from..to].to_vec())
}

/// Position `count` characters after `pos`, or the end of the text if that comes first.
fn skip_chars(text: &[u8], mut pos: usize, count: usize, encoding: Encoding) -> usize {
    for _ in 0..count {
        let Some(&lead) = text.get(pos) else {
            break;
        };
        pos += encoding.char_len(lead);
    }
    pos.min(text.len())
}

/// Like C's `atoi`, but a number that is too large stops at the limit.
fn atoi(text: &[u8]) -> i32 {
    let mut rest = text;
    while let [b' ' | b'\t'..=b'\r', tail @ ..] = rest {
        rest = tail;
    }
    let negative = rest.first() == Some(&b'-');
    if let [b'+' | b'-', tail @ ..] = rest {
        rest = tail;
    }
    let digits = rest.iter().take_while(|b| b.is_ascii_digit());
    digits.fold(0i32, |value, &b| {
        let digit = i32::from(b - b'0');
        value
            .saturating_mul(10)
            .saturating_add(if negative { -digit } else { digit })
    })
}

/// `split source,delimiter,var,...`. Only the first byte of the delimiter counts, and only
/// that byte is skipped, so a two-byte delimiter leaves its second byte in the next part.
fn split(reader: &mut Reader<'_>, memory: &mut Memory, encoding: Encoding) -> Result<()> {
    let source = reader.read_str(memory)?.value;
    let delimiter = reader.read_str(memory)?.value.first().copied();
    let mut rest = source.as_slice();
    while reader.has_more() {
        let mut end = 0;
        while let Some(&lead) = rest.get(end) {
            if Some(lead) == delimiter {
                break;
            }
            end += encoding.char_len(lead);
        }
        let (part, tail) = rest.split_at(end.min(rest.len()));
        match reader.read_var(memory)? {
            Some(VarRef::Str(n)) => memory.set_str(n, part.to_vec())?,
            Some(target) => memory.set_number(&target, 0, atoi(part))?,
            None => break,
        }
        rest = tail.get(1..).unwrap_or_default();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use nscript_script::{Dialect, Env, Token};

    use super::*;

    fn run_line(memory: &mut Memory, line: &[u8], encoding: Encoding) -> Result<bool> {
        let mut reader = Reader::new(line, Dialect::onscripter(encoding), 0);
        let Token::Command { name, .. } = reader.next_token() else {
            panic!("no command");
        };
        let mut random = Random::new(1);
        run(name.of(line), &mut reader, memory, &mut random, encoding)
    }

    fn sjis(memory: &mut Memory, line: &str) {
        let done = run_line(memory, line.as_bytes(), Encoding::ShiftJis);
        assert_eq!(done, Ok(true), "{line}");
    }

    fn utf8(memory: &mut Memory, line: &str) {
        let done = run_line(memory, line.as_bytes(), Encoding::Utf8);
        assert_eq!(done, Ok(true), "{line}");
    }

    fn failure(memory: &mut Memory, line: &str) -> Error {
        run_line(memory, line.as_bytes(), Encoding::ShiftJis).unwrap_err()
    }

    fn ints<const N: usize>(memory: &Memory) -> [i32; N] {
        std::array::from_fn(|i| memory.int(i as i32))
    }

    #[test]
    fn other_names_are_not_run() {
        let mut m = Memory::default();
        for line in ["mov2 %0,1", "print 1", "movie"] {
            let done = run_line(&mut m, line.as_bytes(), Encoding::ShiftJis);
            assert_eq!(done, Ok(false), "{line}");
        }
    }

    #[test]
    fn mov_numbers_and_strings() {
        let mut m = Memory::default();
        sjis(&mut m, "mov %0,2+3*4");
        sjis(&mut m, "mov %1");
        sjis(&mut m, "mov $0,\"ab\"+\"c\"");
        assert_eq!((m.int(0), m.int(1), m.str(0)), (14, 0, &b"abc"[..]));
        sjis(&mut m, "mov %0,1,2");
        assert_eq!(ints(&m), [1, 0]);
        sjis(&mut m, "mov3 $1,\"x\"");
        assert_eq!(m.str(1), b"x");
        assert_eq!(failure(&mut m, "mov 1,2"), Error::Misplaced("mov"));
        assert_eq!(failure(&mut m, "movl"), Error::Misplaced("movl"));
    }

    #[test]
    fn mov_many() {
        for count in 3..=10 {
            let mut m = Memory::default();
            sjis(&mut m, &format!("mov{count} %0,1,2,3,4,5,6,7,8,9,10,11"));
            for i in 0..11 {
                assert_eq!(m.int(i), if i < count { i + 1 } else { 0 });
            }
        }
        let mut m = Memory::default();
        sjis(&mut m, "mov %2,9");
        sjis(&mut m, "mov5 %0,1,2");
        assert_eq!(ints(&m), [1, 2, 9]);
        sjis(&mut m, "mov3 %0,,5");
        assert_eq!(ints(&m), [0, 5, 9]);
        sjis(&mut m, "movl %0,4,5,6,7,8,9,10,11,12,13,14,15");
        assert_eq!((m.int(0), m.int(11)), (4, 15));
    }

    #[test]
    fn movl_fills_the_last_dimension() {
        let mut m = Memory::default();
        sjis(&mut m, "dim ?0[2][3]");
        sjis(&mut m, "movl ?0[1],5,6,7");
        sjis(&mut m, "movl ?0[2][2],8,9");
        let at = |i, j| m.array(0, &[i, j]).unwrap();
        assert_eq!([at(1, 0), at(1, 1), at(1, 2), at(1, 3)], [5, 6, 7, 0]);
        assert_eq!([at(2, 2), at(2, 3)], [8, 9]);
        let error = failure(&mut m, "movl ?0[0][3],1,2");
        assert_eq!(error, Error::BadArrayAccess(0));
        assert_eq!(failure(&mut m, "mov ?1[0],1"), Error::BadArrayAccess(1));
    }

    #[test]
    fn movz_clears_the_rest() {
        let mut m = Memory::default();
        sjis(&mut m, "dim ?0[1][3]");
        sjis(&mut m, "movl ?0[1],5,6,7,8");
        sjis(&mut m, "movz ?0[1],1");
        assert_eq!(
            [0, 1, 2, 3].map(|i| m.array(0, &[1, i])),
            [1, 0, 0, 0].map(Some)
        );
        sjis(&mut m, "movz ?0[0][2],9");
        assert_eq!([1, 2, 3].map(|i| m.array(0, &[0, i])), [0, 9, 0].map(Some));
        assert_eq!(failure(&mut m, "movz 1"), Error::Misplaced("movz"));
    }

    #[test]
    fn add_numbers_and_strings() {
        let mut m = Memory::default();
        sjis(&mut m, "add %0,5");
        sjis(&mut m, "add %0,%0");
        sjis(&mut m, "add $0,\"a\"");
        sjis(&mut m, "add $0,$0");
        assert_eq!((m.int(0), m.str(0)), (10, &b"aa"[..]));
        sjis(&mut m, "add %0,2147483647");
        assert_eq!(m.int(0), i32::MIN + 9);
        assert_eq!(failure(&mut m, "add 1,2"), Error::Misplaced("add"));
    }

    #[test]
    fn sub_mul_div_mod() {
        let mut m = Memory::default();
        for (line, value) in [
            ("sub %0,7", -7),
            ("mul %0,-3", 21),
            ("div %0,-2", -10),
            ("mod %0,3", -1),
            ("mov %0,-2147483647-1", i32::MIN),
            ("sub %0,1", i32::MAX),
            ("mul %0,2", -2),
            ("mov %0,-2147483647-1", i32::MIN),
            ("div %0,-1", i32::MIN),
            ("mod %0,-1", 0),
        ] {
            sjis(&mut m, line);
            assert_eq!(m.int(0), value, "{line}");
        }
        for line in ["div %0,0", "mod %0,0"] {
            let zero = nscript_script::Error::DivisionByZero { at: 7 };
            assert_eq!(failure(&mut m, line), Error::Script(zero));
        }
        assert_eq!(failure(&mut m, "sub $0,1"), Error::Misplaced("sub"));
        assert_eq!(failure(&mut m, "mul 1,1"), Error::Misplaced("mul"));
    }

    #[test]
    fn inc_dec() {
        let mut m = Memory::default();
        sjis(&mut m, "dec %0");
        sjis(&mut m, "inc %1");
        assert_eq!(ints(&m), [-1, 1]);
        sjis(&mut m, "mov %0,2147483647");
        sjis(&mut m, "inc %0");
        assert_eq!(m.int(0), i32::MIN);
        sjis(&mut m, "dec %0");
        assert_eq!(m.int(0), i32::MAX);
        assert_eq!(failure(&mut m, "inc $0"), Error::Misplaced("inc"));
        assert_eq!(failure(&mut m, "dec"), Error::Misplaced("dec"));
    }

    #[test]
    fn random_range() {
        let mut random = Random::new(7);
        let mut seen = [false; 5];
        for _ in 0..200 {
            seen[(random.between(-2, 2) + 2) as usize] = true;
        }
        assert_eq!(seen, [true; 5]);
        assert_eq!(random.between(3, 3), 3);
        assert_eq!(random.between(3, -3), 3);
        assert_eq!(random.between(i32::MAX - 1, i32::MAX) | 1, i32::MAX);
        let wide: Vec<_> = (0..64)
            .map(|_| random.between(i32::MIN, i32::MAX))
            .collect();
        assert!(wide.iter().any(|&n| n < 0) && wide.iter().any(|&n| n > 0));
        let (mut a, mut b) = (Random::new(5), Random::new(5));
        for _ in 0..10 {
            assert_eq!(a.between(0, 1000), b.between(0, 1000));
        }
    }

    #[test]
    fn rnd_commands() {
        let mut m = Memory::default();
        for line in ["rnd %0,3", "rnd2 %1,5,6"] {
            sjis(&mut m, line);
        }
        assert!((0..3).contains(&m.int(0)) && (5..=6).contains(&m.int(1)));
        sjis(&mut m, "rnd %0,0");
        sjis(&mut m, "rnd2 %1,5,-5");
        assert_eq!(ints(&m), [0, 5]);
        sjis(&mut m, "rnd %0,-2147483647-1");
        assert_eq!(m.int(0), 0);
        assert_eq!(failure(&mut m, "rnd 1,2"), Error::Misplaced("rnd"));
        assert_eq!(failure(&mut m, "rnd2 $1,2,3"), Error::Misplaced("rnd2"));
    }

    #[test]
    fn cmp_and_len() {
        let mut m = Memory::default();
        for (line, value) in [
            ("cmp %0,\"a\",\"b\"", -1),
            ("cmp %0,\"b\",\"a\"", 1),
            ("cmp %0,\"ab\",\"ab\"", 0),
            ("cmp %0,\"ab\",\"a\"", 1),
            ("cmp %0,\"\u{3042}\",\"z\"", 1),
            ("len %0,\"abc\"", 3),
            ("len %0,\"\u{3042}\"", 3),
            ("len %0,$0", 0),
        ] {
            sjis(&mut m, line);
            assert_eq!(m.int(0), value, "{line}");
        }
        assert_eq!(failure(&mut m, "len $0,\"a\""), Error::Misplaced("len"));
        assert_eq!(
            failure(&mut m, "cmp 0,\"a\",\"b\""),
            Error::Misplaced("cmp")
        );
    }

    #[test]
    fn mid_bytes_and_characters() {
        let mut m = Memory::default();
        for (line, value) in [
            ("mid $0,\"abcde\",1,3", "bcd"),
            ("mid $0,\"abcde\",3,9", "de"),
            ("mid $0,\"abcde\",3,-1", "de"),
            ("mid $0,\"abcde\",-1,2", ""),
            ("mid $0,\"abcde\",5,1", ""),
            ("mid $0,\"abcde\",1,0", ""),
        ] {
            for run in [sjis, utf8] {
                run(&mut m, line);
                assert_eq!(m.str(0), value.as_bytes(), "{line}");
            }
        }
        utf8(&mut m, "mid $0,\"a\u{3042}\u{3044}b\",1,2");
        assert_eq!(m.str(0), "\u{3042}\u{3044}".as_bytes());
        utf8(&mut m, "mid $0,\"\u{3042}\",2,1");
        assert_eq!(m.str(0), b"");
        run_line(
            &mut m,
            b"mid $0,\"\x82\xa0\x82\xa2\",1,2",
            Encoding::ShiftJis,
        )
        .unwrap();
        assert_eq!(m.str(0), b"\xa0\x82");
        run_line(&mut m, b"mid $0,\"a\xe3\",1,5", Encoding::Utf8).unwrap();
        assert_eq!(m.str(0), b"\xe3");
        assert_eq!(failure(&mut m, "mid %0,\"a\",0,1"), Error::Misplaced("mid"));
    }

    #[test]
    fn atoi_like_c() {
        for (text, value) in [
            ("12", 12),
            (" \t\x0b-12x", -12),
            ("+7", 7),
            ("", 0),
            ("x1", 0),
            ("- 1", 0),
            ("+-1", 0),
            ("2147483648", i32::MAX),
            ("-2147483648", i32::MIN),
            ("-99999999999", i32::MIN),
        ] {
            assert_eq!(atoi(text.as_bytes()), value, "{text:?}");
        }
        let mut m = Memory::default();
        sjis(&mut m, "atoi %0,\"-34\"");
        assert_eq!(m.int(0), -34);
        assert_eq!(failure(&mut m, "atoi $0,\"1\""), Error::Misplaced("atoi"));
    }

    #[test]
    fn itoa_and_full_width() {
        let mut m = Memory::default();
        sjis(&mut m, "itoa $0,-120");
        assert_eq!(m.str(0), b"-120");
        sjis(&mut m, "itoa2 $0,-19");
        assert_eq!(m.str(0), b"\x81\x7c\x82\x50\x82\x58");
        utf8(&mut m, "itoa2 $0,-19");
        assert_eq!(m.str(0), b"-19");
        let wide = full_width(i32::MIN, Encoding::Utf8);
        assert_eq!(wide, "－２１４７４８３６４８".as_bytes());
        let (wide, _, failed) = encoding_rs::SHIFT_JIS.encode("－１２３４５６７８９０");
        assert!(!failed);
        assert_eq!(full_width(-1_234_567_890, Encoding::ShiftJis), &*wide);
        assert_eq!(full_width(0, Encoding::ShiftJis), b"\x82\x4f");
        assert_eq!(full_width(-9, Encoding::Gbk), b"\xa3\xad\xa3\xb9");
        assert_eq!(failure(&mut m, "itoa %0,1"), Error::Misplaced("itoa"));
        assert_eq!(failure(&mut m, "itoa2 %0,1"), Error::Misplaced("itoa2"));
    }

    #[test]
    fn sin_cos_tan() {
        let mut m = Memory::default();
        for (line, value) in [
            ("sin %0,90", 1000),
            ("sin %0,30", 499),
            ("sin %0,-90", -1000),
            ("cos %0,0", 1000),
            ("cos %0,60", 500),
            ("cos %0,180", -1000),
            ("tan %0,45", 999),
            ("tan %0,90", i32::MAX),
        ] {
            sjis(&mut m, line);
            assert_eq!(m.int(0), value, "{line}");
        }
        for name in ["sin", "cos", "tan"] {
            let error = failure(&mut m, &format!("{name} $0,1"));
            assert_eq!(error, Error::Misplaced(name));
        }
    }

    #[test]
    fn intlimit_and_dim() {
        let mut m = Memory::default();
        sjis(&mut m, "intlimit 1,0,10");
        sjis(&mut m, "mov %1,99");
        assert_eq!(m.int(1), 10);
        sjis(&mut m, "sub %1,99");
        assert_eq!(m.int(1), 0);
        sjis(&mut m, "dim ?3[2]");
        sjis(&mut m, "mov ?3[2],4");
        sjis(&mut m, "inc ?3[2]");
        sjis(&mut m, "add ?3[2],2");
        assert_eq!((m.array(3, &[2]), m.array(3, &[3])), (Some(7), None));
        assert_eq!(failure(&mut m, "dim %0"), Error::Misplaced("dim"));
    }

    #[test]
    fn aliases() {
        let mut m = Memory::default();
        sjis(&mut m, "numalias Hp,5");
        sjis(&mut m, "numalias hp,6");
        sjis(&mut m, "stralias bg,\"bg\\a.bmp\"");
        sjis(&mut m, "mov %hp,hp");
        sjis(&mut m, "mov $hp,bg");
        assert_eq!((m.int(5), m.str(5)), (5, &b"bg\\a.bmp"[..]));
    }

    #[test]
    fn split_parts() {
        let mut m = Memory::default();
        sjis(&mut m, "dim ?0[1]");
        sjis(&mut m, "split \"ab,12,,c\",\",;\",$0,%0,$1,?0[1],$2");
        assert_eq!((m.str(0), m.int(0), m.str(1)), (&b"ab"[..], 12, &b""[..]));
        assert_eq!((m.array(0, &[1]), m.str(2)), (Some(0), &b""[..]));
        sjis(&mut m, "split \"a,b\",\"\",$0,$1");
        assert_eq!((m.str(0), m.str(1)), (&b"a,b"[..], &b""[..]));
        sjis(&mut m, "split $0,\",\",$0,$1,");
        assert_eq!((m.str(0), m.str(1)), (&b"a"[..], &b"b"[..]));
        sjis(&mut m, "split \"a\",\",\"");
        // The second byte of the first character is `|`, which does not split.
        run_line(
            &mut m,
            b"split \"\x81|x|y\",\"|\",$0,$1",
            Encoding::ShiftJis,
        )
        .unwrap();
        assert_eq!((m.str(0), m.str(1)), (&b"\x81|x"[..], &b"y"[..]));
        run_line(
            &mut m,
            b"split \"a\x81Ab\",\"\x81A\",$0,$1",
            Encoding::ShiftJis,
        )
        .unwrap();
        assert_eq!((m.str(0), m.str(1)), (&b"a"[..], &b"Ab"[..]));
        utf8(&mut m, "split \"\u{3042}/\u{3044}\",\"/\",$0,$1");
        assert_eq!(m.str(1), "\u{3044}".as_bytes());
    }
}
