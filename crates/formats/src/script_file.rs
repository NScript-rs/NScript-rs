// SPDX-License-Identifier: GPL-2.0-or-later
// Ported from ONScripter (ScriptHandler.cpp), Copyright (c) 2001-2020 Ogapee. All rights reserved.
// The nt2 and nt3 decoders are from OnscripterYuri, (c) 2022-2023 yurisizuku.

//! Finding, decrypting and joining a game's script files.

use crate::{Error, KeyTable, Result};
use std::collections::BTreeMap;

const SEC_KEY: [u8; 5] = [0x79, 0x57, 0x0d, 0x80, 0x04];
const NT3_HEADER: usize = 0x920;
const NT3_KEY_AT: usize = 0x91c;

/// How the bytes of a script file are scrambled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScriptCipher {
    /// `0.txt` and the other numbered parts.
    Plain,
    /// `nscript.dat`, `pscript.dat` and `.np` patches.
    Xor84,
    /// `nscr_sec.dat`.
    Sec,
    /// `nscript.___`.
    KeyTable,
    /// `onscript.nt2`, from OnscripterYuri.
    Nt2,
    /// `onscript.nt3`, from OnscripterYuri.
    Nt3,
}

/// Undoes the scrambling of one file. Line ends are left as they are.
pub fn decrypt_script(
    mut data: Vec<u8>,
    cipher: ScriptCipher,
    key_table: Option<&KeyTable>,
) -> Result<Vec<u8>> {
    match cipher {
        ScriptCipher::Plain => {}
        ScriptCipher::Xor84 => data.iter_mut().for_each(|b| *b ^= 0x84),
        ScriptCipher::Sec => {
            for (b, key) in data.iter_mut().zip(SEC_KEY.iter().cycle()) {
                *b ^= key;
            }
        }
        ScriptCipher::KeyTable => {
            let table = key_table.ok_or(Error::KeyTableRequired)?;
            data.iter_mut().for_each(|b| *b = table.decode(*b) ^ 0x84);
        }
        ScriptCipher::Nt2 => data
            .iter_mut()
            .for_each(|b| *b = (*b ^ 0x85).wrapping_sub(1)),
        ScriptCipher::Nt3 => {
            if data.len() <= NT3_HEADER {
                return Err(Error::UnexpectedEof);
            }
            let key = data[NT3_KEY_AT..NT3_HEADER].try_into().unwrap();
            let mut key = u32::from_le_bytes(key);
            data.drain(..NT3_HEADER);
            let len = data.len() as u32;
            for (i, b) in data.iter_mut().enumerate() {
                // C++ does this in 32-bit int arithmetic that wraps.
                let remaining = len.wrapping_sub(i as u32);
                key ^= u32::from(*b);
                key = key
                    .wrapping_add(u32::from(*b).wrapping_mul(remaining))
                    .wrapping_add(0x5d58_8b65);
                *b ^= key as u8;
            }
        }
    }
    Ok(data)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScriptOptions {
    /// Look for `0.utf` before `0.txt`, as Ponscripter does.
    pub prefer_utf8: bool,
    /// The highest numbered part to load. ONScripter stops at 99, while NScripter 3.06
    /// and later accept up to 9999.
    pub max_part: u16,
}

impl Default for ScriptOptions {
    fn default() -> Self {
        Self {
            prefer_utf8: false,
            max_part: 99,
        }
    }
}

/// A complete script, decrypted and joined.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Script {
    /// All parts in order. Every line ends with LF, including the last.
    pub bytes: Vec<u8>,
    /// Whether the file name declares UTF-8. If not, the text is in a legacy encoding,
    /// usually Shift-JIS, but GBK in many Chinese releases.
    pub declared_utf8: bool,
    /// The files used, in order, as they are named on disk.
    pub files: Vec<String>,
}

