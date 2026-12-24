// SPDX-License-Identifier: GPL-2.0-or-later

//! What an application with controls of its own needs: the text as text, a place to go on
//! from, and switches for what the player otherwise does with keys and the menu.

use nscript_script::Encoding;
use nscript_vm::Result;

use crate::{Engine, engine::Wait, menu::Page};

/// Most finished pages that wait for [`Engine::take_finished_pages`].
pub(crate) const MAX_FINISHED: usize = 64;

impl Engine {
    /// The text on the screen, or `None` while a page of the menu is in its place.
    pub fn page_text(&self) -> Option<String> {
        self.menu.is_none().then(|| self.plain(self.text.page()))
    }

    /// The pages that ended since the last call, the oldest first.
    pub fn take_finished_pages(&mut self) -> Vec<String> {
        let pages = std::mem::take(&mut self.saving.finished);
        pages.iter().map(|page| self.plain(page)).collect()
    }

    /// Whether a page of the right-click menu is open.
    pub fn menu_is_open(&self) -> bool {
        self.menu.is_some()
    }

    /// Takes the text off the screen until the next click. Returns whether that was possible.
    pub fn hide_text(&mut self) -> bool {
        let can_hide = matches!(self.wait, Wait::TextClick { .. } | Wait::Choice);
        if can_hide {
            self.skipping = false;
            self.open_menu(Page::Erased);
        }
        can_hide
    }

    pub fn is_automatic(&self) -> bool {
        self.text_settings.automatic
    }

    pub fn set_automatic(&mut self, automatic: bool) {
        if automatic {
            self.start_automatic();
        } else if self.text_settings.automatic {
            self.stop_automatic();
        }
    }

    pub fn set_skipping(&mut self, skipping: bool) {
        if skipping {
            self.set_automatic(false);
            self.start_skipping();
        } else {
            self.skipping = false;
        }
    }

    /// Makes skipping stop at new text, or go over all text, whatever the game says. Without
    /// this the game decides. Call it before the game runs.
    pub fn set_skips_new_text(&mut self, skips: bool) {
        self.skips.set_rule(skips);
    }

    /// Whether the script has come to the end of its settings. A game can only be loaded then.
    pub fn has_started(&self) -> bool {
        self.saving.has_started
    }

    /// The game as it was at the start of this page, as a save file. `None` if there was no
    /// text yet.
    pub fn snapshot(&self) -> Option<Vec<u8>> {
        let slot = self.saving.point.as_ref()?;
        Some(slot.write(self.save_format(), None))
    }

    /// Goes on from what [`Engine::snapshot`] gave. Returns whether that worked.
    pub fn restore(&mut self, snapshot: &[u8]) -> Result<bool> {
        self.load_data(snapshot)
    }

    /// Text of a page without the marks for its look. Of ruby, only the main text is kept.
    fn plain(&self, page: &[u8]) -> String {
        let page = crate::saving::plain_page(page);
        let text: String = self.decode(&page);
        let text: String = text
            .chars()
            .filter(|&c| c == '\n' || !c.is_control())
            .collect();
        without_ruby(&text).trim_matches('\n').to_owned()
    }

    pub fn encoding(&self) -> Encoding {
        self.vm.dialect().encoding
    }
}

/// `(漢字/かんじ)` becomes `漢字`.
fn without_ruby(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('(') {
        out.push_str(&rest[..start]);
        rest = &rest[start..];
        let ruby = rest.find(')').and_then(|end| {
            let (base, _) = rest[1..end].split_once('/')?;
            (!base.is_empty() && !base.is_ascii()).then_some((base, end))
        });
        match ruby {
            Some((base, end)) => {
                out.push_str(base);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('(');
                rest = &rest[1..];
            }
        }
    }
    out + rest
}

#[cfg(test)]
mod tests {
    use super::without_ruby;

    #[test]
    fn ruby() {
        assert_eq!(without_ruby("その(扉/とびら)が"), "その扉が");
        assert_eq!(without_ruby("(1/2) (笑) ("), "(1/2) (笑) (");
    }
}
