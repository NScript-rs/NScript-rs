// SPDX-License-Identifier: GPL-2.0-or-later
// Ported from ONScripter (ONScripter_rmenu.cpp), Copyright (c) 2001-2020 Ogapee. All rights
// reserved.

//! The right-click menu, its pages for saving, loading and reading old text, and questions.
//!
//! While a page of the menu is open, it takes the place of the text window, the buttons and
//! the wait. They come back when it closes.

use std::collections::BTreeMap;

use nscript_render::{Rect, Sprite, Transparency, Window};
use nscript_script::{Encoding, VarRef};
use nscript_text::{Extent, PausedPage, Style};
use nscript_vm::{Result, Vm};

use crate::{
    Engine, SaveTime,
    args::Args,
    buttons::{Button, Buttons, Look},
    engine::Wait,
    game::codec,
    menu_bar, sounds,
    text::{hex, usual_shadow},
};

/// Most slots that a page can show.
const MAX_SLOTS: i32 = 100;

/// `menuselectvoice`.
const OPEN: usize = 0;
const CANCEL: usize = 1;
const OVER: usize = 2;
const CLICK: usize = 3;
const YES: usize = 5;
const NO: usize = 6;

/// `selectvoice`.
const CHOICE_OPEN: usize = 0;
const CHOICE_OVER: usize = 1;
const CHOICE_SELECT: usize = 2;

/// What scripts can change about the menu.
pub(crate) struct MenuSettings {
    style: Style,
    /// `mode_saya`: "windowerase" also removes the sprites that are near.
    erases_sprites: bool,
    window_color: [u8; 3],
    /// `menuselectcolor`: with the pointer on it, without, and for an empty slot.
    colors: [u32; 3],
    /// `rmenu`: the text and what it opens.
    items: Vec<(Vec<u8>, Vec<u8>)>,
    /// `insertmenu`.
    pub bar: Vec<menu_bar::Item>,
    /// `versionstr`, for the menu bar.
    pub version: Vec<u8>,
    /// `savename`: titles of the pages for saving and loading, and the word for a slot.
    names: Option<[Vec<u8>; 3]>,
    slots: i32,
    /// `lookbackcolor`.
    log_color: u32,
    /// `lookbackbutton`: up and down, each with and without the pointer on it.
    log_buttons: [Vec<u8>; 4],
    /// `transmode` when they were named.
    log_transparency: Option<Transparency>,
    /// `lookbacksp`.
    log_sprites: Option<[u32; 2]>,
    /// `menuselectvoice`, `selectvoice` and `clickvoice`.
    menu_sounds: Vec<Vec<u8>>,
    choice_sounds: Vec<Vec<u8>>,
    click_sounds: Vec<Vec<u8>>,
}

