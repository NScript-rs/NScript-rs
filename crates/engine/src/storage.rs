// SPDX-License-Identifier: GPL-2.0-or-later

//! Files that a game writes: saves and pictures of the screen.

use std::{collections::HashMap, fs, io, path::PathBuf, time::SystemTime};

use chrono::{DateTime, Datelike, Timelike};
use nscript_formats::GameDir;
use nscript_render::{DecodedImage, decode_image};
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

#[cfg(not(target_family = "wasm"))]
fn local(time: SystemTime) -> DateTime<chrono::Local> {
    time.into()
}

/// Minutes from UTC to the local time. A program in a web page cannot find it out itself.
#[cfg(target_family = "wasm")]
static OFFSET: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);

/// Tells how many minutes the local time is ahead of UTC.
#[cfg(target_family = "wasm")]
pub fn set_utc_offset(minutes: i32) {
    OFFSET.store(minutes, std::sync::atomic::Ordering::Relaxed);
}

#[cfg(target_family = "wasm")]
fn local(time: SystemTime) -> DateTime<chrono::FixedOffset> {
    let minutes = OFFSET.load(std::sync::atomic::Ordering::Relaxed);
    let zone = chrono::FixedOffset::east_opt(minutes.saturating_mul(60));
    let time = DateTime::<chrono::Utc>::from(time);
    time.with_timezone(&zone.unwrap_or(chrono::Offset::fix(&chrono::Utc)))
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
        let time = local(modified);
        Some(SaveTime {
            month: time.month(),
            day: time.day(),
            hour: time.hour(),
            minute: time.minute(),
        })
    }

    fn now(&mut self) -> Option<LocalTime> {
        let time = local(SystemTime::now());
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
    images: ImageCache,
}

impl Files {
    pub fn new(assets: Box<dyn Assets>) -> Self {
        Self {
            assets,
            storage: Box::<MemoryStorage>::default(),
            images: ImageCache::default(),
        }
    }

    /// Writes one of the game's own files.
    pub fn write(&mut self, name: &[u8], data: &[u8]) -> io::Result<()> {
        // It may be an image, such as a picture of the screen.
        self.images.clear();
        self.storage.write(name, data)
    }

    pub fn image(&mut self, name: &[u8]) -> Option<DecodedImage> {
        if let Some(image) = self.images.get(name) {
            return Some(image);
        }
        let image = decode_image(&self.read(name)?).ok()?;
        self.images.keep(name, &image);
        Some(image)
    }
}

/// Images that were used lately, because games often load the same ones again.
#[derive(Default)]
struct ImageCache {
    images: HashMap<Vec<u8>, (u64, DecodedImage)>,
    pixels: usize,
    uses: u64,
}

impl ImageCache {
    /// 96 MB.
    const MAX_PIXELS: usize = 24 << 20;

    fn clear(&mut self) {
        self.images.clear();
        self.pixels = 0;
    }

    fn get(&mut self, name: &[u8]) -> Option<DecodedImage> {
        self.uses += 1;
        let (last_use, image) = self.images.get_mut(name)?;
        *last_use = self.uses;
        Some(image.clone())
    }

    fn keep(&mut self, name: &[u8], image: &DecodedImage) {
        let size = image.surface.pixels().len();
        // A very large image would push out all others.
        if size > Self::MAX_PIXELS / 4 {
            return;
        }
        self.pixels += size;
        while self.pixels > Self::MAX_PIXELS {
            let oldest = self.images.iter().min_by_key(|(_, (last_use, _))| last_use);
            let Some(name) = oldest.map(|(name, _)| name.clone()) else {
                break;
            };
            if let Some((_, old)) = self.images.remove(&name) {
                self.pixels -= old.surface.pixels().len();
            }
        }
        self.images
            .insert(name.to_vec(), (self.uses, image.clone()));
    }
}

impl Assets for Files {
    fn read(&mut self, name: &[u8]) -> Option<Vec<u8>> {
        let own = self.assets.read(name);
        own.or_else(|| self.storage.read(name))
    }

    fn find_elsewhere(&self, name: &[u8]) -> Option<Vec<u8>> {
        self.assets.find_elsewhere(name)
    }

    fn add_archive_dir(&mut self, name: &[u8]) {
        self.assets.add_archive_dir(name);
    }

    fn add_sar(&mut self, name: &[u8]) {
        self.assets.add_sar(name);
    }
}
