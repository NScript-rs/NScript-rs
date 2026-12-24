// SPDX-License-Identifier: GPL-2.0-or-later
// Ported from ONScripter (ONScripter_file.cpp, ONScripter_file2.cpp, ONScripter_command.cpp),
// Copyright (c) 2001-2020 Ogapee. All rights reserved.

//! Saves in the format of the original engines.
//!
//! A save does not hold the present moment but the start of the page, so that the player sees
//! the whole page again. The engine remembers that state when the first text of a page comes,
//! and saving writes it out.

use std::collections::BTreeMap;

use nscript_lua::Value;
use nscript_render::{Affine, BlendMode, Negative, Rect, Sprite, Surface, Window};
use nscript_saves::{
    Bar, Format, Frame, Limits, Number, Portrait, Slot, SpriteEx, read_globals, write_globals,
};
use nscript_script::{ArgValue, Env};
use nscript_text::{Extent, Style};
use nscript_vm::{Place, Result, SavedFrame};

use crate::{
    Engine, Request,
    app::MAX_FINISHED,
    args::Args,
    effect::Effect,
    engine::{Wait, area_of},
    images,
    lua::Purpose,
    sounds::{Sounds, Track},
    text::{hex, rgb_of},
};

/// Global variables after the border that a save folder keeps, counted from 0.
const VARIABLES: i32 = 4096;
/// Most local variables that are saved.
const MAX_LOCAL: u32 = 1 << 20;
/// Pages that ONScripter and NScripter keep if `maxkaisoupage` does not say otherwise.
const PAGES: usize = 16;

pub(crate) struct Saving {
    /// The state that the next save writes.
    pub point: Option<Box<Slot>>,
    /// `saveon`: new pages change `point`.
    enabled: bool,
    /// `autosaveoff`: the script decides by itself, with `savepoint`.
    manual: bool,
    /// Nothing is on the page yet.
    pub page_is_new: bool,
    /// The pages before this one, the oldest first.
    pub pages: Vec<Vec<u8>>,
    /// Pages that the application has not taken yet.
    pub finished: Vec<Vec<u8>>,
    /// The `game` command has run.
    pub has_started: bool,
    pub bars: BTreeMap<u32, Bar>,
    pub numbers: BTreeMap<u32, Number>,
    /// The font that `rubyon` names. It only matters to saves.
    pub ruby_font: Vec<u8>,
    max_pages: usize,
    /// `globalon`, `filelog` and `labellog`.
    keeps_globals: bool,
    keeps_file_log: bool,
    keeps_label_log: bool,
    /// `loadgosub`.
    load_routine: Option<Vec<u8>>,
    /// `savedir`, with a separator at the end.
    folder: Vec<u8>,
    screenshot: Option<Surface>,
    /// Names of the images on the screen.
    pub names: Names,
}

impl Default for Saving {
    fn default() -> Self {
        Self {
            point: None,
            enabled: true,
            manual: false,
            page_is_new: true,
            pages: Vec::new(),
            finished: Vec::new(),
            has_started: false,
            bars: BTreeMap::new(),
            numbers: BTreeMap::new(),
            ruby_font: Vec::new(),
            max_pages: PAGES,
            keeps_globals: false,
            keeps_file_log: false,
            keeps_label_log: false,
            load_routine: None,
            folder: Vec::new(),
            screenshot: None,
            names: Names::default(),
        }
    }
}

/// Image strings, which a save holds instead of the images. Those of sprites that are gone may
/// still be here.
#[derive(Default)]
pub(crate) struct Names {
    pub background: Vec<u8>,
    pub portraits: [Vec<u8>; 3],
    pub sprites: BTreeMap<u32, Vec<u8>>,
    pub extended_sprites: BTreeMap<u32, Vec<u8>>,
    pub window: Vec<u8>,
    pub buttons: Vec<u8>,
}

