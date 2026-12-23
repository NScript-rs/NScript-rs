// SPDX-License-Identifier: GPL-2.0-or-later
// Ported from ONScripter (ONScripter_command.cpp, ONScripter_event.cpp,
// ScriptParser_command.cpp), Copyright (c) 2001-2020 Ogapee. All rights reserved. `br2`,
// `gettextspeed`, `logsp2utf` and `tachistate` follow Ponscripter, Copyright (c) 2006-2011
// Peter Jolly, "Uncle" Mion Sonozaki and others.

//! Smaller commands: the text log and tags, extra button keys, and questions about the state
//! of the engine.

use nscript_render::{Rect, Sprite};
use nscript_script::{ArgValue, IntArg, Language, Source, TextMode, VarRef};
use nscript_text::{Extent, Style};
use nscript_vm::Result;

use crate::{
    Engine, Input, Key, Request,
    args::Args,
    buttons::Look,
    effect::Effects,
    engine::Wait,
    menu::MenuSettings,
    saving::Saving,
    text::{hex, still},
};

/// Volumes for music, sound effects and voices.
const MUSIC: usize = 0;
const EFFECT: usize = 1;
const VOICE: usize = 2;

pub(crate) struct Extras {
    /// `getenter`, `gettab`, `getpage`, `getfunction` and `btndown`. They last for one wait
    /// for a button.
    keys: ButtonKeys,
    /// `transbtn`: transparent parts of a button cannot be clicked.
    transparent_buttons: bool,
    /// The left button is down.
    held: bool,
    fullscreen: bool,
    /// `langjp` and `langen`: the language that the script is writing now. `None` is both.
    written: Option<Language>,
    /// `showlangjp` and `showlangen` in Ponscripter games: the language that is shown.
    shown: Language,
    /// The line being read is not shown because of its language.
    line_is_hidden: bool,
    volumes: [i32; 3],
    /// The `[tag]` of the present page, and what `gettag` has not taken of it.
    tag: Vec<u8>,
    unread_tag: Vec<u8>,
    /// Tags of old pages, the newest last. Saves do not keep them.
    old_tags: Vec<Vec<u8>>,
}

#[derive(Default)]
struct ButtonKeys {
    enter: bool,
    tab: bool,
    page: bool,
    function: bool,
    press: bool,
}

impl Default for Extras {
    fn default() -> Self {
        Self {
            keys: ButtonKeys::default(),
            transparent_buttons: false,
            held: false,
            fullscreen: false,
            written: None,
            shown: Language::English,
            line_is_hidden: false,
            volumes: [100; 3],
            tag: Vec::new(),
            unread_tag: Vec::new(),
            old_tags: Vec::new(),
        }
    }
}

impl Extras {
    /// A wait for a button is over.
    pub(crate) fn end_button_wait(&mut self) {
        self.keys = ButtonKeys::default();
    }

    /// `btndef`.
    pub(crate) fn new_buttons(&mut self) {
        self.end_button_wait();
        self.transparent_buttons = false;
    }

    /// The page goes into the log.
    pub(crate) fn keep_tag(&mut self, max_pages: usize) {
        self.old_tags.push(std::mem::take(&mut self.tag));
        let extra = self.old_tags.len().saturating_sub(max_pages);
        self.old_tags.drain(..extra);
        self.unread_tag.clear();
    }

    /// The log is replaced, as by loading a game.
    pub(crate) fn forget_tags(&mut self) {
        self.tag.clear();
        self.unread_tag.clear();
        self.old_tags.clear();
    }

    pub(crate) fn set_tag(&mut self, tag: &[u8]) {
        self.tag = tag.to_vec();
        self.unread_tag = tag.to_vec();
    }
}

/// The text of a page without the marks that the text window adds.
fn plain_text(page: &[u8], keeps_lines: bool) -> Vec<u8> {
    let mut text = Vec::new();
    let mut bytes = page.iter();
    while let Some(&byte) = bytes.next() {
        match byte {
            // A colour, then `#RRGGBB`.
            0x0b => _ = bytes.nth(6),
            0x0e | 0x0f => {}
            b'\n' if !keeps_lines => {}
            _ => text.push(byte),
        }
    }
    text
}

impl Engine {
    fn show_language(&mut self, language: Language) {
        self.vm.set_language(language);
        self.extras.shown = language;
    }

