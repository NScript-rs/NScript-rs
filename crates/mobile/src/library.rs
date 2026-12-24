// SPDX-License-Identifier: GPL-2.0-or-later

//! The games on the phone. Each is a folder in the folder of games, and the app keeps what it
//! knows about it in a folder of the same name elsewhere.

use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use nscript_engine::Description;
use nscript_script::Encoding;
use serde::{Deserialize, Serialize};

use crate::saves;

/// Folders with this start are not finished yet.
pub const UNFINISHED: &str = ".incoming-";
/// How deep a script can be in an archive.
const MAX_DEPTH: usize = 4;

/// What an app shows about a game. It is kept in a file, because reading a script takes time.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Info {
    pub title: String,
    pub encoding: String,
    pub width: u32,
    pub height: u32,
    pub archives: usize,
    pub has_font: bool,
    pub bytes: u64,
    /// Time of the script, to notice a new one.
    script_time: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Game {
    /// The name of its folder.
    pub id: String,
    /// `None` if the script cannot be read.
    #[serde(flatten)]
    pub info: Option<Info>,
    pub error: Option<String>,
    pub saves: usize,
    /// When it was last played, in milliseconds since 1970, if one can go on from there.
    pub continued_at: Option<u64>,
    /// Pictures, if there are any yet.
    pub cover: Option<PathBuf>,
    pub last_picture: Option<PathBuf>,
}

/// Where everything about one game is.
#[derive(Clone, Debug)]
pub struct Places {
    pub game: PathBuf,
    /// What the app keeps about it.
    pub data: PathBuf,
}

impl Places {
    /// `None` if `id` is not a plain name.
    pub fn new(games: &Path, data: &Path, id: &str) -> Option<Self> {
        let is_plain = !id.is_empty() && !id.starts_with('.') && !id.contains(['/', '\\', '\0']);
        is_plain.then(|| Self {
            game: games.join(id),
            data: data.join(id),
        })
    }

    pub fn snapshot(&self) -> PathBuf {
        self.data.join("continue.dat")
    }

    pub fn last_picture(&self) -> PathBuf {
        self.data.join("continue.png")
    }

    pub fn cover(&self) -> PathBuf {
        self.data.join("cover.png")
    }

    fn info(&self) -> PathBuf {
        self.data.join("info.json")
    }
}

/// All games, the one played last first and then by title.
pub fn games(games: &Path, data: &Path) -> io::Result<Vec<Game>> {
    fs::create_dir_all(games)?;
    let mut list = Vec::new();
    for entry in fs::read_dir(games)?.flatten() {
        let Ok(id) = entry.file_name().into_string() else {
            continue;
        };
        let Some(places) = Places::new(games, data, &id) else {
            continue;
        };
        if places.game.is_dir() && has_script(&places.game) {
            list.push(describe(id, &places));
        }
    }
    let title = |game: &Game| game.info.as_ref().map(|info| info.title.clone());
    list.sort_by_cached_key(|game| (std::cmp::Reverse(game.continued_at), title(game)));
    Ok(list)
}

fn describe(id: String, places: &Places) -> Game {
    let (info, error) = match info(&id, places) {
        Ok(info) => (Some(info), None),
        Err(e) => (None, Some(e)),
    };
    let existing = |path: PathBuf| path.is_file().then_some(path);
    Game {
        id,
        info,
        error,
        saves: saves::slots(&places.game).len(),
        continued_at: modified(&places.snapshot()),
        cover: existing(places.cover()),
        last_picture: existing(places.last_picture()),
    }
}

