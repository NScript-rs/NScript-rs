// SPDX-License-Identifier: GPL-2.0-or-later

//! A game directory: loose files first, then archives.

use crate::archive::{ArchiveKind, ArchiveSet, ArchiveSetOptions, Compression, decompress};
use crate::{KeyTable, Result, Script, ScriptOptions, load_script};
use encoding_rs::Encoding;
use std::{fs, path::PathBuf};

/// Finds files the way Windows would, on any system.
#[derive(Debug, Clone)]
pub struct GameDir {
    root: PathBuf,
    encoding: &'static Encoding,
}

impl GameDir {
    /// `encoding` is what the game uses for file names, normally Shift-JIS.
    pub fn new(root: impl Into<PathBuf>, encoding: &'static Encoding) -> Self {
        Self {
            root: root.into(),
            encoding,
        }
    }

    /// Finds an existing file from the name a script uses. ASCII case is ignored and `\`
    /// and `/` are equal. Names that would leave the game directory are not found.
    pub fn resolve(&self, name: &[u8]) -> Option<PathBuf> {
        self.locate(name).filter(|path| path.is_file())
    }

    /// Like [`GameDir::resolve`], but gives the path for a new file if there is none yet.
    pub fn locate(&self, name: &[u8]) -> Option<PathBuf> {
        let (name, _, bad) = self.encoding.decode(name);
        if bad {
            return None;
        }
        let mut path = self.root.clone();
        let parts = name
            .split(['\\', '/'])
            .filter(|p| !p.is_empty() && *p != ".");
        for part in parts {
            if part == ".." || part.contains([':', '\0']) {
                return None;
            }
            let exact = path.join(part);
            path = if exact.exists() {
                exact
            } else {
                let mut matches: Vec<_> = fs::read_dir(&path)
                    .into_iter()
                    .flatten()
                    .flatten()
                    .filter(|e| {
                        e.file_name()
                            .to_str()
                            .is_some_and(|n| n.eq_ignore_ascii_case(part))
                    })
                    .map(|e| e.path())
                    .collect();
                // Directory order varies between systems, so choose predictably.
                matches.sort();
                matches.into_iter().next().unwrap_or(exact)
            };
        }
        Some(path)
    }

    /// Looks for a file in every folder of the game, whatever folder `name` gives. The answer
    /// is its real name. Some games kept their movies on the disc, and copies of them have the
    /// movies in a folder that the script does not know.
    pub fn find_elsewhere(&self, name: &[u8]) -> Option<Vec<u8>> {
        let (name, _) = self.encoding.decode_without_bom_handling(name);
        let file = name.rsplit(['/', '\\']).next()?;
        let mut folders: Vec<_> = fs::read_dir(&self.root)
            .ok()?
            .flatten()
            .filter(|entry| entry.path().is_dir())
            .filter_map(|entry| entry.file_name().into_string().ok())
            .collect();
        folders.sort();
        folders.iter().find_map(|folder| {
            let name = format!("{folder}/{file}");
            let name = self.encoding.encode(&name).0.into_owned();
            self.resolve(&name).map(|_| name)
        })
    }

    pub fn load_script(
        &self,
        key_table: Option<&KeyTable>,
        options: &ScriptOptions,
    ) -> Result<Script> {
        let mut names = Vec::new();
        for entry in fs::read_dir(&self.root)? {
            let entry = entry?;
            if entry.path().is_file()
                && let Ok(name) = entry.file_name().into_string()
            {
                names.push(name);
            }
        }
        let read = |name: &str| Ok(fs::read(self.root.join(name))?);
        load_script(names, read, key_table, options)
    }
}

/// Everything a running game can read.
#[derive(Debug)]
pub struct GameFiles {
    dir: GameDir,
    archives: ArchiveSet,
    options: ArchiveSetOptions,
}

impl GameFiles {
    pub fn open(dir: GameDir, options: &ArchiveSetOptions) -> Result<Self> {
        let archives = ArchiveSet::open(&dir, options)?;
        Ok(Self {
            dir,
            archives,
            options: options.clone(),
        })
    }

    pub fn dir(&self) -> &GameDir {
        &self.dir
    }

    pub fn archives_mut(&mut self) -> &mut ArchiveSet {
        &mut self.archives
    }

    /// Also searches the archives in this directory of the game (`nsadir`).
    pub fn add_archive_dir(&mut self, name: &[u8]) -> Result<()> {
        let options = ArchiveSetOptions {
            nsa_dir: Some(name.to_vec()),
            ..self.options.clone()
        };
        self.archives.append(ArchiveSet::open(&self.dir, &options)?);
        Ok(())
    }

    /// Also searches this SAR archive (`arc`). A missing file is not an error.
    pub fn add_sar(&mut self, name: &[u8]) -> Result<()> {
        if let Some(path) = self.dir.resolve(name) {
            let mut set = ArchiveSet::default();
            set.add(path, ArchiveKind::Sar, 0, &self.options)?;
            self.archives.append(set);
        }
        Ok(())
    }

    pub fn exists(&self, name: &[u8]) -> bool {
        self.dir.resolve(name).is_some() || self.archives.contains(name)
    }