    /// Whether the text that the script writes now is in the language that is not shown. Only
    /// Ponscripter games need this. In others the script reader leaves out such lines.
    fn writes_hidden(&self) -> bool {
        let written = self.extras.written;
        self.vm.dialect().is_ponscripter() && written.is_some_and(|w| w != self.extras.shown)
    }

    /// Asks this for each piece of text.
    pub(crate) fn hides_text(&mut self) -> bool {
        self.extras.line_is_hidden = self.writes_hidden();
        self.extras.line_is_hidden
    }

    /// Asks this for each end of a line of text.
    pub(crate) fn hides_line_end(&mut self) -> bool {
        std::mem::take(&mut self.extras.line_is_hidden)
    }

    /// Tells the engine whether the window covers the screen, for `isfull`.
    pub fn set_fullscreen(&mut self, fullscreen: bool) {
        self.extras.fullscreen = fullscreen;
    }

    /// Carries out one of the smaller commands. Returns whether it is one.
    pub(crate) fn extra_command(&mut self, name: &str, a: Args<'_>) -> Result<bool> {
        match name {
            "br2" => self.text.br_percent(a.int(0)),
            "puttext" => {
                let text = a.bytes(0);
                // The marker of half-width text is not shown.
                match text {
                    [b'`' | b'^', rest @ ..] => self.feed_text(rest.to_vec(), TextMode::HalfWidth),
                    _ => self.feed_text(text.to_vec(), TextMode::Plain),
                }
            }
            "textshow" => {
                self.text_shown = true;
                self.redraw_all();
            }
            "texthide" => {
                // Until something else changes the screen.
                let shown = std::mem::replace(&mut self.text_shown, true);
                self.redraw_all();
                self.scene.text = None;
                let all = self.screen.rect();
                self.scene.draw(&mut self.screen, all);
                self.text_shown = shown;
            }
            "gettext" => {
                let text = plain_text(self.text.page(), false);
                self.store_str(a.target(0), text)?;
            }
            "getlog" => {
                let page = self.log_page(a.int(1));
                let text = page.map_or_else(Vec::new, |page| plain_text(page, true));
                self.store_str(a.target(0), text)?;
            }
            "checkpage" => {
                let exists = self.log_page(a.int(1)).is_some();
                self.store(a.target(0), exists.into())?;
            }
            "gettaglog" => {
                let back = usize::try_from(a.int(1)).unwrap_or(0);
                let tags = &self.extras.old_tags;
                let tag = match back {
                    0 => Some(&self.extras.tag),
                    _ => tags.len().checked_sub(back).map(|i| &tags[i]),
                };
                let tag = tag.cloned().unwrap_or_default();
                self.store_str(a.target(0), tag)?;
            }
            "gettag" => self.get_tag(a)?,
            "gettextspeed" => {
                let delay = self.text.delay().map_or(-1, |delay| delay as i32);
                self.store(a.target(0), delay)?;
            }
            "logsp" | "logsp2" | "logsp2utf" => self.load_log_sprite(name, a),

            "langjp" => self.extras.written = Some(Language::Japanese),
            "langen" => self.extras.written = Some(Language::English),
            "langall" => self.extras.written = None,
            "getreadlang" => {
                let number = match self.extras.written {
                    Some(Language::English) => 0,
                    Some(Language::Japanese) => 1,
                    None if self.vm.dialect().is_ponscripter() => -1,
                    None => 1,
                };
                self.store(a.target(0), number)?;
            }
            "showlangjp" => self.show_language(Language::Japanese),
            "showlangen" => self.show_language(Language::English),
            // These are about the page of the language that is not shown, which is not kept.
            "textclear" | "lookbackflush" if self.writes_hidden() => {}

            "getenter" => self.extras.keys.enter = true,
            "gettab" => self.extras.keys.tab = true,
            "getpage" => self.extras.keys.page = true,
            "getfunction" => self.extras.keys.function = true,
            "btndown" => self.extras.keys.press = a.int(0) == 1,
            "transbtn" => self.extras.transparent_buttons = true,
            "spstr" => self.run_control(a.bytes(0)),
            "movemousecursor" => {
                let (x, y) = (a.int(0), a.int(1));
                self.requests.push(Request::MoveCursor { x, y });
                self.input(Input::Move { x, y });
            }

            "definereset" => self.define_reset()?,
            // There is no way to type yet, so the variable gets the default.
            "input" => self.store_str(a.target(0), a.bytes(2).to_vec())?,
            "isfull" => self.store(a.target(0), self.extras.fullscreen.into())?,
            "menu_window" | "menu_full" => {
                let fullscreen = name == "menu_full";
                if fullscreen != self.extras.fullscreen {
                    self.extras.fullscreen = fullscreen;
                    self.requests.push(Request::Fullscreen(fullscreen));
                }
            }
            "date" | "time" => {
                let now = self.files.storage.now().unwrap_or_default();
                let parts = match name {
                    "date" => [now.year % 100, now.month, now.day],
                    _ => [now.hour, now.minute, now.second],
                };
                for (i, part) in parts.into_iter().enumerate() {
                    self.store(a.target(i), part as i32)?;
                }
            }
            "tachistate" => {
                for place in 0..3 {
                    let shown = self.portraits[place].is_some();
                    self.store(a.target(place), shown.into())?;
                }
            }
            "getbgmvol" | "getmp3vol" => self.store(a.target(0), self.extras.volumes[MUSIC])?,
            "getsevol" => self.store(a.target(0), self.extras.volumes[EFFECT])?,
            "getvoicevol" => self.store(a.target(0), self.extras.volumes[VOICE])?,
            "defmp3vol" => self.set_default_volume(MUSIC, "bgmvol", a.int(0)),
            "defsevol" => self.set_default_volume(EFFECT, "sevol", a.int(0)),
            "defvoicevol" => self.set_default_volume(VOICE, "voicevol", a.int(0)),
            // These only take note. The sound command goes on to the application.
            "mp3vol" | "bgmvol" => {
                self.extras.volumes[MUSIC] = a.int(0);
                return Ok(false);
            }
            "sevol" => {
                self.extras.volumes[EFFECT] = a.int(0);
                return Ok(false);
            }
            "voicevol" => {
                self.extras.volumes[VOICE] = a.int(0);
                return Ok(false);
            }
            "roff" => self.menu_enabled = false,
            "menu_automode" => self.start_automatic(),

            // Accepted without effect, on purpose. They are about things that this engine
            // does by itself or does not have. `shell` must never open what a script names.
            "nsa" | "ns2" | "ns3" | "versionstr" | "killmenu" | "defaultfont" | "errorsave"
            | "h_rendering" | "vsp_when" | "dsound" | "mode_wave_demo" | "menu_waveon"
            | "automode" | "steamsetachieve" | "say" | "texec2" | "mode_ext" | "shell" => {}
            _ => return Ok(false),
        }
        Ok(true)
    }