impl Engine {
    /// Carries out a command that is about files and saves. Returns whether it is one.
    pub(crate) fn save_command(&mut self, name: &str, a: Args<'_>) -> Result<bool> {
        match name {
            "savepoint" => self.remember(),
            "saveon" if !self.saving.manual => self.saving.enabled = true,
            "saveoff" if !self.saving.manual => {
                if self.saving.enabled {
                    self.remember_page();
                }
                self.saving.enabled = false;
            }
            "saveon" | "saveoff" => {}
            "autosaveoff" => (self.saving.manual, self.saving.enabled) = (true, false),
            "savegame" | "savegame2" => {
                let title = (name == "savegame2").then(|| a.bytes(1));
                self.save_now(a.int(0), title);
            }
            "loadgame" => {
                self.load_game(a.int(0))?;
            }
            "loadgosub" => self.saving.load_routine = Some(a.bytes(0).to_vec()),
            "savedir" => {
                self.saving.folder = [a.bytes(0), b"\\"].concat();
            }
            "savefileexist" => {
                let exists = self.saved_at(a.int(1)).is_some();
                self.store(a.target(0), exists.into())?;
            }
            "savetime" => {
                let time = self.saved_at(a.int(0)).unwrap_or_default();
                let parts = [time.month, time.day, time.hour, time.minute];
                for (i, value) in parts.into_iter().enumerate() {
                    self.store(a.target(i + 1), value as i32)?;
                }
            }
            "getsavestr" => {
                let title = self.saved_title(a.int(1)).unwrap_or_default();
                if let Some(nscript_script::VarRef::Str(n)) = a.target(0) {
                    self.vm.memory_mut().set_str(*n, title)?;
                }
            }
            "maxkaisoupage" => self.saving.max_pages = a.int(0).clamp(1, 10_000) as usize,

            // What they keep is read at the start of the game, when the folder is known.
            "globalon" => self.saving.keeps_globals = true,
            "filelog" => self.saving.keeps_file_log = true,
            "labellog" => self.saving.keeps_label_log = true,
            "game" => {
                self.saving.has_started = true;
                self.load_globals()?;
                self.load_logs();
                self.load_read_log();
                self.plan_lua("reset", Purpose::Reset, Vec::new());
            }

            "getscreenshot" => {
                let size = |i| a.int(i).clamp(1, 4096) as u32;
                self.saving.screenshot = Some(shrink(&self.screen, size(0), size(1)));
            }
            "savescreenshot" | "savescreenshot2" => {
                if let Some(picture) = &self.saving.screenshot {
                    let data = bitmap(picture);
                    self.write_file(a.bytes(0), &data);
                }
            }
            "deletescreenshot" => self.saving.screenshot = None,
            "fileexist" => {
                let exists = crate::Assets::read(&mut self.files, a.bytes(1)).is_some();
                self.store(a.target(0), exists.into())?;
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    /// Remembers the present state if the page is still empty.
    pub(crate) fn remember_page(&mut self) {
        // In the middle of a line the script could not go on from here.
        if self.saving.page_is_new && self.text_calls.is_empty() {
            self.remember();
            self.saving.page_is_new = false;
        }
    }

    /// Like [`Engine::remember_page`], but for any line.
    pub(crate) fn remember_line(&mut self) {
        if self.saving.enabled && self.text_calls.is_empty() {
            self.remember();
            self.saving.page_is_new = false;
        }
    }

    /// Text is about to appear.
    pub(crate) fn begin_page(&mut self) {
        if !self.saving.manual && (self.tag_routine.is_none() || self.saving.enabled) {
            self.remember_page();
        }
    }

    /// Keeps the text of the present page, which is about to go.
    pub(crate) fn keep_page(&mut self) {
        self.saving.page_is_new = true;
        let page = self.text.page();
        if !page.is_empty() {
            let page: Vec<u8> = page.iter().copied().filter(|&b| b != 0).collect();
            if self.saving.finished.len() == MAX_FINISHED {
                self.saving.finished.remove(0);
            }
            self.saving.finished.push(page.clone());
            self.saving.pages.push(page);
            let extra = self
                .saving
                .pages
                .len()
                .saturating_sub(self.saving.max_pages);
            self.saving.pages.drain(..extra);
            self.extras.keep_tag(self.saving.max_pages);
        }
    }

    fn remember(&mut self) {
        self.saving.point = Some(Box::new(self.capture()));
        self.plan_lua("savepoint", Purpose::SavePoint, Vec::new());
    }

    pub(crate) fn save_format(&self) -> Format {
        match self.vm.dialect().is_ponscripter() {
            true => Format::PONSCRIPTER,
            false => Format::ORIGINAL,
        }
    }

    fn limits(&self) -> Limits {
        Limits {
            global_border: self.vm.header().global_start.min(MAX_LOCAL) as usize,
            array_elements: self.vm.memory().array_elements().count(),
            ..Limits::default()
        }
    }

    /// The name of a file in the save folder.
    pub(crate) fn save_name(&self, file: &str) -> Vec<u8> {
        [&self.saving.folder, file.as_bytes()].concat()
    }

    fn slot_name(&self, number: i32) -> Vec<u8> {
        self.save_name(&format!("save{number}.dat"))
    }

    /// When a slot was saved, or `None` if it is empty.
    pub fn saved_at(&mut self, number: i32) -> Option<crate::SaveTime> {
        let name = self.slot_name(number);
        self.files.storage.saved_at(&name)
    }

    /// The text that `savegame2` gave to a slot.
    fn saved_title(&mut self, number: i32) -> Option<Vec<u8>> {
        let data = self.files.storage.read(&self.slot_name(number))?;
        Slot::read(&data, &self.limits()).ok()?.2
    }

    pub(crate) fn write_file(&mut self, name: &[u8], data: &[u8]) -> bool {
        let result = self.files.write(name, data);
        if let Err(e) = &result {
            let name = self.decode(name);
            self.requests
                .push(Request::Warning(format!("cannot write {name}: {e}")));
        }
        result.is_ok()
    }

    /// Saves the present state if a script or the player asks for it on an empty page.
    pub(crate) fn save_now(&mut self, number: i32, title: Option<&[u8]>) -> bool {
        if self.saving.enabled {
            self.remember_page();
        }
        self.save_game(number, title)
    }

    /// Saves the game in a slot. Returns whether that worked.
    pub fn save_game(&mut self, number: i32, title: Option<&[u8]>) -> bool {
        if self.saving.point.is_none() {
            self.remember();
        }
        let Some(slot) = &self.saving.point else {
            return false;
        };
        let data = slot.write(self.save_format(), title);
        let name = self.slot_name(number);
        self.plan_lua("save", Purpose::Save, vec![Value::Number(number.into())]);
        self.save_globals();
        self.write_file(&name, &data)
    }

    /// Loads a slot. Returns whether there was a game to load. The present game goes on if not.
    pub fn load_game(&mut self, number: i32) -> Result<bool> {
        let name = self.slot_name(number);
        let Some(data) = self.files.storage.read(&name) else {
            return Ok(false);
        };
        if !self.load_data(&data)? {
            return Ok(false);
        }
        self.plan_lua("load", Purpose::Load, vec![Value::Number(number.into())]);
        if let Some(label) = self.saving.load_routine.clone() {
            self.vm.gosub(&label)?;
        }
        Ok(true)
    }

    /// Goes on from the contents of a save file. Returns whether they could be read.
    pub(crate) fn load_data(&mut self, data: &[u8]) -> Result<bool> {
        let (slot, format) = match Slot::read(data, &self.limits()) {
            Ok((slot, format, _)) => (slot, format),
            Err(e) => {
                self.requests
                    .push(Request::Warning(format!("cannot load this game: {e}")));
                return Ok(false);
            }
        };
        self.apply(slot, format)?;
        self.lua.forget_interrupted();
        Ok(true)
    }

    fn globals_name(&self) -> Vec<u8> {
        self.save_name(match self.vm.dialect().is_ponscripter() {
            true => "global.sav",
            false => "gloval.sav",
        })
    }

    fn load_globals(&mut self) -> Result<()> {
        if !self.saving.keeps_globals {
            return Ok(());
        }
        let names = [self.save_name("gloval.sav"), self.save_name("global.sav")];
        let data = names.iter().find_map(|name| self.files.storage.read(name));
        let Some(Ok(variables)) = data.map(|data| read_globals(&data)) else {
            return Ok(());
        };
        let start = self.global_start();
        let memory = self.vm.memory_mut();
        for (n, (number, text)) in (start..).zip(variables) {
            memory.set_int(n, number);
            memory.set_str(n, text)?;
        }
        Ok(())
    }

    fn global_start(&self) -> i32 {
        i32::try_from(self.vm.header().global_start).unwrap_or(i32::MAX)
    }

    fn load_logs(&mut self) {
        let folder = self.saving.folder.clone();
        let storage = &mut self.files.storage;
        let mut read = |file: &str| {
            let data = storage.read(&[&folder, file.as_bytes()].concat());
            let names = data.and_then(|data| nscript_saves::read_log(&data).ok());
            names.unwrap_or_default()
        };
        let mut files = Vec::new();
        let mut labels = Vec::new();
        if self.saving.keeps_file_log {
            files = read(nscript_saves::FILE_LOG_FILE);
        }
        if self.saving.keeps_label_log {
            labels = read(nscript_saves::LABEL_LOG_FILE);
        }
        let memory = self.vm.memory_mut();
        files.iter().for_each(|name| memory.log_file(name));
        labels.iter().for_each(|name| memory.log_label(name));
    }

    /// Writes what is kept from game to game. The application calls this before it closes.
    pub fn save_globals(&mut self) {
        let mut files = Vec::new();
        let memory = self.vm.memory();
        if self.saving.keeps_globals {
            let variables = self.global_start()..VARIABLES;
            let variables: Vec<_> = variables
                .map(|n| (memory.int(n), memory.str(n).to_vec()))
                .collect();
            files.push((self.globals_name(), write_globals(&variables)));
        }
        if self.saving.keeps_file_log {
            let names: Vec<_> = memory.logged_files().collect();
            let name = self.save_name(nscript_saves::FILE_LOG_FILE);
            files.push((name, nscript_saves::write_log(&names)));
        }
        if self.saving.keeps_label_log {
            let names: Vec<_> = memory.logged_labels().collect();
            let name = self.save_name(nscript_saves::LABEL_LOG_FILE);
            files.push((name, nscript_saves::write_log(&names)));
        }
        for (name, data) in files {
            self.write_file(&name, &data);
        }
        self.save_read_log();
    }

    /// The present state as a save.
    fn capture(&self) -> Slot {
        let is_ponscripter = self.vm.dialect().is_ponscripter();
        let limits = self.limits();
        let mut slot = Slot::new(&limits, self.save_format());
        let names = &self.saving.names;

        let style = self.text.style();
        slot.bold = style.bold.into();
        slot.shadow = style.shadow.is_some().into();
        slot.rmode = self.menu_enabled.into();
        slot.text_color = rgb_of(style.color).map(i32::from);
        slot.cursors = self.text_settings.save_cursors();
        slot.window_effect = self.window_effect.number;
        slot.window_effect_duration = self.window_effect.duration;
        slot.window_effect_image = self.window_effect.mask.clone().unwrap_or_default();
        (slot.text_x, slot.text_y) = (style.x, style.y);
        let pitch = [0, 1].map(|i| style.size[i].saturating_add(style.space[i]));
        slot.text_area = match style.extent {
            Extent::Cells(columns, rows) if is_ponscripter => [
                columns.saturating_mul(pitch[0]),
                rows.saturating_mul(pitch[1]),
            ],
            Extent::Cells(columns, rows) => [columns, rows],
            Extent::Pixels(width, height) => [width, height],
        };
        slot.font_size = style.size;
        slot.pitch = if is_ponscripter { style.space } else { pitch };
        slot.text_speed_wait = self.text.delay().map_or(-1, |delay| delay as i32);
        match &self.window {
            Some(Window::Shade { area, color }) => {
                slot.window_color = *color;
                slot.window_rect = corners(*area);
            }
            Some(Window::Image(sprite)) => {
                slot.window_alpha = 0xff;
                slot.window_color = [0xff; 3];
                slot.window_image = names.window.clone();
                slot.window_rect = corners(area_of(sprite));
            }
            None => slot.window_alpha = 0xff,
        }

        slot.background = match names.background.is_empty() {
            true => b"black".to_vec(),
            false => names.background.clone(),
        };
        for (i, portrait) in self.portraits.iter().enumerate() {
            if let Some(sprite) = portrait {
                slot.portraits[i] = Portrait {
                    image: names.portraits[i].clone(),
                    x: sprite.x,
                    y: sprite.y,
                };
            }
        }
        slot.unknown.after_font_style = plain_page(self.text.page()).len() as i32;
        // Ponscripter sets a second bit for a sprite that is enabled.
        let visible = |sprite: &Sprite| i32::from(sprite.visible) | i32::from(is_ponscripter) << 1;
        let alpha = |sprite: &Sprite| match sprite.opacity {
            255 => -1,
            opacity => opacity.into(),
        };
        for (number, sprite) in &self.scene.sprites {
            let saved = slot.sprites.get_mut(*number as usize);
            if let (Some(saved), Some(image)) = (saved, names.sprites.get(number)) {
                *saved = nscript_saves::Sprite {
                    image: image.clone(),
                    x: sprite.x,
                    y: sprite.y,
                    visible: visible(sprite),
                    cell: sprite.cell() as i32,
                    alpha: alpha(sprite),
                };
            }
        }
        for (number, _, is_visible) in self.layer_sprites() {
            let saved = slot.sprites.get_mut(number as usize);
            if let (Some(saved), Some(image)) = (saved, names.sprites.get(&number)) {
                *saved = nscript_saves::Sprite {
                    image: image.clone(),
                    visible: i32::from(is_visible) | i32::from(is_ponscripter) << 1,
                    alpha: -1,
                    ..nscript_saves::Sprite::default()
                };
            }
        }
        for (number, sprite) in &self.scene.extended_sprites {
            let saved = slot.sprites_ex.get_mut(*number as usize);
            let image = names.extended_sprites.get(number);
            if let (Some(saved), Some(image), Some(affine)) = (saved, image, sprite.affine) {
                *saved = SpriteEx {
                    image: image.clone(),
                    x: sprite.x,
                    y: sprite.y,
                    scale: [affine.scale_x, affine.scale_y],
                    rotation: affine.rotation,
                    visible: visible(sprite),
                    alpha: sprite.opacity.into(),
                    blend: match affine.blend {
                        BlendMode::Normal => 0,
                        BlendMode::Add => 1,
                        BlendMode::Subtract => 2,
                    },
                };
            }
        }

        let memory = self.vm.memory();
        for (n, variable) in (0..).zip(&mut slot.variables) {
            *variable = (memory.int(n), memory.str(n).to_vec());
        }
        slot.arrays = memory.array_elements().collect();
        slot.call_stack = self.vm.saved_frames().into_iter().map(save_frame).collect();
        let place = self.vm.place();
        slot.line = place.line as u32;
        slot.command = place.command as u32;

        if let Some(color) = self.scene.monochrome {
            slot.monochrome = 1;
            slot.monochrome_color = color.map(i32::from);
        }
        slot.negative = match self.scene.negative {
            None => 0,
            Some(Negative::BeforeMonochrome) => 1,
            Some(Negative::AfterMonochrome) => 2,
        };

        let sounds = &self.sounds;
        slot.midi = sounds.midi.file.clone();
        slot.midi_loop = sounds.midi.looped.into();
        slot.wave = sounds.wave.file.clone();
        slot.wave_loop = sounds.wave.looped.into();
        slot.cd_track = sounds.cd.unwrap_or(-1);
        slot.cd_loop = sounds.cd_looped.into();
        slot.music_loop = sounds.music.looped.into();
        slot.mp3_save = sounds.keeps_music.into();
        if sounds.keeps_music {
            slot.music = sounds.music.file.clone();
        }
        slot.loop_bgm = sounds.loop_bgm.clone();

        slot.erase_window = (self.window_hiding != 0).into();
        slot.erase_window_hide = (self.window_hiding == 2).into();
        for (number, bar) in &self.saving.bars {
            slot.bars[*number as usize] = *bar;
        }
        for (place, number) in &self.saving.numbers {
            slot.numbers[*place as usize] = *number;
        }
        slot.button_image = names.buttons.clone();
        if let Some(size) = self.text.rules().ruby {
            slot.ruby_on = 1;
            slot.ruby_size = size.unwrap_or([-1; 2]);
            slot.ruby_font = self.saving.ruby_font.clone();
        }
        slot.human_pos = self.portrait_x;
        slot.underline = self.underline;
        slot.text_pages = self.saving.pages.iter().map(|p| plain_page(p)).collect();
        if !is_ponscripter {
            slot.page_tags = vec![Vec::new(); slot.text_pages.len()];
        }
        slot
    }

    /// Goes on from a save.
    fn apply(&mut self, slot: Slot, format: Format) -> Result<()> {
        let place = Place {
            line: slot.line as usize,
            command: slot.command as usize,
        };
        let frames: Vec<_> = slot.call_stack.iter().copied().map(load_frame).collect();
        // This fails if the save is from another script, so nothing has changed yet.
        self.vm.restore(place, &frames)?;
        self.clear_state();

        let memory = self.vm.memory_mut();
        for (n, (number, text)) in (0..).zip(slot.variables) {
            memory.set_int(n, number);
            memory.set_str(n, text)?;
        }
        memory.set_array_elements(&slot.arrays);

        let is_ponscripter = matches!(format, Format::Ponscripter { .. });
        self.menu_enabled = slot.rmode == 1;
        self.window_effect = Effect {
            number: slot.window_effect,
            duration: slot.window_effect_duration,
            mask: Some(slot.window_effect_image).filter(|name| !name.is_empty()),
        };
        let [width, height] = slot.text_area;
        let style = Style {
            x: slot.text_x,
            y: slot.text_y,
            extent: match is_ponscripter {
                true => Extent::Pixels(width, height),
                false => Extent::Cells(width, height),
            },
            size: match is_ponscripter {
                true => [slot.font_size[0]; 2],
                false => slot.font_size,
            },
            space: match is_ponscripter {
                true => slot.pitch,
                false => [0, 1].map(|i| slot.pitch[i].saturating_sub(slot.font_size[i])),
            },
            color: hex(slot.text_color.map(|c| c as u8)),
            bold: slot.bold == 1,
            shadow: (slot.shadow == 1).then_some(self.text_settings.shade_distance),
        };
        self.text
            .set_style(style, u32::try_from(slot.text_speed_wait).ok());
        self.text.rules_mut().ruby = (slot.ruby_on == 1).then(|| {
            let size = slot.ruby_size;
            (size[0] > 0 && size[1] > 0).then_some(size)
        });
        self.text.clear();
        self.text_settings.load_cursors(slot.cursors);

        let [left, top, right, bottom] = slot.window_rect;
        if slot.window_alpha == 0 {
            let width = right.saturating_sub(left).saturating_add(1);
            let height = bottom.saturating_sub(top).saturating_add(1);
            self.window = Some(Window::Shade {
                area: Rect::new(left, top, width, height),
                color: slot.window_color,
            });
        } else {
            self.set_window_image(&slot.window_image, Some((left, top)));
        }

        self.set_background(&slot.background);
        for (i, portrait) in slot.portraits.iter().enumerate() {
            self.portraits[i] = self.load_image_string(&portrait.image).map(|mut sprite| {
                (sprite.x, sprite.y) = (portrait.x, portrait.y);
                sprite
            });
            self.saving.names.portraits[i] = portrait.image.clone();
        }
        self.update_portraits();
        for (number, saved) in (0..).zip(slot.sprites) {
            if self.load_layer_sprite(number, &saved.image, saved.visible & 1 != 0) {
                self.saving.names.sprites.insert(number, saved.image);
            } else if let Some(mut sprite) = self.load_image_string(&saved.image) {
                (sprite.x, sprite.y) = (saved.x, saved.y);
                sprite.visible = saved.visible & 1 != 0;
                sprite.opacity = load_alpha(saved.alpha);
                sprite.set_cell(saved.cell);
                self.scene.sprites.insert(number, sprite);
                self.saving.names.sprites.insert(number, saved.image);
            }
        }
        for (number, saved) in (0..).zip(slot.sprites_ex) {
            if let Some(mut sprite) = self.load_image_string(&saved.image) {
                (sprite.x, sprite.y) = (saved.x, saved.y);
                sprite.visible = saved.visible & 1 != 0;
                sprite.opacity = load_alpha(saved.alpha);
                sprite.affine = Some(Affine {
                    scale_x: saved.scale[0],
                    scale_y: saved.scale[1],
                    rotation: saved.rotation,
                    blend: match saved.blend {
                        1 => BlendMode::Add,
                        2 => BlendMode::Subtract,
                        _ => BlendMode::Normal,
                    },
                });
                self.scene.extended_sprites.insert(number, sprite);
                let names = &mut self.saving.names.extended_sprites;
                names.insert(number, saved.image);
            }
        }
        self.set_button_image(&slot.button_image);

        let color = slot.monochrome_color.map(|c| c as u8);
        self.scene.monochrome = (slot.monochrome == 1).then_some(color);
        self.scene.negative = negative(slot.negative);
        self.window_hiding = match slot.erase_window_hide {
            1 => 2,
            _ => slot.erase_window,
        };
        // Unused ones have a value of 0 and stand at -1.
        for (i, bar) in (0..).zip(slot.bars) {
            if bar.value != 0 || bar.x != -1 {
                self.set_bar(i, bar);
            }
        }
        for (i, number) in (0..).zip(slot.numbers) {
            if number.value != 0 || number.x != -1 {
                self.set_number(i, number);
            }
        }
        if format.version() >= 207 {
            self.underline = slot.underline;
        }

        self.sounds = Sounds {
            midi: Track {
                file: slot.midi,
                looped: slot.midi_loop == 1,
            },
            wave: Track {
                file: slot.wave,
                looped: slot.wave_loop == 1,
            },
            cd: (slot.cd_track >= 0).then_some(slot.cd_track),
            cd_looped: slot.cd_loop == 1,
            music: Track {
                file: slot.music,
                looped: slot.music_loop == 1,
            },
            keeps_music: slot.mp3_save == 1,
            loop_bgm: slot.loop_bgm,
            ..Sounds::default()
        };
        self.requests.extend(self.sounds.start_requests());

        self.saving.pages = slot.text_pages;
        self.saving.page_is_new = true;
        self.saving.enabled = !self.saving.manual;
        self.text_shown = true;
        self.wait = Wait::Nothing;
        self.redraw_all();
        Ok(())
    }

    pub(crate) fn set_background(&mut self, name: &[u8]) {
        self.scene.background = images::load_background(name, &mut self.vm, &mut self.files);
        self.saving.names.background = name.to_vec();
    }

    pub(crate) fn set_button_image(&mut self, name: &[u8]) {
        let image = images::load_image(name, &mut self.vm, &mut self.files);
        self.button_image = image.map(|i| i.surface);
        self.saving.names.buttons = name.to_vec();
    }
}

/// The text of a page without its colours (`0x0b`, then `#RRGGBB`), which only this engine
/// writes down.
pub(crate) fn plain_page(page: &[u8]) -> Vec<u8> {
    let mut parts = page.split(|&b| b == 0x0b);
    let mut plain = parts.next().unwrap_or_default().to_vec();
    parts.for_each(|part| plain.extend_from_slice(part.get(7..).unwrap_or_default()));
    plain
}

/// The `nega` command's number.
pub(crate) fn negative(number: i32) -> Option<Negative> {
    match number {
        1 => Some(Negative::BeforeMonochrome),
        2 => Some(Negative::AfterMonochrome),
        _ => None,
    }
}

fn load_alpha(alpha: i32) -> u8 {
    match alpha {
        -1 => 255,
        alpha => alpha.clamp(0, 255) as u8,
    }
}

/// Left, top, right and bottom, all of them inside the area.
fn corners(area: Rect) -> [i32; 4] {
    let last = |start: i32, size: i32| start.saturating_add(size).saturating_sub(1);
    [area.x, area.y, last(area.x, area.w), last(area.y, area.h)]
}

fn save_frame(frame: SavedFrame) -> Frame {
    let int = |offset| i32::try_from(offset).unwrap_or(i32::MAX);
    match frame {
        SavedFrame::Call { offset } => Frame::Call {
            offset: int(offset),
        },
        SavedFrame::Loop {
            variable,
            to,
            step,
            offset,
        } => Frame::For {
            variable,
            limit: to,
            step,
            offset: int(offset),
        },
    }
}

fn load_frame(frame: Frame) -> SavedFrame {
    let offset = |offset: i32| usize::try_from(offset).unwrap_or(usize::MAX);
    match frame {
        Frame::Call { offset: next } | Frame::TextGosub { offset: next, .. } => SavedFrame::Call {
            offset: offset(next),
        },
        Frame::For {
            variable,
            limit,
            step,
            offset: body,
        } => SavedFrame::Loop {
            variable,
            to: limit,
            step,
            offset: offset(body),
        },
    }
}

/// Makes a picture smaller by averaging. Each new pixel is the mean of the old ones under it.
fn shrink(picture: &Surface, width: u32, height: u32) -> Surface {
    let mut small = Surface::new(width, height, 0);
    let (old_width, old_height) = (picture.width(), picture.height());
    if old_width == 0 || old_height == 0 {
        return small;
    }
    // The old pixels from `start` to `end` belong to the new pixel `i`.
    let range = |i: u32, old: u32, new: u32| {
        let start = (u64::from(i) * u64::from(old) / u64::from(new)) as u32;
        let end = (u64::from(i + 1) * u64::from(old)).div_ceil(u64::from(new)) as u32;
        start..end.max(start + 1).min(old)
    };
    let pixels = small.pixels_mut().chunks_exact_mut(width as usize);
    for (y, row) in (0..).zip(pixels) {
        for (x, pixel) in (0..).zip(row) {
            let mut sum = [0u32; 3];
            let mut count = 0;
            for old_y in range(y, old_height, height) {
                for old_x in range(x, old_width, width) {
                    let old = rgb_of(picture.pixel(old_x, old_y));
                    (0..3).for_each(|i| sum[i] += u32::from(old[i]));
                    count += 1;
                }
            }
            *pixel = 0xff00_0000 | hex(sum.map(|s| (s / count) as u8));
        }
    }
    small
}

/// A picture as a BMP file with 24 bits for each pixel.
fn bitmap(picture: &Surface) -> Vec<u8> {
    const HEADER: usize = 54;
    let (width, height) = (picture.width() as usize, picture.height() as usize);
    let row = (width * 3).next_multiple_of(4);
    let size = HEADER + row * height;
    let mut data = Vec::with_capacity(size);
    data.extend_from_slice(b"BM");
    for value in [
        size as u32,
        0,
        HEADER as u32,
        40,
        width as u32,
        height as u32,
    ] {
        data.extend_from_slice(&value.to_le_bytes());
    }
    data.extend_from_slice(&[1, 0, 24, 0]);
    data.resize(HEADER, 0);
    // The last row comes first.
    for line in picture.pixels().chunks_exact(width.max(1)).rev() {
        let end = data.len() + row;
        for pixel in line {
            data.extend_from_slice(&pixel.to_le_bytes()[..3]);
        }
        data.resize(end, 0);
    }
    data
}

/// The name that a save keeps for `bg`.
pub(crate) fn background_name(arg: Option<&ArgValue>) -> Vec<u8> {
    match arg {
        Some(ArgValue::Color([r, g, b])) => format!("#{r:02x}{g:02x}{b:02x}").into_bytes(),
        Some(ArgValue::Str(name)) => name.value.clone(),
        Some(ArgValue::Name(name) | ArgValue::Label(name)) => name.clone(),
        _ => Vec::new(),
    }
}
