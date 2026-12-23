// SPDX-License-Identifier: GPL-2.0-or-later
// Ported from ONScripter (ScriptParser.cpp), Copyright (c) 2001-2020 Ogapee. All rights reserved.

use crate::{Error, Result};

/// The byte substitution used by `nscript.___` and `.___` archives.
///
/// The game's EXE hides the table as the first run of 256 bytes that are all different.
#[derive(Clone, PartialEq, Eq)]
pub struct KeyTable([u8; 256]);

impl KeyTable {
    pub fn from_exe(exe: &[u8]) -> Result<Self> {
        // `start` is the beginning of the longest repeat-free run ending at `i`.
        let mut last_seen = [None::<usize>; 256];
        let mut start = 0;
        for (i, &byte) in exe.iter().enumerate() {
            if let Some(previous) = last_seen[usize::from(byte)].replace(i) {
                start = start.max(previous + 1);
            }
            if i + 1 - start == 256 {
                let mut table = [0; 256];
                for (value, &encoded) in exe[start..=i].iter().enumerate() {
                    table[usize::from(encoded)] = value as u8;
                }
                return Ok(Self(table));
            }
        }
        Err(Error::Malformed("the EXE holds no key table"))
    }

    pub fn decode(&self, byte: u8) -> u8 {
        self.0[usize::from(byte)]
    }

    pub fn decode_in_place(&self, bytes: &mut [u8]) {
        for byte in bytes {
            *byte = self.decode(*byte);
        }
    }
}

impl std::fmt::Debug for KeyTable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("KeyTable(..)")
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// An EXE whose table maps `encode(b)` back to `b`.
    pub(crate) fn fake_exe() -> Vec<u8> {
        let mut exe = b"MZ some code, some repeats, MZ".to_vec();
        exe.extend((0..=255).map(encode));
        exe.extend(b"trailing");
        exe
    }

    pub(crate) fn encode(byte: u8) -> u8 {
        byte.wrapping_mul(7).wrapping_add(90)
    }

    #[test]
    fn finds_the_table_and_inverts_it() {
        let table = KeyTable::from_exe(&fake_exe()).unwrap();
        for byte in 0..=255 {
            assert_eq!(table.decode(encode(byte)), byte);
        }
    }

    #[test]
    fn run_may_start_inside_a_near_miss() {
        // 0..=254, then 0 again, then 255: the run starts at the second byte.
        let mut exe: Vec<u8> = (0..=254).collect();
        exe.extend([0, 255]);
        let table = KeyTable::from_exe(&exe).unwrap();
        assert_eq!(table.decode(1), 0);
        assert_eq!(table.decode(0), 254);
        assert_eq!(table.decode(255), 255);
    }

    #[test]
    fn no_table() {
        assert!(KeyTable::from_exe(&[]).is_err());
        assert!(KeyTable::from_exe(&(0..=254).collect::<Vec<_>>()).is_err());
    }
}
