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
    /// the script. `seed` starts the random numbers. `fonts` gives the font for
    /// a game that has no `default.ttf`, then others for characters that it lacks. Saves go to the same directory, as in the original engines.
    pub fn open(
        directory: &Path,
        seed: u64,
        fonts: impl FnOnce(Encoding) -> Vec<Font>,
    ) -> Result<Self, Box<dyn Error>> {
        Self::open_as(directory, None, seed, fonts)
    }

    /// Like [`Engine::open`], for a script whose encoding is known.
    pub fn open_as(
        directory: &Path,
        encoding: Option<Encoding>,
        seed: u64,
        fonts: impl FnOnce(Encoding) -> Vec<Font>,
    ) -> Result<Self, Box<dyn Error>> {
        let (script, dialect) = read_script(directory, encoding)?;
        let encoding = dialect.encoding;
        let vm = Vm::new(script, dialect, seed)?;
        let mut assets = GameFiles::open(
            GameDir::new(directory, codec(encoding)),
            &ArchiveSetOptions::default(),
        )?;
        let own = Assets::read(&mut assets, b"default.ttf").and_then(Font::new);
        let mut fonts = own.into_iter().chain(fonts(encoding));
        let font = fonts.next().ok_or("no font found")?;
        let mut engine = Self::new(vm, Box::new(assets), font);
        fonts.for_each(|font| engine.text.fonts_mut().add_fallback(font));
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

/// What can be told about a game before it runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Description {
    pub encoding: Encoding,
    pub width: u32,
    pub height: u32,
    /// The window title that the script sets first.
    pub title: Option<String>,
}

impl Description {
    pub fn read(directory: &Path) -> Result<Self, Box<dyn Error>> {
        let (script, dialect) = read_script(directory, None)?;
        let encoding = dialect.encoding;
        let title = script.split(|&b| b == b'\n').find_map(|line| {
            let rest = line.trim_ascii_start().strip_prefix(b"caption")?;
            let text = rest.trim_ascii_start().strip_prefix(b"\"")?;
            let end = text.iter().position(|&b| b == b'"')?;
            let (title, _) = codec(encoding).decode_without_bom_handling(&text[..end]);
            let title = title.trim();
            (!title.is_empty()).then(|| title.to_owned())
        });
        let vm = Vm::new(script, dialect, 1)?;
        Ok(Self {
            encoding,
            width: vm.header().width,
            height: vm.header().height,
            title,
        })
    }
}

/// The script of a game, and the engine that it was written for.
fn read_script(
    directory: &Path,
    encoding: Option<Encoding>,
) -> Result<(Vec<u8>, Dialect), Box<dyn Error>> {
    let options = ScriptOptions {
        prefer_utf8: true,
        ..Default::default()
    };
    // The encoding matters only for file names in scripts, so not yet.
    let script = GameDir::new(directory, encoding_rs::SHIFT_JIS).load_script(None, &options)?;
    let encoding = encoding.unwrap_or_else(|| match script.declared_utf8 {
        true => Encoding::Utf8,
        false => Encoding::detect(&script.bytes),
    });
    let is_ponscripter = |name: &String| name.eq_ignore_ascii_case("pscript.dat");
    let dialect = if script.files.iter().any(is_ponscripter) {
        Dialect::ponscripter(encoding)
    } else {
        Dialect::detect(&script.bytes, encoding)
    };
    Ok((script.bytes, dialect))
}

pub(crate) fn codec(encoding: Encoding) -> &'static encoding_rs::Encoding {
    match encoding {
        Encoding::ShiftJis => encoding_rs::SHIFT_JIS,
        Encoding::Gbk => encoding_rs::GBK,
        Encoding::Utf8 => encoding_rs::UTF_8,
    }
}
