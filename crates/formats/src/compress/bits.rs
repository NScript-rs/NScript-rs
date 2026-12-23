// SPDX-License-Identifier: GPL-2.0-or-later
// Ported from ONScripter (DirectReader.cpp), Copyright (c) 2001-2018 Ogapee. All rights reserved.

//! MSB-first bit reader shared by the SPB and LZSS decoders.

use crate::error::{Error, Result};

pub(super) struct BitReader<'a> {
    /// What has not been moved to `window` yet.
    data: &'a [u8],
    /// The next bits, at the top.
    window: u64,
    available: u32,
}

impl<'a> BitReader<'a> {
    pub(super) fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            window: 0,
            available: 0,
        }
    }

    /// Reads `n` bits, at most 8.
    pub(super) fn read(&mut self, n: u32) -> Result<u8> {
        debug_assert!(n <= 8);
        while self.available < n {
            let (&byte, rest) = self.data.split_first().ok_or(Error::UnexpectedEof)?;
            self.data = rest;
            self.window |= u64::from(byte) << (56 - self.available);
            self.available += 8;
        }
        // Two shifts, because one by 64 is not allowed.
        let bits = (self.window >> 1 >> (63 - n)) as u8;
        self.window <<= n;
        self.available -= n;
        Ok(bits)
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