enum Source {
    Parts(&'static str),
    Single(&'static str, ScriptCipher),
}

const LEGACY_TEXT: &[Source] = &[Source::Parts("txt")];
const UTF8_TEXT: &[Source] = &[Source::Parts("utf"), Source::Parts("utf.txt")];
const ENCRYPTED: &[Source] = &[
    Source::Single("nscr_sec.dat", ScriptCipher::Sec),
    Source::Single("nscript.___", ScriptCipher::KeyTable),
    Source::Single("nscript.dat", ScriptCipher::Xor84),
    Source::Single("onscript.nt2", ScriptCipher::Nt2),
    Source::Single("onscript.nt3", ScriptCipher::Nt3),
    Source::Single("pscript.dat", ScriptCipher::Xor84),
];

/// Loads the script from a directory listing and a function that reads a listed file.
///
/// Names are matched without regard to ASCII case. If `nscript.dat` is used, `.np`
/// patches (NScripter 3.00) are appended in numeric order.
pub fn load_script(
    names: impl IntoIterator<Item = String>,
    mut read: impl FnMut(&str) -> Result<Vec<u8>>,
    key_table: Option<&KeyTable>,
    options: &ScriptOptions,
) -> Result<Script> {
    // If names differ only in case, the exact lower-case one wins, then the first in order.
    let mut listing = BTreeMap::<String, String>::new();
    for name in names {
        let key = name.to_ascii_lowercase();
        let better = match listing.get(&key) {
            None => true,
            Some(old) => *old != key && (name == key || name < *old),
        };
        if better {
            listing.insert(key, name);
        }
    }

    let order = if options.prefer_utf8 {
        [UTF8_TEXT, LEGACY_TEXT, ENCRYPTED]
    } else {
        [LEGACY_TEXT, UTF8_TEXT, ENCRYPTED]
    };
    for source in order.into_iter().flatten() {
        let (files, cipher, declared_utf8) = match source {
            Source::Parts(suffix) => {
                let parts = numbered(&listing, suffix, options.max_part);
                if !parts.contains_key(&0) {
                    continue;
                }
                let files = parts.into_values().collect();
                (files, ScriptCipher::Plain, suffix.starts_with("utf"))
            }
            Source::Single(name, cipher) => {
                let Some(file) = listing.get(*name) else {
                    continue;
                };
                let mut files = vec![file.as_str()];
                if *name == "nscript.dat" {
                    files.extend(numbered(&listing, "np", 9999).into_values());
                }
                (files, *cipher, *name == "pscript.dat")
            }
        };

        let mut bytes = Vec::new();
        for file in &files {
            let data = decrypt_script(read(file)?, cipher, key_table)?;
            let data = data.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&data);
            append_lines(&mut bytes, data);
        }
        return Ok(Script {
            bytes,
            declared_utf8,
            files: files.into_iter().map(str::to_owned).collect(),
        });
    }
    Err(Error::ScriptNotFound)
}

/// Files called `<number>.<suffix>`. The least padded name wins for each number.
fn numbered<'a>(
    listing: &'a BTreeMap<String, String>,
    suffix: &str,
    max: u16,
) -> BTreeMap<u16, &'a str> {
    let mut found = BTreeMap::<u16, (usize, &str)>::new();
    for (key, name) in listing {
        let Some((digits, rest)) = key.split_once('.') else {
            continue;
        };
        if rest != suffix || digits.len() > 4 || !digits.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        let Ok(number) = digits.parse::<u16>() else {
            continue;
        };
        if number > max {
            continue;
        }
        let slot = found.entry(number).or_insert((digits.len(), name));
        if digits.len() < slot.0 {
            *slot = (digits.len(), name);
        }
    }
    found.into_iter().map(|(n, (_, name))| (n, name)).collect()
}

