// SPDX-License-Identifier: GPL-2.0-or-later
// Ported from ONScripter (ScriptParser.cpp, ScriptHandler.cpp),
// Copyright (c) 2001-2020 Ogapee. All rights reserved.

//! `kidoku.dat`, `NScrllog.dat` and `NScrflog.dat`.

use crate::{Error, Result};

const KEY: u8 = 0x84;

/// The read-text log: one bit for each byte of the decoded script.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Kidoku {
    /// The file as it is. Bit `n % 8` of byte `n / 8` stands for script offset `n`.
    pub bits: Vec<u8>,
}

impl Kidoku {
    /// An empty log. ONScripter keeps `script_len / 8` bytes. NScripter
    /// 3.07 keeps about a thousand more.
    pub fn new(script_len: usize) -> Self {
        Self {
            bits: vec![0; script_len / 8],
        }
    }

    /// Any bytes are a valid log.
    pub fn read(data: &[u8]) -> Self {
        Self {
            bits: data.to_vec(),
        }
    }

    pub fn write(&self) -> Vec<u8> {
        self.bits.clone()
    }

    pub fn is_read(&self, offset: usize) -> bool {
        self.bits
            .get(offset / 8)
            .is_some_and(|byte| byte & (1 << (offset % 8)) != 0)
    }

    /// Does nothing past the end of the log.
    pub fn mark(&mut self, offset: usize) {
        if let Some(byte) = self.bits.get_mut(offset / 8) {
            *byte |= 1 << (offset % 8);
        }
    }
}

/// Reads a label or picture log: the count, a newline, then each name between quotes.
pub fn read_log(data: &[u8]) -> Result<Vec<Vec<u8>>> {
    let newline = data.iter().position(|&b| b == b'\n');
    let newline = newline.ok_or(Error::UnexpectedEof)?;
    let (count, body) = (&data[..newline], &data[newline + 1..]);
    if count.first() == Some(&b'-') {
        return Err(Error::Negative);
    }
    let count: usize = std::str::from_utf8(count)
        .ok()
        .filter(|s| s.bytes().all(|b| b.is_ascii_digit()))
        .and_then(|s| s.parse().ok())
        .ok_or(Error::Malformed("bad log count"))?;

    // An encoded name byte can be a quote (0xA6, common in Shift_JIS). The engines stop at it.
    // When that reading fails, a name ends only where the next one starts.
    split(body, count, false).or_else(|error| split(body, count, true).map_err(|_| error))
}

fn split(mut body: &[u8], count: usize, lenient: bool) -> Result<Vec<Vec<u8>>> {
    let mut names = Vec::new();
    for index in 0..count {
        body = match body.split_first() {
            Some((b'"', rest)) => rest,
            Some(_) => return Err(Error::Malformed("log name without a quote")),
            None => return Err(Error::UnexpectedEof),
        };
        let end = if !lenient {
            body.iter().position(|&b| b == b'"')
        } else if index + 1 == count {
            body.len().checked_sub(1).filter(|&end| body[end] == b'"')
        } else {
            // The last quote pair of a run: closing quote, then opening quote.
            (0..body.len())
                .find(|&i| body[i..].starts_with(b"\"\"") && body.get(i + 2) != Some(&b'"'))
        };
        let end = end.ok_or(Error::UnexpectedEof)?;
        names.push(body[..end].iter().map(|b| b ^ KEY).collect());
        body = &body[end + 1..];
    }
    if body.is_empty() {
        Ok(names)
    } else {
        Err(Error::TrailingData)
    }
}

/// Writes a label or picture log.
///
/// The engines cannot read back a name that holds the byte 0xA6.
pub fn write_log<S: AsRef<[u8]>>(names: &[S]) -> Vec<u8> {
    let mut out = format!("{}\n", names.len()).into_bytes();
    for name in names {
        out.push(b'"');
        out.extend(name.as_ref().iter().map(|b| b ^ KEY));
        out.push(b'"');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn logs_round_trip() {
        let cases: [&[&[u8]]; 4] = [
            &[],
            &[b"START", b"DATA\\BG.JPG"],
            &[b"\x82\xa6", b"B"],
            &[b"\x82\xa6"],
        ];
        for names in cases {
            let data = write_log(names);
            assert_eq!(read_log(&data).unwrap(), names);
            for end in 0..data.len() {
                if let Ok(read) = read_log(&data[..end]) {
                    assert_eq!(write_log(&read), data[..end]);
                }
            }
        }
    }

    #[test]
    fn damaged_logs() {
        assert_eq!(read_log(b"-1\n"), Err(Error::Negative));
        assert_eq!(
            read_log(b"99999999999999999999\n"),
            Err(Error::Malformed("bad log count"))
        );
        assert_eq!(read_log(b"4000000000\n"), Err(Error::UnexpectedEof));
        assert_eq!(read_log(b"0\nx"), Err(Error::TrailingData));
    }

    #[test]
    fn kidoku() {
        let mut log = Kidoku::new(100);
        log.mark(9);
        log.mark(1000);
        assert!(log.is_read(9) && !log.is_read(8) && !log.is_read(1000));
        assert_eq!(log.write(), [0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(Kidoku::read(&log.write()), log);
    }
}
