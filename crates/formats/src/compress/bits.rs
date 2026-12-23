// SPDX-License-Identifier: GPL-2.0-or-later
// Ported from ONScripter (DirectReader.cpp), Copyright (c) 2001-2018 Ogapee. All rights reserved.

//! MSB-first bit reader shared by the SPB and LZSS decoders.

use crate::error::{Error, Result};

pub(super) struct BitReader<'a> {
    data: &'a [u8],
    pos: usize,
    mask: u8,
}

impl<'a> BitReader<'a> {
    pub(super) fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            pos: 0,
            mask: 0x80,
        }
    }

    /// Reads `n` bits, at most 8.
    pub(super) fn read(&mut self, n: u32) -> Result<u8> {
        debug_assert!(n <= 8);
        let mut x = 0;
        for _ in 0..n {
            let byte = *self.data.get(self.pos).ok_or(Error::UnexpectedEof)?;
            x = (x << 1) | u8::from(byte & self.mask != 0);
            self.mask >>= 1;
            if self.mask == 0 {
                self.mask = 0x80;
                self.pos += 1;
            }
        }
        Ok(x)
    }
}

/// Test-only counterpart of [`BitReader`]. The last byte is padded with zero bits.
#[cfg(test)]
#[derive(Default)]
pub(super) struct BitWriter {
    pub(super) bytes: Vec<u8>,
    used: u32,
}

#[cfg(test)]
impl BitWriter {
    pub(super) fn put(&mut self, value: u32, n: u32) {
        for i in (0..n).rev() {
            if self.used == 0 {
                self.bytes.push(0);
            }
            let last = self.bytes.last_mut().unwrap();
            *last |= (((value >> i) & 1) as u8) << (7 - self.used);
            self.used = (self.used + 1) % 8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_msb_first_across_bytes() {
        let mut r = BitReader::new(&[0b1010_0000, 0b1100_0001]);
        assert_eq!(r.read(3).unwrap(), 0b101);
        assert_eq!(r.read(7).unwrap(), 0b000_0011);
        assert_eq!(r.read(6).unwrap(), 0b00_0001);
        assert!(matches!(r.read(1), Err(Error::UnexpectedEof)));
    }
}