    fn store_str(&mut self, target: Option<&VarRef>, value: Vec<u8>) -> Result<()> {
        match target {
            Some(VarRef::Str(n)) => self.vm.memory_mut().set_str(*n, value),
            _ => Ok(()),
        }
    }

    /// The text of the page `back` pages ago. 0 is the present one.
    fn log_page(&self, back: i32) -> Option<&[u8]> {
        match usize::try_from(back).unwrap_or(0) {
            0 => Some(self.text.page()),
            back => {
                let i = self.saving.pages.len().checked_sub(back)?;
                Some(&self.saving.pages[i])
            }
        }
    }

    /// `gettag`: the parts of `[a/b]` that `pretextgosub` was called for.
    fn get_tag(&mut self, a: Args<'_>) -> Result<()> {
        let tag = std::mem::take(&mut self.extras.unread_tag);
        let mut parts = (!tag.is_empty())
            .then(|| tag.split(|&b| b == b'/'))
            .into_iter()
            .flatten();
        for i in 0..a.len() {
            let part = parts.next().unwrap_or_default();
            match a.target(i) {
                target @ Some(VarRef::Str(_)) => self.store_str(target, part.to_vec())?,
                target => {
                    let value = self.vm.evaluate_int(part).map_or(0, |(value, _)| value);
                    self.store(target, value)?;
                }
            }
        }
        Ok(())
    }