/// What is kept about a game, or what its files say if they are new.
fn info(id: &str, places: &Places) -> Result<Info, String> {
    let script_time = script_time(&places.game);
    let kept = fs::read(places.info()).ok();
    let kept = kept.and_then(|data| serde_json::from_slice::<Info>(&data).ok());
    if let Some(info) = kept.filter(|info| info.script_time == script_time) {
        return Ok(info);
    }
    let found = Description::read(&places.game).map_err(|e| e.to_string())?;
    let names = names(&places.game);
    let has_end = |ends: &[&str]| {
        let has = |name: &&String| ends.iter().any(|end| name.ends_with(end));
        names.iter().filter(has).count()
    };
    let info = Info {
        title: found.title.unwrap_or_else(|| id.to_owned()),
        encoding: encoding_name(found.encoding).to_owned(),
        width: found.width,
        height: found.height,
        archives: has_end(&[".nsa", ".sar", ".ns2"]),
        has_font: has_end(&["default.ttf"]) > 0,
        bytes: size(&places.game),
        script_time,
    };
    // Without the file the next start takes a little longer.
    if let Ok(data) = serde_json::to_vec(&info) {
        _ = write_whole(&places.info(), &data);
    }
    Ok(info)
}

pub fn encoding_name(encoding: Encoding) -> &'static str {
    match encoding {
        Encoding::ShiftJis => "Shift-JIS",
        Encoding::Gbk => "GBK",
        Encoding::Utf8 => "UTF-8",
    }
}

