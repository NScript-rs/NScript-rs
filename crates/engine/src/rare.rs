// SPDX-License-Identifier: GPL-2.0-or-later
// Ported from ONScripter (ONScripter_command.cpp, ScriptParser_command.cpp), Copyright (c)
// 2001-2023 Ogapee. All rights reserved.

//! Commands that few games use: more archives, what the registry and DLLs would answer, and
//! changes to sprites that are already loaded.

use nscript_script::{ArgValue, VarRef};
use nscript_vm::Result;

use crate::{Assets, Engine, args::Args, commands::place_of};

/// Files in which a player can write what the registry and DLLs answer on Windows.
const REGISTRY_FILE: &[u8] = b"registry.txt";
const DLL_FILE: &[u8] = b"dll.txt";

impl Engine {
    /// Carries out a command. Returns whether it is one of these.
    pub(crate) fn rare_command(
        &mut self,
        name: &str,
        a: Args<'_>,
        args: &[ArgValue],
    ) -> Result<bool> {
        match name {
            "nsadir" => self.files.add_archive_dir(a.bytes(0)),
            // A plug-in can follow after `|`. Compression is recognized without it.
            "arc" => {
                let name = a.bytes(0).split(|&b| b == b'|').next().unwrap_or_default();
                self.files.add_sar(name);
            }
            "getreg" => {
                let file = self.files.read(REGISTRY_FILE).unwrap_or_default();
                if let Some(VarRef::Str(n)) = a.target(0)
                    && let Some(value) = registry_value(&file, a.bytes(1), a.bytes(2))
                {
                    self.vm.memory_mut().set_str(*n, value)?;
                }
            }
            "exec_dll" => {
                let file = self.files.read(DLL_FILE).unwrap_or_default();
                let (number, text) = dll_answer(&file, dll_name(a.bytes(0)));
                self.result = number.unwrap_or(self.result);
                if let Some(text) = text {
                    self.drawing.reply = text;
                }
            }

            "setkinsoku" => {
                let (start, end) = (self.characters(a.bytes(0)), self.characters(a.bytes(1)));
                let rules = self.text.rules_mut();
                rules.kinsoku = true;
                rules.no_line_start = start.into_iter().collect();
                rules.no_line_end = end.into_iter().collect();
            }
            "getcursorpos2" => {
                let (x, y) = self.text.last_character();
                self.store(a.target(0), x)?;
                self.store(a.target(1), y)?;
            }
            "pagetag" => self.extras.tag_for_page = true,
            "windowchip" => self.extras.window_sprite = u32::try_from(a.int(0)).ok(),
            "nextcsel" => {
                let is_next = self.vm.returns_to(b"csel");
                self.store(a.target(0), is_next.into())?;
            }

            "tal" => {
                if let Some(place) = place_of(a.bytes(0)) {
                    if let Some(portrait) = &mut self.portraits[place] {
                        portrait.opacity = a.int(1).clamp(0, 255) as u8;
                    }
                    self.update_portraits();
                }
                self.effect_from(args.get(2));
            }
            "spreload" => self.reload_sprite(a.int(0) as u32),
            "sp_rgb_gradation" => {
                let channels = |i| [i, i + 1, i + 2].map(|i| a.int(i));
                let sprite = self.scene.sprites.get_mut(&(a.int(0) as u32));
                if let Some(sprite) = sprite {
                    let key = channels(7).map(|v| v as u8);
                    let alpha = a.int(10).clamp(0, 255) as u8;
                    sprite.fill_gradation(key, channels(1), channels(4), alpha);
                }
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    /// Reads the image of a sprite again, which undoes changes to it.
    fn reload_sprite(&mut self, number: u32) {
        let Some(name) = self.saving.names.sprites.get(&number).cloned() else {
            return;
        };
        let Some(old) = self.scene.sprites.get(&number) else {
            return;
        };
        let (x, y, visible) = (old.x, old.y, old.visible);
        let (opacity, cell) = (old.opacity, old.cell());
        if let Some(mut sprite) = self.load_image_string(&name) {
            (sprite.x, sprite.y, sprite.visible) = (x, y, visible);
            sprite.opacity = opacity;
            sprite.set_cell(cell as i32);
            self.scene.sprites.insert(number, sprite);
        }
    }
}

/// The lines after `[name]`, up to the next such line.
fn section<'a>(file: &'a [u8], name: &'a [u8]) -> impl Iterator<Item = (&'a [u8], &'a [u8])> {
    let lines = file.split(|&b| b == b'\n').map(<[u8]>::trim_ascii);
    let is_name = move |line: &&[u8]| {
        let inner = line.strip_prefix(b"[").and_then(|l| l.strip_suffix(b"]"));
        inner.is_none_or(|inner| !inner.eq_ignore_ascii_case(name))
    };
    lines
        .skip_while(is_name)
        .skip(1)
        .take_while(|line| !line.starts_with(b"["))
        .filter_map(|line| {
            let (key, value) = line.split_at_checked(line.iter().position(|&b| b == b'=')?)?;
            Some((unquote(key), unquote(&value[1..])))
        })
}

fn unquote(text: &[u8]) -> &[u8] {
    let text = text.trim_ascii();
    let inner = text.strip_prefix(b"\"").unwrap_or(text);
    inner.split(|&b| b == b'"').next().unwrap_or_default()
}

fn registry_value(file: &[u8], path: &[u8], key: &[u8]) -> Option<Vec<u8>> {
    let (_, value) = section(file, path).find(|(k, _)| *k == key)?;
    Some(value.to_vec())
}

/// `folder\name.dll/arguments`.
fn dll_name(call: &[u8]) -> &[u8] {
    let path = call.split(|&b| b == b'/').next().unwrap_or_default();
    path.rsplit(|&b| b == b'\\').next().unwrap_or_default()
}

/// The number and the text that `getret` gives after a call.
fn dll_answer(file: &[u8], name: &[u8]) -> (Option<i32>, Option<Vec<u8>>) {
    let find = |key: &[u8]| section(file, name).find(|(k, _)| *k == key).map(|(_, v)| v);
    let number = find(b"ret").and_then(|v| str::from_utf8(v).ok()?.parse().ok());
    (number, find(b"str").map(<[u8]>::to_vec))
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &[u8] =
        b"[a.dll]\r\n ret = 5\r\nstr=\"x=y\"\r\n\r\n[Software\\Game]\n\"Path\"=\"C:\\g\"\n";

    #[test]
    fn answers_of_dlls() {
        assert_eq!(dll_name(b"dll\\a.dll/1,2"), b"a.dll");
        assert_eq!(dll_answer(FILE, b"A.DLL"), (Some(5), Some(b"x=y".to_vec())));
        assert_eq!(dll_answer(FILE, b"b.dll"), (None, None));
    }

    #[test]
    fn registry() {
        let value = |path, key| registry_value(FILE, path, key);
        assert_eq!(value(b"Software\\Game", b"Path"), Some(b"C:\\g".to_vec()));
        assert_eq!(value(b"Software\\Game", b"ret"), None);
        assert_eq!(value(b"a.dll", b"Path"), None);
    }
}