    /// Reads and decompresses a file. A loose file wins over an archived one, except that
    /// an empty loose file counts as missing, as in ONScripter.
    pub fn read(&mut self, name: &[u8]) -> Result<Option<Vec<u8>>> {
        if let Some(path) = self.dir.resolve(name) {
            let data = fs::read(path)?;
            if !data.is_empty() {
                return decompress(data, Compression::from_name(name), 0).map(Some);
            }
        }
        self.archives.read(name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::archive::{Ns2Order, tests::build};
    use encoding_rs::SHIFT_JIS;
    use std::sync::atomic::{AtomicU32, Ordering};

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(files: &[(&str, &[u8])]) -> Self {
            static NEXT: AtomicU32 = AtomicU32::new(0);
            let n = NEXT.fetch_add(1, Ordering::Relaxed);
            let root =
                std::env::temp_dir().join(format!("nscript-formats-{}-{n}", std::process::id()));
            for (name, data) in files {
                let path = root.join(name);
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(path, data).unwrap();
            }
            Self(root)
        }

        fn dir(&self) -> GameDir {
            GameDir::new(&self.0, SHIFT_JIS)
        }

        fn open(&self, options: &ArchiveSetOptions) -> GameFiles {
            GameFiles::open(self.dir(), options).unwrap()
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn archive(kind: ArchiveKind, files: &[(&str, &str)]) -> Vec<u8> {
        let files: Vec<_> = files
            .iter()
            .map(|(name, data)| (name.as_bytes(), 0, data.as_bytes(), data.len() as u32))
            .collect();
        build(kind, &files)
    }

    #[test]
    fn resolves_like_windows() {
        let temp = TempDir::new(&[("Bmp/タイトル.BMP", b"t"), ("a.txt", b"a")]);
        let dir = temp.dir();
        let (name, _, _) = SHIFT_JIS.encode("bmp\\タイトル.bmp");
        assert!(dir.resolve(&name).is_some());
        assert!(dir.resolve(b".\\A.TXT").is_some());
        assert!(dir.resolve(b"bmp").is_none(), "a directory is not a file");
        let up = format!("..\\{}\\a.txt", temp.0.file_name().unwrap().display());
        assert!(dir.resolve(up.as_bytes()).is_none());
        assert!(dir.resolve(b"c:\\a.txt").is_none());
        let new = dir.locate(b"BMP\\New\\a.bmp");
        assert_eq!(new, Some(temp.0.join("Bmp/New/a.bmp")));
        assert!(dir.locate(b"..\\a.txt").is_none());
    }

    #[test]
    fn search_order() {
        let nsa = |text| archive(ArchiveKind::Nsa, &[("all", text), (text, text)]);
        let ns2 = |text| archive(ArchiveKind::Ns2, &[("all", text), (text, text)]);
        let sar = archive(ArchiveKind::Sar, &[("all", "sar"), ("sar", "sar")]);
        let temp = TempDir::new(&[
            ("ARC.NSA", &nsa("main")),
            ("arc1.nsa", &nsa("one")),
            ("arc3.nsa", &nsa("after-gap")),
            ("patch/arc.nsa", &nsa("patch")),
            ("arc.sar", &sar),
            ("loose", b"loose"),
            ("empty", b""),
        ]);
        let mut files = temp.open(&ArchiveSetOptions::default());
        assert_eq!(files.read(b"ALL").unwrap().unwrap(), b"patch");
        for name in ["main", "one", "sar", "loose"] {
            let data = files.read(name.as_bytes()).unwrap().unwrap();
            assert_eq!(data, name.as_bytes());
        }
        assert!(files.read(b"after-gap").unwrap().is_none());
        assert!(files.read(b"empty").unwrap().is_none());

        for (name, text) in [("00.ns2", "n0"), ("01.ns2", "n1"), ("05.ns2", "n5")] {
            fs::write(temp.0.join(name), ns2(text)).unwrap();
        }
        let mut files = temp.open(&ArchiveSetOptions::default());
        assert_eq!(files.read(b"all").unwrap().unwrap(), b"n0");
        assert!(!files.exists(b"n5"));
        let mut files = temp.open(&ArchiveSetOptions {
            ns2_order: Ns2Order::Descending,
            ..Default::default()
        });
        assert_eq!(files.read(b"all").unwrap().unwrap(), b"n5");

        fs::write(temp.0.join("all"), b"loose wins").unwrap();
        assert_eq!(files.read(b"all").unwrap().unwrap(), b"loose wins");
    }

    #[test]
    fn files_in_another_folder() {
        let temp = TempDir::new(&[
            ("CD/Opening.mp4", b"1"),
            ("ソ/b.mp4", b"2"),
            ("c.mp4", b"3"),
        ]);
        let find = |name: &str| temp.dir().find_elsewhere(&SHIFT_JIS.encode(name).0);
        assert_eq!(find("mov/opening.mp4").unwrap(), b"CD/opening.mp4");
        assert_eq!(find("mov\\b.mp4").unwrap(), b"\x83\x5c/b.mp4");
        assert_eq!(find("mov/c.mp4"), None);
        assert_eq!(find("mov/"), None);
        assert_eq!(find(".."), None);
    }

    #[test]
    fn archives_in_nsadir() {
        let arc = archive(ArchiveKind::Nsa, &[("x", "found")]);
        let temp = TempDir::new(&[("Data/arc.nsa", &arc)]);
        let mut files = temp.open(&ArchiveSetOptions {
            nsa_dir: Some(b"data".to_vec()),
            ..Default::default()
        });
        assert_eq!(files.read(b"x").unwrap().unwrap(), b"found");
    }

    #[test]
    fn script_from_directory() {
        let temp = TempDir::new(&[("0.TXT", b"*define\r\n"), ("1.txt", b"game")]);
        let script = temp
            .dir()
            .load_script(None, &ScriptOptions::default())
            .unwrap();
        assert_eq!(script.bytes, b"*define\ngame\n");
    }
}
