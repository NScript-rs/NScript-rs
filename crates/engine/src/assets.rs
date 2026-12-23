// SPDX-License-Identifier: GPL-2.0-or-later

use nscript_formats::GameFiles;

/// Where the files of a game come from.
pub trait Assets {
    /// The decompressed contents of a file, or `None` if it is missing or damaged. The name is
    /// as the script wrote it.
    fn read(&mut self, name: &[u8]) -> Option<Vec<u8>>;
}

impl Assets for GameFiles {
    fn read(&mut self, name: &[u8]) -> Option<Vec<u8>> {
        GameFiles::read(self, name).ok().flatten()
    }
}