/// Appends one part with CR, LF and CRLF all turned into LF, ending with an LF.
fn append_lines(out: &mut Vec<u8>, data: &[u8]) {
    out.reserve(data.len() + 1);
    let mut after_cr = false;
    for &b in data {
        match b {
            b'\r' => out.push(b'\n'),
            b'\n' if after_cr => {}
            _ => out.push(b),
        }
        after_cr = b == b'\r';
    }
    if out.last() != Some(&b'\n') {
        out.push(b'\n');
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::key_table::tests::{encode, fake_exe};

    fn load(files: &[(&str, &[u8])], options: &ScriptOptions) -> Result<Script> {
        load_with(files, options, None)
    }

    fn load_with(
        files: &[(&str, &[u8])],
        options: &ScriptOptions,
        key: Option<&KeyTable>,
    ) -> Result<Script> {
        load_script(
            files.iter().map(|(n, _)| n.to_string()),
            |name| Ok(files.iter().find(|(n, _)| *n == name).unwrap().1.to_vec()),
            key,
            options,
        )
    }

    fn xor84(data: &[u8]) -> Vec<u8> {
        data.iter().map(|b| b ^ 0x84).collect()
    }

    #[test]
    fn joins_parts_in_numeric_order() {
        let files: &[(&str, &[u8])] = &[
            ("10.txt", b"ten"),
            ("0.TXT", b"*define\r\ngame\r\n"),
            ("02.txt", b"two\rtoo"),
            ("2.txt", b"two\n"),
            ("100.txt", b"hundred"),
            ("readme.txt", b"no"),
            ("1.txt.bak", b"no"),
        ];
        let script = load(files, &ScriptOptions::default()).unwrap();
        assert_eq!(script.bytes, b"*define\ngame\ntwo\nten\n");
        assert_eq!(script.files, ["0.TXT", "2.txt", "10.txt"]);
        assert!(!script.declared_utf8);

        let wide = ScriptOptions {
            max_part: 9999,
            ..Default::default()
        };
        let script = load(files, &wide).unwrap();
        assert!(script.bytes.ends_with(b"ten\nhundred\n"));
    }

    #[test]
    fn accepts_zero_padding() {
        let files: &[(&str, &[u8])] = &[("0000.txt", b"a"), ("0001.txt", b"b"), ("002.txt", b"c")];
        let script = load(files, &ScriptOptions::default()).unwrap();
        assert_eq!(script.bytes, b"a\nb\nc\n");
    }

    #[test]
    fn line_ends() {
        let mut out = Vec::new();
        append_lines(&mut out, b"a\r\nb\rc\n\r\n\r\rd");
        assert_eq!(out, b"a\nb\nc\n\n\n\nd\n");
    }

    #[test]
    fn utf8_choice_and_bom() {
        let files: &[(&str, &[u8])] = &[("0.txt", b"sjis"), ("0.utf", b"\xef\xbb\xbfutf")];
        let script = load(files, &ScriptOptions::default()).unwrap();
        assert_eq!(script.bytes, b"sjis\n");
        let prefer = ScriptOptions {
            prefer_utf8: true,
            ..Default::default()
        };
        let script = load(files, &prefer).unwrap();
        assert_eq!(script.bytes, b"utf\n");
        assert!(script.declared_utf8);
    }

    #[test]
    fn nscript_dat_with_patches() {
        let (dat, p3, p12) = (xor84(b"base"), xor84(b"three\r\n"), xor84(b"twelve"));
        let files: &[(&str, &[u8])] = &[("12.np", &p12), ("NSCRIPT.DAT", &dat), ("03.np", &p3)];
        let script = load(files, &ScriptOptions::default()).unwrap();
        assert_eq!(script.bytes, b"base\nthree\ntwelve\n");
        assert_eq!(script.files, ["NSCRIPT.DAT", "03.np", "12.np"]);
    }

    #[test]
    fn sec_key_repeats() {
        let plain = b"*define\ngame\n";
        let data: Vec<u8> = plain
            .iter()
            .zip(SEC_KEY.iter().cycle())
            .map(|(b, k)| b ^ k)
            .collect();
        // Worked by hand: '*' ^ 0x79, 'd' ^ 0x57.
        assert_eq!(data[..2], [0x53, 0x33]);
        let files: &[(&str, &[u8])] = &[("nscr_sec.dat", &data), ("nscript.dat", b"x")];
        let script = load(files, &ScriptOptions::default()).unwrap();
        assert_eq!(script.bytes, plain);
    }

    #[test]
    fn key_table_script() {
        let plain = b"*define\n";
        let data: Vec<u8> = plain.iter().map(|b| encode(b ^ 0x84)).collect();
        let files: &[(&str, &[u8])] = &[("nscript.___", &data)];
        let options = ScriptOptions::default();
        assert!(matches!(
            load(files, &options),
            Err(Error::KeyTableRequired)
        ));
        let table = KeyTable::from_exe(&fake_exe()).unwrap();
        let script = load_with(files, &options, Some(&table)).unwrap();
        assert_eq!(script.bytes, plain);
    }

    #[test]
    fn nt2_and_nt3() {
        let plain: Vec<u8> = (0..=255).collect();
        let nt2 = plain.iter().map(|b| b.wrapping_add(1) ^ 0x85).collect();
        assert_eq!(decrypt_script(nt2, ScriptCipher::Nt2, None).unwrap(), plain);

        let mut nt3 = vec![0; NT3_KEY_AT];
        nt3.extend([1, 0, 0, 0, 0x10, 0x20]);
        // First byte: key = (1 ^ 0x10) + 0x10 * 2 + 0x5d588b65 = 0x5d588b96.
        // Second: key = (0x5d588b96 ^ 0x20) + 0x20 * 1 + 0x5d588b65 = 0xbab1173b.
        let got = decrypt_script(nt3, ScriptCipher::Nt3, None).unwrap();
        assert_eq!(got, [0x10 ^ 0x96, 0x20 ^ 0x3b]);

        assert!(decrypt_script(vec![0; NT3_HEADER], ScriptCipher::Nt3, None).is_err());
    }

    #[test]
    fn missing_script() {
        let result = load(&[("readme.txt", b"")], &ScriptOptions::default());
        assert!(matches!(result, Err(Error::ScriptNotFound)));
    }
}
