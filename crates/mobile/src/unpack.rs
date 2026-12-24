// SPDX-License-Identifier: GPL-2.0-or-later

//! Unpacks zip, 7z and rar archives.

use nscript_host::{translate, translate_with};
use std::{
    error::Error,
    fs::{self, File},
    io::{self, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
};

type Result<T> = std::result::Result<T, Box<dyn Error + Send + Sync>>;

/// Hears about the bytes that were written, out of how many, and answers whether to go on.
pub type Progress<'a> = &'a mut dyn FnMut(u64, u64) -> bool;

/// Unpacks an archive into an empty folder.
pub fn unpack(mut archive: File, folder: &Path, progress: Progress<'_>) -> Result<()> {
    let mut start = [0; 8];
    let len = archive.read(&mut start)?;
    archive.seek(SeekFrom::Start(0))?;
    match &start[..len] {
        [b'P', b'K', ..] => unpack_zip(archive, folder, progress),
        [b'7', b'z', 0xbc, 0xaf, 0x27, 0x1c, ..] => unpack_7z(archive, folder, progress),
        [b'R', b'a', b'r', b'!', ..] => unpack_rar(archive, folder, progress),
        _ => Err(translate("This file is not a zip, 7z or rar archive.").into()),
    }
}

/// Counts what is written, and stops when the player does not want to go on.
struct Counter<'a> {
    done: u64,
    total: u64,
    progress: Progress<'a>,
}

impl Counter<'_> {
    fn add(&mut self, bytes: usize) -> io::Result<()> {
        self.done += bytes as u64;
        match (self.progress)(self.done, self.total) {
            true => Ok(()),
            false => Err(io::Error::other("Stopped.")),
        }
    }

    fn copy(&mut self, from: &mut dyn Read, path: &Path) -> io::Result<()> {
        let mut out = Counted {
            file: create(path)?,
            counter: self,
        };
        // Archives can lie about their sizes, so the disk is the limit.
        io::copy(from, &mut out)?;
        Ok(())
    }
}

struct Counted<'a, 'b> {
    file: File,
    counter: &'a mut Counter<'b>,
}

impl Write for Counted<'_, '_> {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        let len = self.file.write(data)?;
        self.counter.add(len)?;
        Ok(len)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

fn create(path: &Path) -> io::Result<File> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    File::create(path)
}

/// The place of an archived file, or `None` if its name would lead out of the folder.
pub fn place(folder: &Path, name: &str) -> Option<PathBuf> {
    let mut path = folder.to_owned();
    let mut is_empty = true;
    for part in name.split(['/', '\\']) {
        match part {
            "" | "." => continue,
            ".." => return None,
            _ if part.contains(['\0', ':']) => return None,
            _ => path.push(part),
        }
        is_empty = false;
    }
    (!is_empty).then_some(path)
}

/// What a Mac or Windows adds to archives.
fn is_clutter(name: &str) -> bool {
    name.starts_with("__MACOSX/") || name.ends_with(".DS_Store") || name.ends_with("Thumbs.db")
}

fn unpack_zip(archive: File, folder: &Path, progress: Progress<'_>) -> Result<()> {
    let mut zip = zip::ZipArchive::new(io::BufReader::new(archive))?;
    let mut names = Vec::new();
    let mut total = 0;
    for i in 0..zip.len() {
        let file = zip.by_index_raw(i)?;
        names.push(file.name_raw().to_vec());
        total += file.size();
    }
    let names = decode_names(&names);
    let mut counter = Counter {
        done: 0,
        total,
        progress,
    };
    for (i, name) in names.iter().enumerate() {
        let mut file = zip.by_index(i)?;
        if file.is_dir() || is_clutter(name) {
            continue;
        }
        let path =
            place(folder, name).ok_or_else(|| translate_with("Unsafe file name: {}", name))?;
        counter.copy(&mut file, &path)?;
    }
    Ok(())
}

