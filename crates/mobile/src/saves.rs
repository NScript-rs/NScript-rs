// SPDX-License-Identifier: GPL-2.0-or-later

//! The save files of a game: listing them, and moving them between devices.

use std::{
    error::Error,
    fs::{self, File},
    io::{self, Write},
    path::{Path, PathBuf},
};

use serde::Serialize;

use crate::{library, unpack};
use nscript_host::translate;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Slot {
    pub number: u32,
    /// In milliseconds since 1970.
    pub saved_at: Option<u64>,
}

/// The number of a slot from the name of its file.
fn slot_number(name: &str) -> Option<u32> {
    let number = name.strip_prefix("save")?.strip_suffix(".dat")?;
    let is_number = !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit());
    is_number.then(|| number.parse().ok()).flatten()
}

fn is_save(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    let others = [
        "gloval.sav",
        "global.sav",
        "envdata",
        "kidoku.dat",
        "nscrflog.dat",
        "nscrllog.dat",
    ];
    slot_number(&name).is_some() || others.contains(&name.as_str())
}

/// Save files as paths from the folder of the game. Some games keep them in a folder there.
fn files(game: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for entry in fs::read_dir(game).into_iter().flatten().flatten() {
        let name = PathBuf::from(entry.file_name());
        if entry.path().is_dir() {
            let below = fs::read_dir(entry.path()).into_iter().flatten().flatten();
            found.extend(below.map(|entry| name.join(entry.file_name())));
        } else {
            found.push(name);
        }
    }
    let name = |path: &PathBuf| {
        path.file_name()
            .map(|name| name.to_string_lossy().into_owned())
    };
    found.retain(|path| name(path).is_some_and(|name| is_save(&name)) && game.join(path).is_file());
    found.sort();
    found
}

/// The slots of a game, the newest first.
pub fn slots(game: &Path) -> Vec<Slot> {
    let mut slots = Vec::<Slot>::new();
    for path in files(game) {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        // ONScripter writes a second copy of each slot to `sav`.
        let Some(number) = slot_number(&name.to_ascii_lowercase()) else {
            continue;
        };
        if !slots.iter().any(|slot| slot.number == number) {
            slots.push(Slot {
                number,
                saved_at: library::modified(&game.join(&path)),
            });
        }
    }
    slots.sort_by_key(|slot| std::cmp::Reverse((slot.saved_at, slot.number)));
    slots
}

/// Deletes a slot in every folder where it is.
pub fn delete(game: &Path, number: u32) -> io::Result<()> {
    for path in files(game) {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        if slot_number(&name.to_ascii_lowercase()) == Some(number) {
            fs::remove_file(game.join(&path))?;
        }
    }
    Ok(())
}

/// Writes all save files into a zip archive. Returns how many there were.
pub fn export(game: &Path, archive: &Path) -> Result<usize, Box<dyn Error>> {
    let files = files(game);
    let mut zip = zip::ZipWriter::new(File::create(archive)?);
    for path in &files {
        let name = path.to_string_lossy().replace('\\', "/");
        zip.start_file(name, zip::write::SimpleFileOptions::default())?;
        zip.write_all(&fs::read(game.join(path))?)?;
    }
    zip.finish()?;
    Ok(files.len())
}

/// Takes save files from an archive, or one save file with this name. Files that are not saves
/// are left out. Returns how many came.
pub fn import(file: File, name: &str, game: &Path) -> Result<usize, Box<dyn Error + Send + Sync>> {
    if is_save(name) {
        let mut data = Vec::new();
        io::copy(&mut { file }, &mut data)?;
        library::write_whole(&game.join(name), &data)?;
        return Ok(1);
    }
    let folder = game.join(".saves-coming");
    _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder)?;
    let result = unpack::unpack(file, &folder, &mut |_, _| true);
    let copy = || {
        let files = files(&folder);
        for path in &files {
            library::write_whole(&game.join(path), &fs::read(folder.join(path))?)?;
        }
        Ok::<_, io::Error>(files.len())
    };
    let count = result.and_then(|()| Ok(copy()?));
    _ = fs::remove_dir_all(&folder);
    match count? {
        0 => Err(translate("There are no saves of an NScripter game in this file.").into()),
        count => Ok(count),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::tests::temporary;

    #[test]
    fn there_and_back() {
        let root = temporary("saves");
        let (old, new) = (root.join("old"), root.join("new"));
        fs::create_dir_all(old.join("sav")).unwrap();
        fs::create_dir_all(&new).unwrap();
        for name in [
            "save1.dat",
            "sav/save1.dat",
            "save12.dat",
            "gloval.sav",
            "0.txt",
            "savex.dat",
        ] {
            fs::write(old.join(name), name).unwrap();
        }
        let mut numbers: Vec<_> = slots(&old).iter().map(|slot| slot.number).collect();
        numbers.sort();
        assert_eq!(numbers, [1, 12]);
        let zip = root.join("saves.zip");
        assert_eq!(export(&old, &zip).unwrap(), 4);
        assert_eq!(
            import(File::open(&zip).unwrap(), "saves.zip", &new).unwrap(),
            4
        );
        assert_eq!(
            fs::read(new.join("sav/save1.dat")).unwrap(),
            b"sav/save1.dat"
        );
        assert!(!new.join("0.txt").exists());
        delete(&new, 1).unwrap();
        assert_eq!(slots(&new).len(), 1);
        let one = File::open(old.join("save1.dat")).unwrap();
        assert_eq!(import(one, "save7.dat", &new).unwrap(), 1);
        assert_eq!(slots(&new).len(), 2);
        let other = File::open(old.join("0.txt")).unwrap();
        assert!(import(other, "../save1.dat", &new).is_err());
        fs::remove_dir_all(root).unwrap();
    }
}
