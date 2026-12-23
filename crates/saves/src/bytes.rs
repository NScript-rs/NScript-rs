// SPDX-License-Identifier: GPL-2.0-or-later
// Ported from ONScripter (ScriptParser.cpp), Copyright (c) 2001-2020 Ogapee. All rights reserved.

//! The primitives: little-endian i32, single bytes and NUL-terminated strings.

use crate::{Error, Result};

pub(crate) struct Reader<'a> {
    data: &'a [u8],
}

impl<'a> Reader<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self { data }
    }

    pub fn rest(&self) -> &'a [u8] {
        self.data
    }

    pub fn byte(&mut self) -> Result<u8> {
        let (&byte, rest) = self.data.split_first().ok_or(Error::UnexpectedEof)?;
        self.data = rest;
        Ok(byte)
    }

    pub fn int(&mut self) -> Result<i32> {
        let (int, rest) = self.data.split_first_chunk().ok_or(Error::UnexpectedEof)?;
        self.data = rest;
        Ok(i32::from_le_bytes(*int))
    }

    pub fn string(&mut self) -> Result<Vec<u8>> {
        let end = self.data.iter().position(|&b| b == 0);
        let end = end.ok_or(Error::UnexpectedEof)?;
        let string = self.data[..end].to_vec();
        self.data = &self.data[end + 1..];
        Ok(string)
    }
}

pub(crate) fn put_int(out: &mut Vec<u8>, int: i32) {
    out.extend_from_slice(&int.to_le_bytes());
}

/// Writes the string up to its first NUL, as the engines do, then a NUL.
pub(crate) fn put_string(out: &mut Vec<u8>, string: &[u8]) {
    out.extend(string.iter().copied().take_while(|&b| b != 0));
    out.push(0);
}
