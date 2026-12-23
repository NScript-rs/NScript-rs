// SPDX-License-Identifier: GPL-2.0-or-later

//! Opening a game directory.

use std::{error::Error, path::Path};

use nscript_formats::{GameDir, GameFiles, ScriptOptions, archive::ArchiveSetOptions};
use nscript_script::{Dialect, Encoding};
use nscript_vm::Vm;

use crate::Engine;

impl Engine {
    /// Loads the game in a directory. The engine and the encoding of its script are found from
    /// the script. `seed` starts the random numbers.
    pub fn open(directory: &Path, seed: u64) -> Result<Self, Box<dyn Error>> {
        let options = ScriptOptions {
            prefer_utf8: true,
            ..Default::default()
        };
        // The encoding matters only for file names in scripts, so not yet.
        let script = GameDir::new(directory, encoding_rs::SHIFT_JIS).load_script(None, &options)?;
        let encoding = if script.declared_utf8 {
            Encoding::Utf8
        } else {
            Encoding::detect(&script.bytes)
        };
        let is_ponscripter = |name: &String| name.eq_ignore_ascii_case("pscript.dat");
        let dialect = if script.files.iter().any(is_ponscripter) {
            Dialect::ponscripter(encoding)
        } else {
            Dialect::detect(&script.bytes, encoding)
        };
        let vm = Vm::new(script.bytes, dialect, seed)?;
        let codec = match encoding {
            Encoding::ShiftJis => encoding_rs::SHIFT_JIS,
            Encoding::Gbk => encoding_rs::GBK,
            Encoding::Utf8 => encoding_rs::UTF_8,
        };
        let files = GameFiles::open(
            GameDir::new(directory, codec),
            &ArchiveSetOptions::default(),
        )?;
        Ok(Self::new(vm, Box::new(files)))
    }
}
