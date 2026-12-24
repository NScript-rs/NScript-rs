// SPDX-License-Identifier: GPL-2.0-or-later
// Ported from ONScripter (ScriptHandler.cpp, ONScripter_event.cpp), Copyright (c) 2001-2020
// Ogapee. All rights reserved.

//! Commands about skipping text and about clicks that jump: the log of text that was read,
//! waits at the end of each line, and `trap`.

use nscript_vm::Result;

use crate::{Engine, args::Args, engine::Wait};

const READ_FILE: &str = "kidoku.dat";

pub(crate) struct Skips {
    /// `kidokuskip`: a bit for each byte of the script, set where text was shown.
    read: Option<Vec<u8>>,
    /// `kidokumode`: skipping stops at text that was not read yet.
    stops_at_new: bool,
    /// `menu_click_page`: text only waits at the end of a page.
    pub to_page_end: bool,
    /// `linepage`: a page ends with each line. With `linepage2` it does so when only this many
    /// lines are left, and the others end in a wait for a click.
    page_for_line: Option<i32>,
    /// Line of the last wait for a button that skipping could have passed, if no text came after
    /// it.
    pub passed_wait: Option<usize>,
    /// The player's own rule in the place of the game's: whether new text is skipped.
    rule: Option<bool>,
    trap: Trap,
}

impl Default for Skips {
    fn default() -> Self {
        Self {
            read: None,
            stops_at_new: true,
            to_page_end: false,
            page_for_line: None,
            passed_wait: None,
            rule: None,
            trap: Trap::default(),
        }
    }
}

impl Skips {
    pub fn set_rule(&mut self, skips_new: bool) {
        self.rule = Some(skips_new);
        self.read.get_or_insert_default();
    }
}

/// `trap`: a click while the script runs goes to a label.
#[derive(Default)]
struct Trap {
    label: Vec<u8>,
    left: bool,
    right: bool,
    /// `trap stop`: a click only counts at `trap resume`.
    stopped: bool,
    clicked: bool,
}

impl Engine {
    /// Carries out a command that is about skipping or clicks. Returns whether it is one.
    pub(crate) fn skip_command(&mut self, name: &str, a: Args<'_>) -> Result<bool> {
        match name {
            // The file is read at the start of the game, when the folder is known.
            "kidokuskip" => self.skips.read = Some(Vec::new()),
            "kidokumode" => self.skips.stops_at_new = a.int(0) == 1,
            "menu_click_page" => self.skips.to_page_end = true,
            "menu_click_def" => self.skips.to_page_end = false,
            "linepage" => self.skips.page_for_line = Some(i32::MAX),
            "linepage2" => {
                self.skips.page_for_line = Some(a.int(0));
                self.text.rules_mut().click_page_lines = a.int(0);
            }
            "trap" | "lr_trap" | "r_trap" | "trap2" | "lr_trap2" => {
                let trap = &mut self.skips.trap;
                if a.is_word(0, b"off") {
                    *trap = Trap::default();
                } else if a.is_word(0, b"stop") {
                    trap.stopped = true;
                } else if a.is_word(0, b"resume") {
                    trap.stopped = false;
                    if trap.clicked {
                        self.spring_trap()?;
                    }
                } else {
                    let label = a.bytes(0);
                    *trap = Trap {
                        label: label.strip_prefix(b"*").unwrap_or(label).to_vec(),
                        left: name != "r_trap",
                        right: name.contains("r_"),
                        ..Trap::default()
                    };
                }
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    /// A click while a trap may be set. Returns whether the click is used up.
    pub(crate) fn click_trap(&mut self, right: bool) -> bool {
        let trap = &mut self.skips.trap;
        let is_set = if right { trap.right } else { trap.left };
        let takes_click = matches!(
            self.wait,
            Wait::Button { .. } | Wait::TextClick { .. } | Wait::Choice | Wait::Menu | Wait::Ended
        );
        if !is_set || takes_click {
            return false;
        }
        if trap.stopped {
            trap.clicked = true;
            return false;
        }
        self.failure = self.spring_trap().err();
        true
    }

    fn spring_trap(&mut self) -> Result<()> {
        let trap = std::mem::take(&mut self.skips.trap);
        self.vm.goto(&trap.label)?;
        self.in_text = false;
        self.text.pause_line();
        match &mut self.wait {
            // Its last picture must still come.
            Wait::Effect(running) => running.finish(),
            Wait::Movie(_) => self.end_movie(),
            _ => self.wait = Wait::Nothing,
        }
        Ok(())
    }

    pub(crate) fn load_read_log(&mut self) {
        if self.skips.read.is_some() {
            let name = self.save_name(READ_FILE);
            self.skips.read = self.files.storage.read(&name).or(Some(Vec::new()));
        }
    }

    pub(crate) fn save_read_log(&mut self) {
        if let Some(read) = self.skips.read.take() {
            let name = self.save_name(READ_FILE);
            self.write_file(&name, &read);
            self.skips.read = Some(read);
        }
    }

    /// Text begins. Remembers that it was read, and stops skipping if it is new.
    pub(crate) fn note_text(&mut self, text: &mut Vec<u8>) {
        if let Some(lines) = self.skips.page_for_line
            && text.last() != Some(&b'\\')
        {
            let is_last = lines == i32::MAX || self.text.is_page_ending(lines);
            text.push(if is_last { b'\\' } else { b'@' });
        }
        let Some(read) = &mut self.skips.read else {
            return;
        };
        let offset = self.vm.text_offset();
        let (byte, bit) = (offset / 8, 1 << (offset % 8));
        if read.len() <= byte {
            read.resize(byte + 1, 0);
        }
        let stops = self
            .skips
            .rule
            .map_or(self.skips.stops_at_new, |skips| !skips);
        if read[byte] & bit == 0 && stops {
            self.skipping = false;
            // Holding the key passes over everything, unless the player wants otherwise.
            self.control_held &= self.skips.rule.is_none();
        }
        read[byte] |= bit;
    }
}
