// SPDX-License-Identifier: GPL-2.0-or-later

//! The names of the files.

/// Read-text log, the same in every engine. It lives in the save directory.
pub const KIDOKU_FILE: &str = "kidoku.dat";
/// Log of the labels passed, the same in every engine.
pub const LABEL_LOG_FILE: &str = "NScrllog.dat";
/// Log of the pictures shown, the same in every engine.
pub const FILE_LOG_FILE: &str = "NScrflog.dat";
/// Settings. It lives in the game directory, not the save directory.
pub const ENVDATA_FILE: &str = "envdata";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Engine {
    NScripter,
    OnScripter,
    OnScripterEn,
    Ponscripter,
}

impl Engine {
    /// The file of slot `number`, counted from 1.
    pub fn slot_file(self, number: u32) -> String {
        format!("save{number}.dat")
    }

    /// The second copy, without magic, that ONScripter and Ponscripter write for NScripter.
    ///
    /// Ponscripter's copy keeps its own fields, so NScripter cannot read it.
    pub fn export_file(self, number: u32) -> Option<String> {
        (self != Self::NScripter).then(|| format!("sav/save{number}.dat"))
    }

    /// The global variables file the engine writes.
    pub fn globals_file(self) -> &'static str {
        match self {
            Self::Ponscripter => "global.sav",
            _ => "gloval.sav",
        }
    }

    /// The global variables files the engine reads, the first that exists winning.
    pub fn globals_read_files(self) -> &'static [&'static str] {
        match self {
            Self::NScripter | Self::OnScripter => &["gloval.sav"],
            Self::OnScripterEn | Self::Ponscripter => &["gloval.sav", "global.sav"],
        }
    }
}
