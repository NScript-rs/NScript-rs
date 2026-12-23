// SPDX-License-Identifier: GPL-2.0-or-later

//! Opening a game directory.

use std::{error::Error, path::Path};

use nscript_formats::{GameDir, GameFiles, ScriptOptions, archive::ArchiveSetOptions};
use nscript_script::{Dialect, Encoding};
use nscript_text::Font;
use nscript_vm::Vm;

use crate::{Assets, Engine, Folder};

impl Engine {
    /// Loads the game in a directory. The engine and the encoding of its script are found from
    /// the script. `seed` starts the random numbers. `font` gives the font for a game that has
    /// no `default.ttf`. Saves go to the same directory, as in the original engines.
    pub fn open(
        directory: &Path,
        seed: u64,
        font: impl FnOnce(Encoding) -> Option<Font>,
    ) -> Result<Self, Box<dyn Error>> {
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
        let mut assets = GameFiles::open(
            GameDir::new(directory, codec(encoding)),
            &ArchiveSetOptions::default(),
        )?;
        let own = Assets::read(&mut assets, b"default.ttf").and_then(Font::new);
        let font = own.or_else(|| font(encoding)).ok_or("no font found")?;
        let mut engine = Self::new(vm, Box::new(assets), font);
        engine.set_storage(Box::new(Folder::new(directory, encoding)));
        Ok(engine)
    }

    /// Text of the game, such as a window title, as a string.
    pub fn decode(&self, text: &[u8]) -> String {
        let codec = codec(self.vm.dialect().encoding);
        codec.decode_without_bom_handling(text).0.into_owned()
    }

    /// A file of the game, or `None` if it is missing or damaged.
    pub fn read_file(&mut self, name: &[u8]) -> Option<Vec<u8>> {
        self.files.read(name)
    }
}

pub(crate) fn codec(encoding: Encoding) -> &'static encoding_rs::Encoding {
    match encoding {
        Encoding::ShiftJis => encoding_rs::SHIFT_JIS,
        Encoding::Gbk => encoding_rs::GBK,
        Encoding::Utf8 => encoding_rs::UTF_8,
    }
}