/// Deletes a game with its saves.
pub fn remove(places: &Places) -> io::Result<()> {
    fs::remove_dir_all(&places.game)?;
    match fs::remove_dir_all(&places.data) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// Takes the game out of a folder that was just filled, and gives it a place among the games.
/// Returns its id.
pub fn adopt(incoming: &Path, games: &Path, name: &str) -> Result<String, String> {
    let root = find_game(incoming).ok_or(
        "There is no NScripter game in it. A game has a script file such as 0.txt or nscript.dat.",
    )?;
    let found = Description::read(&root).map_err(|e| format!("The script cannot be read: {e}"))?;
    let own_name = root.file_name().filter(|_| root != incoming);
    let own_name = own_name.and_then(|name| name.to_str());
    let name = [found.title.as_deref(), Some(name), own_name]
        .into_iter()
        .flatten()
        .map(folder_name)
        .find(|name| !name.is_empty())
        .unwrap_or_else(|| "Game".into());
    let mut id = name.clone();
    let mut number = 2;
    while games.join(&id).exists() {
        id = format!("{name} {number}");
        number += 1;
    }
    fs::rename(&root, games.join(&id)).map_err(|e| e.to_string())?;
    if root != incoming {
        _ = fs::remove_dir_all(incoming);
    }
    Ok(id)
}

/// A folder for a game that is being copied.
pub fn new_incoming(games: &Path) -> io::Result<PathBuf> {
    let time = SystemTime::now().duration_since(UNIX_EPOCH);
    let time = time.map_or(0, |time| time.as_nanos());
    let folder = games.join(format!("{UNFINISHED}{time}"));
    fs::create_dir_all(&folder)?;
    Ok(folder)
}

/// Deletes what is left of copies that did not end, for example because the phone was
/// switched off. Only while nothing is being copied.
pub fn remove_unfinished(games: &Path) {
    for entry in fs::read_dir(games).into_iter().flatten().flatten() {
        if entry.file_name().to_string_lossy().starts_with(UNFINISHED) {
            _ = fs::remove_dir_all(entry.path());
        }
    }
}

/// The folder with the script that is nearest to the top.
fn find_game(folder: &Path) -> Option<PathBuf> {
    let mut level = vec![folder.to_owned()];
    for _ in 0..MAX_DEPTH {
        if let Some(found) = level.iter().find(|folder| has_script(folder)) {
            return Some(found.clone());
        }
        let below = level.iter().filter_map(|folder| fs::read_dir(folder).ok());
        let below = below.flatten().flatten().map(|entry| entry.path());
        level = below.filter(|path| path.is_dir()).collect();
        level.sort();
    }
    None
}

fn is_script(name: &str) -> bool {
    matches!(
        name,
        "0.txt"
            | "00.txt"
            | "0.utf"
            | "00.utf"
            | "0.utf.txt"
            | "00.utf.txt"
            | "nscr_sec.dat"
            | "nscript.___"
            | "nscript.dat"
            | "onscript.nt2"
            | "onscript.nt3"
            | "pscript.dat"
    )
}

fn has_script(folder: &Path) -> bool {
    names(folder).iter().any(|name| is_script(name))
}

/// The files of a folder, in small letters.
fn names(folder: &Path) -> Vec<String> {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    let files = entries.filter(|entry| entry.path().is_file());
    files
        .map(|entry| entry.file_name().to_string_lossy().to_lowercase())
        .collect()
}

fn script_time(folder: &Path) -> u64 {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    let scripts =
        entries.filter(|entry| is_script(&entry.file_name().to_string_lossy().to_lowercase()));
    scripts
        .filter_map(|entry| modified(&entry.path()))
        .max()
        .unwrap_or(0)
}

/// When a file was written, in milliseconds since 1970.
pub fn modified(path: &Path) -> Option<u64> {
    let time = fs::metadata(path).ok()?.modified().ok()?;
    Some(time.duration_since(UNIX_EPOCH).ok()?.as_millis() as u64)
}

fn size(folder: &Path) -> u64 {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    entries
        .map(|entry| match entry.metadata() {
            Ok(data) if data.is_dir() => size(&entry.path()),
            Ok(data) => data.len(),
            Err(_) => 0,
        })
        .sum()
}

/// A title as the name of a folder.
fn folder_name(title: &str) -> String {
    let is_bad = |c: char| c.is_control() || "/\\:*?\"<>|".contains(c);
    let name = title.replace(is_bad, " ");
    let name = name.trim().trim_start_matches('.');
    // Most file systems allow 255 bytes.
    let end = name.char_indices().map(|(i, c)| i + c.len_utf8());
    let end = end.take_while(|&end| end <= 120).last().unwrap_or(0);
    name[..end].trim().to_owned()
}

/// Writes a file so that the old one stays whole if the phone stops in the middle.
pub fn write_whole(path: &Path, data: &[u8]) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let unfinished = path.with_extension("tmp");
    let mut file = fs::File::create(&unfinished)?;
    file.write_all(data)?;
    file.sync_all()?;
    fs::rename(&unfinished, path)
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// An empty folder for one test.
    pub fn temporary(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("nscript-{name}-{}", std::process::id()));
        _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        folder
    }

    pub const SCRIPT: &str = "*define\ncaption \"A: test\"\ngame\n*start\n`One`\\\n`Two`\\\nend\n";

    #[test]
    fn a_game_comes_and_goes() {
        let root = temporary("library");
        let (all, data) = (root.join("games"), root.join("data"));
        for expected in ["A  test", "A  test 2"] {
            let incoming = new_incoming(&all).unwrap();
            fs::create_dir_all(incoming.join("x/y")).unwrap();
            fs::write(incoming.join("x/y/0.TXT"), SCRIPT).unwrap();
            fs::write(incoming.join("x/y/save3.dat"), "").unwrap();
            assert_eq!(adopt(&incoming, &all, "zip"), Ok(expected.into()));
            assert!(!incoming.exists());
        }
        let list = games(&all, &data).unwrap();
        assert_eq!(list.len(), 2);
        let info = list[0].info.as_ref().unwrap();
        assert_eq!((info.title.as_str(), info.width), ("A: test", 640));
        assert_eq!(list[0].saves, 1);
        assert_eq!(games(&all, &data).unwrap(), list);

        remove(&Places::new(&all, &data, "A  test").unwrap()).unwrap();
        assert_eq!(games(&all, &data).unwrap().len(), 1);
        assert!(Places::new(&all, &data, "..").is_none());
        assert!(Places::new(&all, &data, "a/b").is_none());

        let empty = new_incoming(&all).unwrap();
        assert!(adopt(&empty, &all, "x").is_err());
        remove_unfinished(&all);
        assert!(!empty.exists());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn folder_names() {
        assert_eq!(folder_name(" ..月姫 / a "), "月姫   a");
        assert_eq!(folder_name(&"あ".repeat(99)).len(), 120);
    }
}
