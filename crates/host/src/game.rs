// SPDX-License-Identifier: GPL-2.0-or-later

//! Finds out whether a folder is a game.

use std::{fs, path::Path};

/// Whether a file with this name is the script of a game.
pub fn is_script_name(name: &str) -> bool {
    matches!(
        name.to_lowercase().as_str(),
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

/// Whether a script lies directly in the folder.
pub fn holds_game(folder: &Path) -> bool {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    let mut files = entries.filter(|entry| entry.path().is_file());
    files.any(|entry| is_script_name(&entry.file_name().to_string_lossy()))
}
