// SPDX-License-Identifier: GPL-2.0-or-later

//! Files that a game writes: saves and pictures of the screen.

use std::{collections::HashMap, fs, io, path::PathBuf};

use chrono::{DateTime, Datelike, Local, Timelike};
use nscript_formats::GameDir;
use nscript_script::Encoding;

use crate::{Assets, game::codec};

/// When a file was written, in local time.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SaveTime {
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
}

/// The present time, in local time.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LocalTime {
    pub year: u32,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
}

/// Where a game keeps the files that it writes. Names are in the encoding of the script, may
/// have folders in them, and come from untrusted scripts.
pub trait Storage {
    fn read(&mut self, name: &[u8]) -> Option<Vec<u8>>;
    fn write(&mut self, name: &[u8], data: &[u8]) -> io::Result<()>;
    /// `None` if there is no such file.
    fn saved_at(&mut self, name: &[u8]) -> Option<SaveTime>;
    /// The present time, for `date` and `time`. `None` if it is not known.
    fn now(&mut self) -> Option<LocalTime> {
        None
    }
}

/// Keeps files only as long as the program runs.
#[derive(Clone, Debug, Default)]
pub struct MemoryStorage(HashMap<Vec<u8>, Vec<u8>>);

impl Storage for MemoryStorage {
    fn read(&mut self, name: &[u8]) -> Option<Vec<u8>> {
        self.0.get(&name.to_ascii_lowercase()).cloned()
    }

    fn write(&mut self, name: &[u8], data: &[u8]) -> io::Result<()> {
        self.0.insert(name.to_ascii_lowercase(), data.to_vec());
        Ok(())
    }

    fn saved_at(&mut self, name: &[u8]) -> Option<SaveTime> {
        let exists = self.0.contains_key(&name.to_ascii_lowercase());
        exists.then(SaveTime::default)
    }
}

/// A folder on disk. The original engines use the folder of the game.
#[derive(Clone, Debug)]
pub struct Folder(GameDir);

impl Folder {
    pub fn new(path: impl Into<PathBuf>, encoding: Encoding) -> Self {
        Self(GameDir::new(path, codec(encoding)))
    }
}

impl Storage for Folder {
    fn read(&mut self, name: &[u8]) -> Option<Vec<u8>> {
        fs::read(self.0.resolve(name)?).ok()
    }

    fn write(&mut self, name: &[u8], data: &[u8]) -> io::Result<()> {
        let path = self.0.locate(name).filter(|path| !path.is_dir());
        let path = path.ok_or(io::ErrorKind::InvalidInput)?;
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        // The old file stays whole if the program stops in the middle.
        let mut unfinished = path.clone().into_os_string();
        unfinished.push(".tmp");
        fs::write(&unfinished, data)?;
        fs::rename(&unfinished, &path)
    }

    fn saved_at(&mut self, name: &[u8]) -> Option<SaveTime> {
        let modified = fs::metadata(self.0.resolve(name)?).ok()?.modified().ok()?;
        let time = DateTime::<Local>::from(modified);
        Some(SaveTime {
            month: time.month(),
            day: time.day(),
            hour: time.hour(),
            minute: time.minute(),
        })
    }

    fn now(&mut self) -> Option<LocalTime> {
        let time = Local::now();
        Some(LocalTime {
            year: u32::try_from(time.year()).ok()?,
            month: time.month(),
            day: time.day(),
            hour: time.hour(),
            minute: time.minute(),
            second: time.second(),
        })
    }
}

/// The files of the game, and those that it wrote itself.
pub(crate) struct Files {
    pub assets: Box<dyn Assets>,
    pub storage: Box<dyn Storage>,
}

impl Assets for Files {
    fn read(&mut self, name: &[u8]) -> Option<Vec<u8>> {
        let own = self.assets.read(name);
        own.or_else(|| self.storage.read(name))
    }

    fn add_archive_dir(&mut self, name: &[u8]) {
        self.assets.add_archive_dir(name);
    }

    fn add_sar(&mut self, name: &[u8]) {
        self.assets.add_sar(name);
    }
}