/// Names in zip files made in Japan or China are often in the encoding of that country,
/// without a word about it.
fn decode_names(names: &[Vec<u8>]) -> Vec<String> {
    let all = names.join(&b'\n');
    // Names are too short for `Encoding::detect`: Chinese ones often are possible in Japanese
    // too, but full of letters that nobody uses in names.
    let is_odd = |c: char| matches!(c, '\u{fffd}' | '\u{e000}'..='\u{f8ff}' | '｡'..='ﾟ');
    let oddities = |codec: &'static encoding_rs::Encoding| {
        let (text, _) = codec.decode_without_bom_handling(&all);
        text.chars().filter(|&c| is_odd(c)).count()
    };
    let is_chinese = oddities(encoding_rs::GBK) < oddities(encoding_rs::SHIFT_JIS);
    let codec = match is_chinese {
        true => encoding_rs::GBK,
        false => encoding_rs::SHIFT_JIS,
    };
    let decode = |name: &Vec<u8>| match str::from_utf8(name) {
        Ok(name) => name.to_owned(),
        Err(_) => codec.decode_without_bom_handling(name).0.into_owned(),
    };
    names.iter().map(decode).collect()
}

fn unpack_7z(archive: File, folder: &Path, progress: Progress<'_>) -> Result<()> {
    let password = sevenz_rust2::Password::empty();
    let mut reader = sevenz_rust2::ArchiveReader::new(archive, password)?;
    let total = reader.archive().files.iter().map(|f| f.size()).sum();
    let mut counter = Counter {
        done: 0,
        total,
        progress,
    };
    reader.for_each_entries(|entry, data| {
        let name = entry.name();
        if entry.is_directory() || is_clutter(name) {
            return Ok(true);
        }
        let path = place(folder, name)
            .ok_or_else(|| io::Error::other(translate_with("Unsafe file name: {}", name)))?;
        counter.copy(data, &path)?;
        Ok(true)
    })?;
    Ok(())
}

fn unpack_rar(archive: File, folder: &Path, progress: Progress<'_>) -> Result<()> {
    let limits = rar_reader::Limits::default();
    let mut rar = rar_reader::Archive::with_limits(archive, limits)?;
    let files: Vec<_> = (rar.entries().iter().enumerate())
        .filter(|(_, entry)| entry.is_file())
        .map(|(i, entry)| Ok((i, entry.sanitized_path()?)))
        .collect::<Result<_>>()?;
    let total = rar.entries().iter().map(|entry| entry.size).sum();
    let mut counter = Counter {
        done: 0,
        total,
        progress,
    };
    for (i, name) in files {
        if is_clutter(&name) {
            continue;
        }
        let path =
            place(folder, &name).ok_or_else(|| translate_with("Unsafe file name: {}", &name))?;
        let mut out = Counted {
            file: create(&path)?,
            counter: &mut counter,
        };
        rar.extract(i, &mut out)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places() {
        let folder = Path::new("/games/a");
        let at = |name| place(folder, name);
        assert_eq!(at("x\\y.nsa"), Some("/games/a/x/y.nsa".into()));
        assert_eq!(at("./0.txt"), Some("/games/a/0.txt".into()));
        assert_eq!(at("/etc/passwd"), Some("/games/a/etc/passwd".into()));
        for bad in ["../0.txt", "x/../../y", "c:\\x", "", "/"] {
            assert_eq!(at(bad), None, "{bad}");
        }
    }

    #[test]
    fn names_of_two_countries() {
        let gbk = [
            b"\xd4\xc2\xbc\xa7/0.txt".to_vec(),
            b"\xcd\xf2\xbb\xaa\xbe\xb5.nsa".to_vec(),
        ];
        assert_eq!(decode_names(&gbk), ["月姬/0.txt", "万华镜.nsa"]);
        let sjis = [b"\x82\xd0\x82\xae\x82\xe7\x82\xb5/0.txt".to_vec()];
        assert_eq!(decode_names(&sjis), ["ひぐらし/0.txt"]);
        assert_eq!(decode_names(&["月姬/a".into()]), ["月姬/a"]);
    }
}