impl MenuSettings {
    pub fn new(vm: &Vm) -> Self {
        Self {
            erases_sprites: false,
            style: Style {
                size: [26, 26],
                space: [0, 2],
                bold: true,
                shadow: Some(usual_shadow(vm)),
                ..Style::default()
            },
            window_color: [0xcc; 3],
            colors: [0xffffff, 0xaaaaaa, 0x555599],
            items: Vec::new(),
            bar: Vec::new(),
            version: Vec::new(),
            names: None,
            slots: 9,
            log_color: 0xffff00,
            log_buttons: ["uoncur.bmp", "uoffcur.bmp", "doncur.bmp", "doffcur.bmp"]
                .map(|name| name.into()),
            log_transparency: None,
            log_sprites: None,
            menu_sounds: Vec::new(),
            choice_sounds: Vec::new(),
            click_sounds: Vec::new(),
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) enum Page {
    Items,
    /// The script's menu bar, or the submenu that these positions lead to.
    Bar(Vec<usize>),
    Save,
    Load,
    /// A question or a message.
    Ask(Action),
    /// An old page of text, by its position in `Saving::pages`.
    Log(usize),
    /// The text window is gone until a click.
    Erased,
}

/// What the answer to a question is for.
#[derive(Clone, Debug)]
pub(crate) enum Action {
    Save(i32),
    Load(i32),
    Reset,
    End,
    /// `yesnobox` and `okcancelbox`, which store the answer.
    Store {
        target: Option<VarRef>,
        text: Vec<u8>,
        is_yes_no: bool,
    },
    /// `mesbox`.
    Message(Vec<u8>),
}

/// An open menu, with what it hides.
pub(crate) struct Menu {
    pub page: Page,
    /// Pictures that are not buttons.
    pub labels: Vec<Sprite>,
    opened: u64,
    wait: Wait,
    buttons: Buttons,
    window: Option<Window>,
    text: PausedPage,
    text_shown: bool,
    /// What `take_near_sprites` took: sprites, bars and numbers.
    erased: [BTreeMap<u32, Sprite>; 3],
}

/// The engine's own words, in the language that the encoding of the game suggests.
struct Words {
    save: &'static str,
    load: &'static str,
    slot: &'static str,
    save_question: [&'static str; 2],
    load_question: [&'static str; 2],
    reset_question: &'static str,
    end_question: &'static str,
    /// Yes, no, OK and cancel.
    answers: [&'static str; 4],
}

const JAPANESE: Words = Words {
    save: "＜セーブ＞",
    load: "＜ロード＞",
    slot: "しおり",
    save_question: ["", "にセーブします。よろしいですか？"],
    load_question: ["", "をロードします。よろしいですか？"],
    reset_question: "リセットします。よろしいですか？",
    end_question: "終了します。よろしいですか？",
    answers: ["はい", "いいえ", "ＯＫ", "キャンセル"],
};

const CHINESE: Words = Words {
    save: "＜存档＞",
    load: "＜读档＞",
    slot: "存档",
    save_question: ["保存到", "。确定吗？"],
    load_question: ["读取", "。确定吗？"],
    reset_question: "返回标题画面。确定吗？",
    end_question: "退出游戏。确定吗？",
    answers: ["是", "否", "确定", "取消"],
};

const ENGLISH: Words = Words {
    save: "Save",
    load: "Load",
    slot: "Slot ",
    save_question: ["Save in ", "?"],
    load_question: ["Load ", "?"],
    reset_question: "Return to the title?",
    end_question: "Quit?",
    answers: ["Yes", "No", "OK", "Cancel"],
};

/// A number in full-width digits, with full-width spaces before it.
fn wide_number(number: u32, digits: usize) -> String {
    let text = format!("{number:>digits$}");
    text.chars()
        .map(|c| match c {
            ' ' => '\u{3000}',
            digit => char::from_u32(digit as u32 + 0xfee0).unwrap_or(digit),
        })
        .collect()
}

impl Engine {
    /// Carries out a command that is about the menu. Returns whether it is one.
    pub(crate) fn menu_command(&mut self, name: &str, a: Args<'_>) -> Result<bool> {
        let strings = |a: Args<'_>| (0..a.len()).map(|i| a.bytes(i).to_vec()).collect();
        let settings = &mut self.menu_settings;
        match name {
            "mode_saya" => settings.erases_sprites = true,
            "rmenu" => {
                let pairs =
                    (0..a.len() / 2).map(|i| (a.bytes(i * 2).to_vec(), a.bytes(i * 2 + 1).into()));
                settings.items = pairs.collect();
            }
            "resetmenu" => settings.bar.clear(),
            "insertmenu" => menu_bar::insert(&mut settings.bar, a.bytes(0), a.bytes(1), a.int(2)),
            "versionstr" => {
                let space = self.encode("　");
                self.menu_settings.version = [a.bytes(0), a.bytes(1)].join(&*space);
            }
            "menusetwindow" => {
                settings.style = Style {
                    size: [a.int(0), a.int(1)],
                    space: [a.int(2), a.int(3)],
                    bold: a.int(4) != 0,
                    shadow: (a.int(5) != 0).then_some(self.text_settings.shade_distance),
                    ..Style::default()
                };
                settings.window_color = a.color(6).unwrap_or([0x99; 3]);
            }
            "menuselectcolor" => {
                for (i, color) in settings.colors.iter_mut().enumerate() {
                    *color = a.color(i).map_or(*color, hex);
                }
            }
            "savename" => settings.names = Some([0, 1, 2].map(|i| a.bytes(i).to_vec())),
            "savenumber" => settings.slots = a.int(0).clamp(1, MAX_SLOTS),
            "lookbackcolor" => {
                settings.log_color = a.color(0).map_or(settings.log_color, hex);
            }
            "lookbackbutton" => {
                settings.log_buttons = [0, 1, 2, 3].map(|i| a.bytes(i).to_vec());
                settings.log_transparency = Some(self.transparency.clone());
            }
            "lookbacksp" => {
                let sprites = [a.int(0), a.int(1)].map(|n| u32::try_from(n).ok());
                if let [Some(up), Some(down)] = sprites {
                    settings.log_sprites = Some([up, down]);
                }
            }
            "menuselectvoice" => settings.menu_sounds = strings(a),
            "selectvoice" => settings.choice_sounds = strings(a),
            "clickvoice" => settings.click_sounds = strings(a),
            "systemcall" => self.system_call(a.bytes(0)),
            "yesnobox" | "okcancelbox" => self.open_menu(Page::Ask(Action::Store {
                target: a.target(0).cloned(),
                text: a.bytes(1).to_vec(),
                is_yes_no: name == "yesnobox",
            })),
            "mesbox" => self.open_menu(Page::Ask(Action::Message(a.bytes(0).to_vec()))),
            _ => return Ok(false),
        }
        Ok(true)
    }

    /// What a right click in the text does.
    pub(crate) fn open_right_click_menu(&mut self) {
        let page = match self.menu_settings.items.is_empty() {
            true => Page::Erased,
            false => Page::Items,
        };
        self.open_menu(page);
    }

    /// `systemcall`, or an item of the menu.
    fn system_call(&mut self, name: &[u8]) {
        let page = match name {
            b"skip" | b"automode" => {
                self.close_menu();
                if name == b"skip" {
                    self.start_skipping();
                } else {
                    self.start_automatic();
                }
                return;
            }
            b"reset" => Page::Ask(Action::Reset),
            b"end" => Page::Ask(Action::End),
            b"save" => Page::Save,
            b"load" => Page::Load,
            b"lookback" => Page::Log(self.saving.pages.len().wrapping_sub(1)),
            b"windowerase" => Page::Erased,
            b"rmenu" => Page::Items,
            _ => return self.close_menu(),
        };
        self.open_menu(page);
    }

    /// Opens a page of the menu, or changes to it.
    pub(crate) fn open_menu(&mut self, page: Page) {
        if matches!(page, Page::Log(i) if i >= self.saving.pages.len()) {
            return self.close_menu();
        }
        if self.menu.is_none() {
            if matches!(page, Page::Items) {
                self.menu_sound(OPEN);
            }
            self.menu = Some(Menu {
                page: page.clone(),
                labels: Vec::new(),
                opened: self.now,
                wait: std::mem::replace(&mut self.wait, Wait::Menu),
                buttons: std::mem::take(&mut self.buttons),
                window: self.window.clone(),
                text: self.text.pause_page(),
                text_shown: self.text_shown,
                erased: Default::default(),
            });
        }
        let Some(menu) = &mut self.menu else {
            return;
        };
        menu.page = page.clone();
        menu.labels.clear();
        let window = menu.window.clone();
        self.buttons.clear();
        self.text.clear();
        self.text_shown = true;
        self.window = Some(Window::Shade {
            area: self.screen.rect(),
            color: self.menu_settings.window_color,
        });
        match page {
            Page::Items => self.draw_items(),
            Page::Bar(path) => self.draw_lines(&self.bar_lines(&path)),
            Page::Save => self.draw_slots(false),
            Page::Load => self.draw_slots(true),
            Page::Ask(action) => self.draw_question(&action),
            Page::Log(index) => {
                self.window = window;
                let page = self.saving.pages[index].clone();
                self.text
                    .show_page(&page, Some(self.menu_settings.log_color));
                self.draw_log_buttons(index);
            }
            Page::Erased => {
                self.text_shown = false;
                if self.menu_settings.erases_sprites {
                    self.take_near_sprites();
                }
            }
        }
        self.redraw_all();
        self.update_hover();
    }

    /// `mode_saya`: sprites 0 to 9, bars and numbers go away together with the text window.
    fn take_near_sprites(&mut self) {
        let Some(menu) = &mut self.menu else {
            return;
        };
        let far = self.scene.sprites.split_off(&10);
        menu.erased = [
            std::mem::replace(&mut self.scene.sprites, far),
            std::mem::take(&mut self.scene.bars),
            std::mem::take(&mut self.scene.numbers),
        ];
    }

    /// Goes back to what was there before the menu.
    pub(crate) fn close_menu(&mut self) {
        let Some(menu) = self.menu.take() else {
            return;
        };
        for number in self.menu_settings.log_sprites.into_iter().flatten() {
            if let Some(sprite) = self.scene.sprites.get_mut(&number) {
                sprite.visible = false;
            }
        }
        let [mut sprites, bars, numbers] = menu.erased;
        self.scene.sprites.append(&mut sprites);
        self.scene.bars.extend(bars);
        self.scene.numbers.extend(numbers);
        self.wait = menu.wait;
        // The game's own time stood still.
        if let Wait::TextClick {
            until: Some(until), ..
        } = &mut self.wait
        {
            *until += self.now - menu.opened;
        }
        if let Wait::Button {
            deadline: Some(deadline),
            ..
        } = &mut self.wait
        {
            *deadline += self.now - menu.opened;
        }
        self.buttons = menu.buttons;
        self.window = menu.window;
        self.text.resume_page(menu.text);
        self.text_shown = menu.text_shown;
        self.redraw_all();
        self.update_hover();
    }

    /// The player pressed a button of the menu, or 0 for a click beside them, -1 for a right
    /// click, -2 and -3 for the wheel.
    pub(crate) fn press_menu(&mut self, number: i32) {
        let Some(page) = self.menu.as_ref().map(|menu| menu.page.clone()) else {
            return;
        };
        match (page, number) {
            (Page::Items, 1..) => {
                self.menu_sound(CLICK);
                let item = self.menu_settings.items.get(number as usize - 1);
                if let Some((_, call)) = item.cloned() {
                    self.system_call(&call);
                }
            }
            (Page::Items, -1) => {
                self.menu_sound(CANCEL);
                self.close_menu();
            }
            (Page::Bar(path), number) => self.press_bar(path, number),
            (Page::Save, 1..) => self.open_menu(Page::Ask(Action::Save(number))),
            (Page::Load, 1..) => {
                if self.saved_at(number).is_some() {
                    self.open_menu(Page::Ask(Action::Load(number)));
                }
            }
            (Page::Ask(action), 1) => {
                self.menu_sound(YES);
                self.close_menu();
                if let Err(error) = self.answer_yes(action) {
                    self.failure = Some(error);
                }
            }
            (Page::Ask(action), 2 | -1) => {
                self.menu_sound(NO);
                match action {
                    Action::Save(_) => self.open_menu(Page::Save),
                    Action::Load(_) => self.open_menu(Page::Load),
                    Action::Store { target, .. } => {
                        self.close_menu();
                        self.failure = self.store(target.as_ref(), 0).err();
                    }
                    Action::Reset | Action::End | Action::Message(_) => self.close_menu(),
                }
            }
            (Page::Log(index), 1 | -2) if index > 0 => self.open_menu(Page::Log(index - 1)),
            // This closes the menu behind the last page.
            (Page::Log(index), 2 | -3) => self.open_menu(Page::Log(index + 1)),
            (Page::Save | Page::Load | Page::Log(_), -1) | (Page::Erased, -1..) => {
                self.close_menu();
            }
            _ => {}
        }
    }

    fn answer_yes(&mut self, action: Action) -> Result<()> {
        match action {
            Action::Save(number) => {
                self.save_now(number, None);
            }
            Action::Load(number) => {
                self.load_game(number)?;
            }
            Action::Reset => {
                self.vm.restart()?;
                self.wait = Wait::Nothing;
                self.reset();
            }
            Action::End => {
                self.wait = Wait::Nothing;
                self.end_game();
            }
            Action::Store { target, .. } => {
                self.lua.yes = true;
                self.store(target.as_ref(), 1)?;
            }
            Action::Message(_) => {}
        }
        Ok(())
    }

    /// `NSYesNoBox`: asks the player, and keeps the answer for Lua.
    pub(crate) fn ask_for_lua(&mut self, text: Vec<u8>) {
        self.open_menu(Page::Ask(Action::Store {
            target: None,
            text,
            is_yes_no: true,
        }));
    }

    fn words(&self) -> &'static Words {
        match self.vm.dialect().encoding {
            Encoding::ShiftJis => &JAPANESE,
            Encoding::Gbk => &CHINESE,
            Encoding::Utf8 => &ENGLISH,
        }
    }

    pub(crate) fn encode(&self, text: &str) -> Vec<u8> {
        let codec = codec(self.vm.dialect().encoding);
        let text = codec.encode(text).0;
        // In front of half-width text, as scripts write it.
        match text.is_ascii() && !self.vm.dialect().is_ponscripter() {
            true => [b"`", &*text].concat(),
            false => text.into_owned(),
        }
    }

    /// Title of the page for saving or loading.
    fn page_title(&self, loading: bool) -> Vec<u8> {
        let words = self.words();
        match &self.menu_settings.names {
            Some(names) => names[usize::from(loading)].clone(),
            None => self.encode(if loading { words.load } else { words.save }),
        }
    }

    fn slot_word(&self, number: i32) -> String {
        let digits = if self.menu_settings.slots >= 10 { 2 } else { 1 };
        let name = match &self.menu_settings.names {
            Some([.., name]) => {
                let name = name.strip_prefix(b"`").unwrap_or(name);
                self.decode(name)
            }
            None => self.words().slot.into(),
        };
        match self.is_english() {
            true => format!("{name}{number:>digits$}"),
            false => name + &wide_number(number as u32, digits),
        }
    }

    fn is_english(&self) -> bool {
        self.vm.dialect().encoding == Encoding::Utf8
    }

    fn slot_line(&self, number: i32, time: Option<SaveTime>) -> String {
        let slot = self.slot_word(number);
        let wide = |number| wide_number(number, 2);
        match time {
            Some(time) if self.is_english() => format!(
                "{slot}  {:02}/{:02}  {:02}:{:02}",
                time.month, time.day, time.hour, time.minute
            ),
            None if self.is_english() => format!("{slot}  ------------"),
            Some(time) => {
                let minute = wide(time.minute).replace('\u{3000}', "０");
                let (month, day, hour) = (wide(time.month), wide(time.day), wide(time.hour));
                let [hour_word, minute_word] = match self.vm.dialect().encoding {
                    Encoding::Gbk => ["时", "分"],
                    _ => ["時", "分"],
                };
                format!("{slot}　{month}月{day}日{hour}{hour_word}{minute}{minute_word}")
            }
            None => format!("{slot}　{}", "－".repeat(12)),
        }
    }

    fn menu_pitch(&self) -> [i32; 2] {
        let style = &self.menu_settings.style;
        [0, 1].map(|i| style.size[i].saturating_add(style.space[i]).max(1))
    }

    fn menu_width(&mut self, text: &[u8]) -> i32 {
        self.text.text_width(text, &self.menu_settings.style)
    }

    /// Adds a line that the player can choose. `number` is what choosing it means.
    fn add_line(&mut self, number: i32, text: &[u8], x: i32, y: i32, is_empty: bool) {
        let [over, normal, empty] = self.menu_settings.colors;
        let colors = [if is_empty { empty } else { normal }, over];
        let style = &self.menu_settings.style;
        let image = self.text.draw_sprite(text, style, &colors, true);
        let area = Rect::new(x, y, image.width() as i32 / 2, image.height() as i32);
        let mut sprite = Sprite::from_premultiplied(image, crate::text::still(2), self.now);
        (sprite.x, sprite.y) = (x, y);
        self.buttons.add(Button {
            number,
            area,
            look: Look::Choice(sprite),
        });
    }

    /// Adds white text in the middle of the screen.
    fn add_label(&mut self, text: &[u8], y: i32) {
        let mut style = self.menu_settings.style.clone();
        let width = self.menu_width(text);
        let room = self.screen.width() as i32;
        let pitch = self.menu_pitch();
        // Only the messages of scripts may be longer than the screen.
        let is_long = width > room;
        if is_long {
            let rows = self.screen.height() as i32 / pitch[1];
            style.extent = Extent::Cells((room / pitch[0] - 2).max(1), rows.max(1));
        }
        let image = self.text.draw_sprite(text, &style, &[0xffffff], !is_long);
        let mut sprite = Sprite::from_premultiplied(image, crate::text::still(1), self.now);
        (sprite.x, sprite.y) = ((room - sprite.width() as i32) / 2, y);
        if let Some(menu) = &mut self.menu {
            menu.labels.push(sprite);
        }
    }

    fn draw_items(&mut self) {
        let items = self.menu_settings.items.iter();
        let lines: Vec<_> = (1..).zip(items.map(|(text, _)| text.clone())).collect();
        self.draw_lines(&lines);
    }

    /// Lines in the middle of the screen, each with the number of its button.
    fn draw_lines(&mut self, items: &[(i32, Vec<u8>)]) {
        let pitch = self.menu_pitch();
        let widths = items.iter().map(|(_, text)| self.menu_width(text));
        let width = widths.max().unwrap_or(0) + pitch[0];
        let x = (self.screen.width() as i32 - width) / 2;
        let y = (self.screen.height() as i32 - items.len() as i32 * pitch[1]) / 2;
        for (i, (number, text)) in (0..).zip(items) {
            self.add_line(*number, text, x, y + i * pitch[1], false);
        }
    }

    fn draw_slots(&mut self, loading: bool) {
        let slots = self.menu_settings.slots;
        let pitch = self.menu_pitch();
        let mut lines = Vec::new();
        for number in 1..=slots {
            let time = self.saved_at(number);
            let line = self.encode(&self.slot_line(number, time));
            lines.push((line, time.is_none()));
        }
        let widths = lines.iter().map(|(line, _)| self.menu_width(line));
        let width = widths.max().unwrap_or(0);
        let x = (self.screen.width() as i32 - width) / 2;
        let y = (self.screen.height() as i32 - (slots + 2) * pitch[1]) / 2;
        self.add_label(&self.page_title(loading), y);
        for (number, (line, is_empty)) in (1..).zip(&lines) {
            self.add_line(number, line, x, y + (number + 1) * pitch[1], *is_empty);
        }
    }

    fn draw_question(&mut self, action: &Action) {
        let words = self.words();
        let about = |[before, after]: [&str; 2], number| {
            let slot = self.slot_word(number);
            self.encode(&format!("{before}{}{after}", slot.trim_end()))
        };
        let text = match action {
            Action::Save(number) => about(words.save_question, *number),
            Action::Load(number) => about(words.load_question, *number),
            Action::Reset => self.encode(words.reset_question),
            Action::End => self.encode(words.end_question),
            Action::Store { text, .. } | Action::Message(text) => text.clone(),
        };
        let answers = match action {
            Action::Message(_) => &words.answers[2..3],
            Action::Store {
                is_yes_no: false, ..
            } => &words.answers[2..],
            _ => &words.answers[..2],
        };
        let pitch = self.menu_pitch();
        let screen = self.screen.rect();
        let y = (screen.h - 3 * pitch[1]) / 2;
        self.add_label(&text, y);
        let labels = self.menu.as_ref().map(|menu| &menu.labels);
        let label = labels.and_then(|labels| labels.last());
        let height = label.map_or(0, |label| label.height() as i32);
        let y = y + height.max(pitch[1]) + pitch[1];
        let answers: Vec<_> = answers.iter().map(|answer| self.encode(answer)).collect();
        let width = self.menu_width(&text).clamp(10 * pitch[0], screen.w);
        let middles = match answers.len() {
            1 => [screen.w / 2; 2],
            _ => [-1, 1].map(|side| screen.w / 2 + side * width / 5),
        };
        for (i, answer) in answers.iter().enumerate() {
            let x = middles[i] - self.menu_width(answer) / 2;
            self.add_line(i as i32 + 1, answer, x, y, false);
        }
    }

    /// Buttons for the page before and after, at the upper and lower end of the text window.
    fn draw_log_buttons(&mut self, index: usize) {
        let area = match &self.window {
            Some(Window::Shade { area, .. }) => area.intersect(self.screen.rect()),
            Some(Window::Image(sprite)) => Some(crate::engine::area_of(sprite)),
            None => None,
        };
        let area = area.unwrap_or(self.screen.rect());
        let third = area.h / 3;
        for (down, exists) in [(false, index > 0), (true, true)] {
            let number = 1 + i32::from(down);
            if let Some(sprites) = self.menu_settings.log_sprites {
                let sprite = sprites[usize::from(down)];
                if let Some(image) = self.scene.sprites.get_mut(&sprite) {
                    image.visible = exists;
                    if exists {
                        image.set_cell(0);
                        let look = Look::Sprite {
                            sprite,
                            on_enter: None,
                            on_leave: None,
                            on_press: None,
                        };
                        let area = crate::engine::area_of(image);
                        self.buttons.add(Button { number, area, look });
                    }
                }
                continue;
            }
            if !exists {
                continue;
            }
            let names = &self.menu_settings.log_buttons[usize::from(down) * 2..][..2];
            let names = [names[0].clone(), names[1].clone()];
            let transparency = self.transparency.clone();
            if let Some(transparency) = &self.menu_settings.log_transparency {
                self.transparency = transparency.clone();
            }
            let [over, normal] = names.map(|name| {
                let mut sprite = self.load_image_string(&name)?;
                sprite.x = area.x + area.w - sprite.width() as i32;
                sprite.y = match down {
                    false => area.y,
                    true => area.y + area.h - sprite.height() as i32,
                };
                Some(sprite)
            });
            self.transparency = transparency;
            if let (Some(menu), Some(normal)) = (&mut self.menu, normal) {
                menu.labels.push(normal);
            }
            let y = if down { area.y + third * 2 } else { area.y };
            // The area works even if the game has no picture for it.
            let nothing = || {
                let empty = nscript_render::Surface::new(1, 1, 0);
                Sprite::from_premultiplied(empty, crate::text::still(1), self.now)
            };
            self.buttons.add(Button {
                number,
                area: Rect::new(area.x, y, area.w, third),
                look: Look::Image(over.unwrap_or_else(nothing)),
            });
        }
    }

    fn play_click(&mut self, file: Option<Vec<u8>>) {
        if let Some(file) = file.filter(|file| !file.is_empty()) {
            self.requests.push(sounds::request("wave", &[&file]));
        }
    }

    fn menu_sound(&mut self, kind: usize) {
        self.play_click(self.menu_settings.menu_sounds.get(kind).cloned());
    }

    pub(crate) fn hover_sound(&mut self) {
        let settings = &self.menu_settings;
        let file = match self.menu {
            Some(_) => settings.menu_sounds.get(OVER),
            None => settings.choice_sounds.get(CHOICE_OVER),
        };
        self.play_click(file.cloned());
    }

    pub(crate) fn choice_sound(&mut self, chosen: bool) {
        let kind = if chosen { CHOICE_SELECT } else { CHOICE_OPEN };
        self.play_click(self.menu_settings.choice_sounds.get(kind).cloned());
    }

    /// For a click in the text.
    pub(crate) fn click_sound(&mut self, new_page: bool) {
        let file = self.menu_settings.click_sounds.get(usize::from(new_page));
        self.play_click(file.cloned());
    }
}
