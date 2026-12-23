// SPDX-License-Identifier: GPL-2.0-or-later

//! Checks against *Utakata*, the sample game from the official NScripter site.
//!
//! The game is not in this repository. Unpack `utakata.zip` from
//! <https://nscripter.com/archive/>, point `NSCRIPT_UTAKATA` at the folder that holds
//! `arc.nsa`, and run `cargo test -- --ignored`.

use nscript_formats::archive::ArchiveSetOptions;
use nscript_formats::{GameDir, GameFiles, ScriptOptions};

#[test]
#[ignore = "needs the Utakata sample in NSCRIPT_UTAKATA"]
fn every_file_decodes() {
    let root = std::env::var_os("NSCRIPT_UTAKATA").expect("NSCRIPT_UTAKATA is not set");
    let dir = GameDir::new(root, encoding_rs::SHIFT_JIS);

    let script = dir.load_script(None, &ScriptOptions::default()).unwrap();
    assert!(script.bytes.windows(7).any(|w| w == b"*define"));
    assert!(!script.bytes.contains(&b'\r'));

    let mut files = GameFiles::open(dir, &ArchiveSetOptions::default()).unwrap();
    let (_, archive) = files.archives_mut().iter_mut().next().unwrap();
    assert_eq!(archive.entries().len(), 21);
    for i in 0..archive.entries().len() {
        let entry = archive.entries()[i].clone();
        let name = String::from_utf8_lossy(&entry.name).into_owned();
        let data = archive.read(i).unwrap_or_else(|e| panic!("{name}: {e}"));
        let magic: &[u8] = match name.rsplit('.').next().unwrap() {
            "BMP" => b"BM",
            "WAV" => b"RIFF",
            "JPG" => b"\xff\xd8",
            "MID" => b"MThd",
            _ => b"",
        };
        assert!(data.starts_with(magic), "{name} has the wrong signature");
        if entry.compression == nscript_formats::archive::Compression::Lzss {
            assert_eq!(data.len(), entry.declared_len as usize, "{name}");
        }
        // A BMP states its own size, which checks SPB and LZSS output end to end.
        if data.starts_with(b"BM") {
            let size = u32::from_le_bytes(data[2..6].try_into().unwrap());
            assert_eq!(size as usize, data.len(), "{name}");
        }
    }
}
