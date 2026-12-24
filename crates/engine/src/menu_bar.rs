// SPDX-License-Identifier: GPL-2.0-or-later

//! The menu bar that a script makes with `resetmenu` and `insertmenu`. There is no real one,
//! so F10 opens it as a page of the menu. Items that this engine has no use for, such as those
//! for fonts and CD audio, are left out.

use nscript_script::Encoding;

use crate::{
    Engine, Request,
    engine::Wait,
    menu::{Action, Page},
};

/// Deepest level of submenus.
const MAX_LEVEL: i32 = 16;

#[derive(Clone, Debug)]
pub(crate) struct Item {
    text: Vec<u8>,
    /// In small letters.
    code: Vec<u8>,
    /// For `SUB`.
    items: Vec<Item>,
}

impl Item {
    fn is_menu(&self) -> bool {
        self.code == b"sub"
    }

    /// Whether choosing it does something.
    fn is_useful(&self) -> bool {
        match &*self.code {
            b"sub" => self.items.iter().any(Self::is_useful),
            b"end" | b"reset" | b"version" | b"skip" | b"auto" | b"textslow" | b"textmiddle"
            | b"textfast" | b"full" | b"window" | b"clickdef" | b"clickpage" => true,
            _ => false,
        }
    }
}

/// `insertmenu`: puts an item at the head of the menu, or of the newest submenu at this level.
pub(crate) fn insert(mut items: &mut Vec<Item>, text: &[u8], code: &[u8], level: i32) {
    for _ in 0..level.clamp(0, MAX_LEVEL) {
        if !items.first().is_some_and(Item::is_menu) {
            break;
        }
        items = &mut items[0].items;
    }
    items.insert(
        0,
        Item {
            text: text.to_vec(),
            code: code.to_ascii_lowercase(),
            items: Vec::new(),
        },
    );
}

impl Engine {
    /// The items of a submenu. `path` has the position of each menu that leads to it.
    fn bar_items(&self, path: &[usize]) -> &[Item] {
        let mut items = self.menu_settings.bar.as_slice();
        for &i in path {
            items = items.get(i).map_or(&[], |item| &item.items);
        }
        items
    }

    /// Opens the menu bar of the script while the game waits for the player.
    pub(crate) fn open_menu_bar(&mut self) {
        let waits = matches!(
            self.wait,
            Wait::TextClick { .. } | Wait::Choice | Wait::Button { .. }
        );
        if waits && self.menu_settings.bar.iter().any(Item::is_useful) {
            self.skipping = false;
            self.open_menu(Page::Bar(Vec::new()));
        }
    }

    /// The lines of a submenu, each with the number of its button.
    pub(crate) fn bar_lines(&self, path: &[usize]) -> Vec<(i32, Vec<u8>)> {
        let mark = match self.vm.dialect().encoding {
            Encoding::Utf8 => self.encode(" >"),
            _ => self.encode("　＞"),
        };
        let items = (1..).zip(self.bar_items(path));
        let items = items.filter(|(_, item)| item.is_useful());
        let line = |(number, item): (i32, &Item)| {
            let mark = if item.is_menu() { &*mark } else { b"" };
            (number, [&item.text, mark].concat())
        };
        items.map(line).collect()
    }

    /// The player chose an item, or went back with a right click.
    pub(crate) fn press_bar(&mut self, mut path: Vec<usize>, number: i32) {
        if number == -1 {
            return match path.pop() {
                Some(_) => self.open_menu(Page::Bar(path)),
                None => self.close_menu(),
            };
        }
        let Ok(index) = usize::try_from(number - 1) else {
            return;
        };
        let Some(item) = self.bar_items(&path).get(index).cloned() else {
            return;
        };
        if item.is_menu() {
            path.push(index);
            return self.open_menu(Page::Bar(path));
        }
        self.close_menu();
        match &*item.code {
            b"end" => self.open_menu(Page::Ask(Action::End)),
            b"reset" => self.open_menu(Page::Ask(Action::Reset)),
            b"version" => {
                let text = self.menu_settings.version.clone();
                self.open_menu(Page::Ask(Action::Message(text)));
            }
            b"skip" => self.start_skipping(),
            b"auto" => self.start_automatic(),
            b"textslow" => self.text_settings.speed = 0,
            b"textmiddle" => self.text_settings.speed = 1,
            b"textfast" => self.text_settings.speed = 2,
            b"full" | b"window" => {
                let fullscreen = item.code == b"full";
                self.set_fullscreen(fullscreen);
                self.requests.push(Request::Fullscreen(fullscreen));
            }
            b"clickdef" => self.skips.to_page_end = false,
            b"clickpage" => self.skips.to_page_end = true,
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn items_go_to_the_head_of_the_newest_submenu() {
        let mut items = Vec::new();
        for (text, code, level) in [
            ("a", "END", 0),
            ("b", "SUB", 0),
            ("c", "SUB", 1),
            ("d", "FULL", 2),
            ("e", "FONT", 1),
            ("f", "SKIP", 2),
        ] {
            insert(&mut items, text.as_bytes(), code.as_bytes(), level);
        }
        let names = |items: &[Item]| {
            let names = items.iter().map(|item| item.text.clone());
            String::from_utf8(names.collect::<Vec<_>>().concat()).unwrap()
        };
        assert_eq!(names(&items), "ba");
        // `f` has no submenu to go to, so it stays at the level above.
        assert_eq!(names(&items[0].items), "fec");
        assert_eq!(names(&items[0].items[2].items), "d");
        assert!(items[0].is_useful() && !items[0].items[1].is_useful());
    }
}