    /// `logsp` draws a string into a sprite as large as the text window, with line breaks.
    fn load_log_sprite(&mut self, command: &str, a: Args<'_>) {
        let number = a.int(0);
        let Ok(number) = u32::try_from(number) else {
            return;
        };
        let window = self.text.style();
        let [columns, rows] = match window.extent {
            Extent::Cells(columns, rows) => [columns, rows],
            Extent::Pixels(width, height) => [
                width / window.size[0].max(1),
                height / window.size[1].max(1),
            ],
        };
        let mut style = Style {
            extent: Extent::Cells(columns, rows),
            ..window.clone()
        };
        let mut first_color = 4;
        if command != "logsp" {
            style.size = [a.int(4), a.int(5)];
            // `logsp2utf` gives the distance between characters, not the space.
            style.space = match command {
                "logsp2utf" => [a.int(6).saturating_sub(a.int(4)), a.int(7)],
                _ => [a.int(6), a.int(7)],
            };
            first_color = 8;
        }
        let colors = (first_color..a.len()).filter_map(|i| a.color(i));
        let mut colors: Vec<_> = colors.map(hex).collect();
        if colors.is_empty() {
            colors.push(0xffffff);
        }
        let image = self.text.draw_sprite(a.bytes(1), &style, &colors, false);
        let mut sprite = Sprite::from_premultiplied(image, still(colors.len()), self.now);
        (sprite.x, sprite.y) = (a.int(2), a.int(3));
        self.saving.names.sprites.remove(&number);
        self.scene.sprites.insert(number, sprite);
    }

    fn set_default_volume(&mut self, kind: usize, command: &'static str, volume: i32) {
        self.extras.volumes[kind] = volume;
        let value = ArgValue::Int(IntArg {
            value: volume,
            source: Source::Const,
        });
        self.requests.push(Request::Sound {
            command,
            args: vec![value],
        });
    }

    /// `definereset` goes back to the definition section, as when the game starts.
    fn define_reset(&mut self) -> Result<()> {
        self.save_globals();
        self.clear_state();
        self.vm.define_again()?;
        self.saving = Saving::default();
        self.menu_settings = MenuSettings::new(&self.vm);
        self.menu_enabled = true;
        self.effects = Effects::default();
        self.text_routine = None;
        self.tag_routine = None;
        self.extras = Extras {
            fullscreen: self.extras.fullscreen,
            volumes: self.extras.volumes,
            ..Extras::default()
        };
        self.redraw_all();
        Ok(())
    }

    /// The button at this place that the pointer is on.
    pub(crate) fn button_under(&self, x: i32, y: i32) -> Option<usize> {
        if !self.extras.transparent_buttons {
            return self.buttons.at(x, y);
        }
        let point = Rect::new(x, y, 1, 1);
        let mut best = (0, None);
        for (i, button) in self.buttons.list.iter().enumerate() {
            if button.area.intersect(point).is_none() {
                continue;
            }
            let alpha = match &button.look {
                Look::Sprite { sprite, .. } => {
                    let sprite = self.scene.sprites.get(sprite);
                    sprite.map_or(0, |sprite| sprite.alpha_at(x, y))
                }
                Look::Image(image) | Look::Choice(image) => image.alpha_at(x, y),
            };
            if alpha > best.0 {
                best = (alpha, Some(i));
            }
        }
        best.1
    }

    /// Input that only some commands ask for. Returns whether it is used up.
    pub(crate) fn extra_input(&mut self, input: Input) -> bool {
        let waits = matches!(self.wait, Wait::Button { .. });
        let number = match input {
            Input::MouseDown => {
                self.extras.held = true;
                if waits && self.extras.keys.press {
                    self.press_under_pointer();
                }
                return true;
            }
            // A drag reports every movement.
            Input::Move { x, y } if waits && self.extras.held && self.extras.keys.press => {
                (self.pointer.x, self.pointer.y) = (x, y);
                self.update_hover();
                self.press_under_pointer();
                return true;
            }
            Input::Click => {
                self.extras.held = false;
                return false;
            }
            Input::Press(Key::Enter) if self.extras.keys.enter => -19,
            Input::Press(Key::Tab) if self.extras.keys.tab => -20,
            Input::Press(Key::PageUp) if self.extras.keys.page => -12,
            Input::Press(Key::PageDown) if self.extras.keys.page => -13,
            Input::Press(Key::F(n @ 1..=12)) if self.extras.keys.function => -20 - i32::from(n),
            _ => return false,
        };
        if waits {
            self.press_button(number);
        }
        waits
    }

    fn press_under_pointer(&mut self) {
        let over = self.buttons.over.and_then(|i| self.buttons.list.get(i));
        self.press_button(over.map_or(0, |button| button.number));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_without_marks() {
        let page = b"\x0b#ffffffab\n\x0ecd\x0fe";
        assert_eq!(plain_text(page, true), b"ab\ncde");
        assert_eq!(plain_text(page, false), b"abcde");
    }
}
