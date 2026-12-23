// SPDX-License-Identifier: GPL-2.0-or-later

use nscript_formats::GameFiles;

/// Where the files of a game come from.
pub trait Assets {
    /// The decompressed contents of a file, or `None` if it is missing or damaged. The name is
    /// as the script wrote it.
    fn read(&mut self, name: &[u8]) -> Option<Vec<u8>>;

    /// The name of a file that is missing where the script looks for it, but is in another
    /// folder.
    fn find_elsewhere(&self, _name: &[u8]) -> Option<Vec<u8>> {
        None
    }

    /// `nsadir`: the game also has archives in this directory.
    fn add_archive_dir(&mut self, _name: &[u8]) {}

    /// `arc`: the game also has this SAR archive.
    fn add_sar(&mut self, _name: &[u8]) {}
}

impl Assets for GameFiles {
    fn read(&mut self, name: &[u8]) -> Option<Vec<u8>> {
        GameFiles::read(self, name).ok().flatten()
    }

    fn find_elsewhere(&self, name: &[u8]) -> Option<Vec<u8>> {
        self.dir().find_elsewhere(name)
    }

    // As in the original engines, a damaged archive is left out.
    fn add_archive_dir(&mut self, name: &[u8]) {
        let _ = GameFiles::add_archive_dir(self, name);
    }

    fn add_sar(&mut self, name: &[u8]) {
        let _ = GameFiles::add_sar(self, name);
    }
}
