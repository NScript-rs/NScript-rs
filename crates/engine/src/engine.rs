// SPDX-License-Identifier: GPL-2.0-or-later

//! The main loop: when things happen, and what a click means.

use std::collections::BTreeSet;

use nscript_lua::Value;
use nscript_render::{PluginEffect, Rect, Scene, Sprite, Surface, Transparency, Window, rgb};
use nscript_script::{ArgValue, VarRef};
use nscript_text::{Font, TextWindow};
use nscript_vm::{Error, Event, Result, Vm};

use crate::{
    Assets, Input, Key, Storage,
    buttons::{Buttons, Control, Look, parse_control},
    csv::Csv,
    drawing::{Drawing, Roll},
    effect::{Effect, Effects, Running},
    extras::Extras,
    images,
    lua::{LuaSide, Purpose},
    menu::{Menu, MenuSettings, Page},
    movie::Playing,
    saving::Saving,
    skip::Skips,
    sounds::Sounds,
    storage::Files,
    text,
    text::{TextCall, TextSettings},
};

/// Something for the application to do.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Request {
    /// A command for music, sound effects or voices, with its arguments.
    Sound {
        command: &'static str,
        args: Vec<ArgValue>,
    },
    /// Play a sound effect on a channel, from a button.
    ButtonSound { channel: i32, file: Vec<u8> },
    /// Put the pointer at this place of the game.
    MoveCursor { x: i32, y: i32 },
    /// Cover the whole screen, or go back to a window.
    Fullscreen(bool),
    /// Play the sound of a movie, in the place of music. The movie starts now.
    MovieSound { file: Vec<u8>, is_loop: bool },
    /// The movie is over, so its sound stops.
    MovieEnd,
    /// The window title, in the encoding of the script.
    Title(Vec<u8>),
    /// Something went wrong that the player should know, such as a save that was not written.
    Warning(String),
}

/// What the game is waiting for.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Waiting {
    /// Only for time to pass.
    Time,
    /// A click anywhere, or for some waits also time.
    Click,
    /// One of these buttons or choices, with its number and place. Not every script gives the
    /// player a button at all.
    Button(Vec<(i32, Rect)>),
    /// The game is over.
    Ended,
}

pub(crate) enum Wait {
    Nothing,
    Effect(Box<Running>),
    /// Until a time, if there is one, or a click if `click_ends` is set. `result` is set for
    /// `lrclick`, which stores the button for `getret`.
    Pause {
        until: Option<u64>,
        click_ends: bool,
        result: bool,
    },
    /// A click in the middle of text.
    TextClick {
        new_page: bool,
        until: Option<u64>,
    },
    /// Until the next character appears.
    Character {
        until: u64,
    },
    Button {
        /// `bexec` can have two.
        targets: [Option<VarRef>; 2],
        /// `bexec`: every key ends the wait, and a target can be a string with its name.
        all_keys: bool,
        clears: bool,
        deadline: Option<u64>,
        /// The result if the time runs out.
        late_number: i32,
        any_click: bool,
    },
    Choice,
    Movie(Box<Playing>),
    Roll(Roll),
    /// A page of the menu is open.
    Menu,
    Ended,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ChoiceKind {
    Goto,
    Gosub,
    Number,
}

/// The choices of the last `select` or `csel`.
#[derive(Clone, Debug)]
pub(crate) struct Choices {
    pub kind: ChoiceKind,
    pub items: Vec<(Vec<u8>, Vec<u8>)>,
    pub target: Option<VarRef>,
}

/// The wait that a `textgosub` routine was called for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum TextWait {
    #[default]
    None,
    Click,
    ClickAtLineEnd,
    NewPage,
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Pointer {
    pub x: i32,
    pub y: i32,
}

/// A running game.
pub struct Engine {
    pub(crate) vm: Vm,
    pub(crate) files: Files,
    pub(crate) saving: Saving,
    pub(crate) extras: Extras,
    pub(crate) drawing: Drawing,
    pub(crate) skips: Skips,
    pub(crate) sounds: Sounds,
    /// `rmode`: whether a right click opens the menu.
    pub(crate) menu_enabled: bool,
    pub(crate) menu_settings: MenuSettings,
    pub(crate) menu: Option<Menu>,
    pub(crate) scene: Scene,
    /// What the player sees. It follows the scene only where a command says so.
    pub(crate) screen: Surface,
    pub(crate) now: u64,
    pub(crate) wait: Wait,
    /// An event that must wait until the text window has faded.
    pub(crate) postponed: Option<Event>,
    /// An error from input, for the next update to return.
    pub(crate) failure: Option<Error>,
    pub(crate) requests: Vec<Request>,
    pub(crate) ignored: BTreeSet<Vec<u8>>,

    pub(crate) transparency: Transparency,
    pub(crate) effects: Effects,
    pub(crate) window_effect: Effect,
    pub(crate) effect_blank: i32,
    pub(crate) effect_cut: bool,
    /// `effectskip`: a click ends an effect.
    pub(crate) effect_skip: bool,
    pub(crate) underline: i32,
    /// Left, centre and right.
    pub(crate) portraits: [Option<Sprite>; 3],
    pub(crate) portrait_x: [i32; 3],
    /// Indexes of `portraits` from front to back.
    pub(crate) portrait_order: Vec<usize>,

    pub(crate) text: TextWindow,
    pub(crate) text_settings: TextSettings,
    pub(crate) window: Option<Window>,
    /// The text window is on the screen.
    pub(crate) text_shown: bool,
    /// `erasetextwindow`: whether the window goes away for picture commands.
    pub(crate) window_hiding: i32,
    /// `btnnowindowerase`: it stays for buttons.
    pub(crate) keeps_text_for_buttons: bool,
    pub(crate) text_routine: Option<Vec<u8>>,
    pub(crate) tag_routine: Option<Vec<u8>>,
    pub(crate) text_wait: TextWait,
    /// Text is only partly shown.
    pub(crate) in_text: bool,
    pub(crate) text_calls: Vec<TextCall>,

    pub(crate) buttons: Buttons,
    pub(crate) csv: Csv,
    pub(crate) button_image: Option<Surface>,
    pub(crate) button_time: Option<i32>,
    pub(crate) button_wait_start: u64,
    pub(crate) button_wait_time: i32,
    pub(crate) uses_wheel: bool,
    pub(crate) uses_escape: bool,
    pub(crate) uses_cursor: bool,
    pub(crate) choices: Option<Choices>,

    pub(crate) timer: u64,
    pub(crate) pointer: Pointer,
    pub(crate) result: i32,
    pub(crate) skipping: bool,
    pub(crate) control_held: bool,
    draws: bool,
    /// Where in the script text was shown. Only kept while the engine does not draw.
    shown_texts: Vec<usize>,
    random: u32,
    pub(crate) lua: LuaSide,
}

/// Most commands and characters that one update carries out.
const MAX_STEPS: usize = 100_000;

impl Engine {
    /// `vm` must not have run yet. Saves stay in memory until [`Engine::set_storage`] says
    /// where they go.
    pub fn new(vm: Vm, assets: Box<dyn Assets>, font: Font) -> Self {
        let (width, height) = (vm.header().width, vm.header().height);
        Self {
            scene: Scene::new(width, height),
            screen: Surface::new(width, height, rgb(0, 0, 0)),
            text: text::new_window(&vm, font),
            menu_settings: MenuSettings::new(&vm),
            text_settings: TextSettings::new(&vm),
            vm,
            files: Files::new(assets),
            saving: Saving::default(),
            extras: Extras::default(),
            drawing: Drawing::default(),
            skips: Skips::default(),
            sounds: Sounds::default(),
            menu_enabled: true,
            menu: None,
            now: 0,
            wait: Wait::Nothing,
            postponed: None,
            failure: None,
            requests: Vec::new(),
            ignored: BTreeSet::new(),
            transparency: Transparency::TopLeft,
            effects: Effects::default(),
            window_effect: Effect {
                number: 1,
                ..Effect::default()
            },
            effect_blank: 10,
            effect_cut: false,
            effect_skip: true,
            underline: height as i32,
            portraits: [const { None }; 3],
            portrait_x: [1, 2, 3].map(|n| width as i32 * n / 4),
            portrait_order: vec![2, 1, 0],
            window: Some(Window::Shade {
                // A pixel more than the screen, as in NScripter.
                area: Rect::new(0, 0, width as i32 + 1, height as i32 + 1),
                color: [0x99; 3],
            }),
            text_shown: false,
            window_hiding: 1,
            keeps_text_for_buttons: false,
            text_routine: None,
            tag_routine: None,
            text_wait: TextWait::None,
            in_text: false,
            text_calls: Vec::new(),
            buttons: Buttons::default(),
            csv: Csv::default(),
            button_image: None,
            button_time: None,
            button_wait_start: 0,
            button_wait_time: 0,
            uses_wheel: false,
            uses_escape: false,
            uses_cursor: false,
            choices: None,
            timer: 0,
            pointer: Pointer { x: -1, y: -1 },
            result: 0,
            skipping: false,
            control_held: false,
            draws: true,
            shown_texts: Vec::new(),
            random: 0x2545_f491,
            lua: LuaSide::default(),
        }
    }

    /// Sets where the game keeps the files that it writes, before it runs.
    pub fn set_storage(&mut self, storage: Box<dyn Storage>) {
        self.files.storage = storage;
    }

    /// Whether [`Self::screen`] follows the game. Without it a game runs much faster and its
    /// effects take no time, for tools that only test scripts.
    pub fn set_drawing(&mut self, draws: bool) {
        self.draws = draws;
        self.redraw_all();
    }

    /// The byte positions in the script of all text since the last call, while drawing is off.
    pub fn take_texts(&mut self) -> Vec<usize> {
        std::mem::take(&mut self.shown_texts)
    }

    /// The picture to show.
    pub fn screen(&self) -> &Surface {
        &self.screen
    }

    /// Tells the engine that the sound on a channel of `dwave` is over.
    pub fn sound_ended(&mut self, channel: i32) {
        self.sounds.channels.remove(&channel);
    }

    pub fn vm(&self) -> &Vm {
        &self.vm
    }

    /// What the application must do, in order.
    pub fn take_requests(&mut self) -> Vec<Request> {
        std::mem::take(&mut self.requests)
    }

    /// Names of the commands that the game used and that this crate does not carry out.
    pub fn ignored_commands(&self) -> impl Iterator<Item = &[u8]> {
        self.ignored.iter().map(Vec::as_slice)
    }

    pub fn waiting(&self) -> Waiting {
        match &self.wait {
            Wait::Ended => Waiting::Ended,
            Wait::Nothing
            | Wait::Effect(_)
            | Wait::Character { .. }
            | Wait::Pause {
                click_ends: false, ..
            } => Waiting::Time,
            Wait::Movie(playing) if !playing.click_ends => Waiting::Time,
            Wait::Roll(_) => Waiting::Time,
            Wait::Pause { .. } | Wait::TextClick { .. } | Wait::Movie(_) => Waiting::Click,
            Wait::Menu if self.buttons.list.is_empty() => Waiting::Click,
            Wait::Button { .. } | Wait::Choice | Wait::Menu => Waiting::Button(
                self.buttons
                    .list
                    .iter()
                    .map(|b| (b.number, b.area))
                    .collect(),
            ),
        }
    }

    /// When [`Engine::update`] next has something to do, if the player does nothing.
    pub fn next_change(&self) -> Option<u64> {
        let end = match &self.wait {
            Wait::Ended => return None,
            // Effects are drawn as often as the application likes.
            Wait::Nothing | Wait::Effect(_) => return Some(self.now),
            Wait::Pause { until, .. } | Wait::TextClick { until, .. } => *until,
            Wait::Character { until } => Some(*until),
            Wait::Movie(playing) => return Some(playing.next),
            Wait::Roll(roll) => return Some(roll.next),
            Wait::Button { deadline, .. } => *deadline,
            Wait::Choice | Wait::Menu => None,
        };
        let sprites = self.scene.sprites.values();
        let sprites = sprites
            .chain(&self.scene.portraits)
            .chain(&self.scene.overlays);
        let changes = sprites.filter_map(Sprite::next_change);
        changes
            .chain(end)
            .chain(self.next_layer_change())
            .chain(self.next_lua_animation())
            .min()
    }

    /// Runs the game up to `now`, in milliseconds from any starting point. The time must not
    /// go back.
    ///
    /// A script error is returned once, and the next call goes on after the command that
    /// failed. Returns early if the script runs for long without waiting.
    pub fn update(&mut self, now: u64) -> Result<()> {
        self.now = now;
        if let Some(error) = self.failure.take() {
            return Err(error);
        }
        self.advance_animations();
        self.animate_with_lua();
        let result = self.run();
        self.show_new_text();
        result
    }

    fn run(&mut self) -> Result<()> {
        for _ in 0..MAX_STEPS {
            self.start_lua_call()?;
            self.advance_wait();
            if !matches!(self.wait, Wait::Nothing) {
                return Ok(());
            }
            if self.postponed.is_none() && self.in_text {
                self.advance_text()?;
                continue;
            }
            if self.postponed.is_none() && self.is_in_lua() {
                if !self.advance_lua()? {
                    return Ok(());
                }
                continue;
            }
            if self
                .text_calls
                .last()
                .is_some_and(|c| c.depth >= self.vm.depth())
            {
                if let Some(call) = self.text_calls.pop() {
                    self.end_text_call(call);
                }
                continue;
            }
            let event = match self.postponed.take() {
                Some(event) => event,
                None => match self.text_calls.last() {
                    Some(call) => self.vm.run_subroutine(call.depth)?,
                    None => self.vm.run()?,
                },
            };
            if event == Event::Busy {
                return Ok(());
            }
            self.handle(event)?;
        }
        Ok(())
    }

    pub(crate) fn handle(&mut self, event: Event) -> Result<()> {
        self.show_new_text();
        match event {
            Event::Text { .. } if self.hides_text() => return Ok(()),
            Event::Newline if self.hides_line_end() => return Ok(()),
            _ => {}
        }
        let starts_game =
            matches!(&event, Event::Command { name, .. } if matches!(*name, "game" | "reset"));
        if !starts_game {
            self.begin_line_for_lua();
        }
        let begins_page = match &event {
            Event::Text { .. } => true,
            Event::Command { name, .. } => crate::commands::shows_text(name),
            _ => false,
        };
        if begins_page {
            self.begin_page();
        }
        let shown_by_lua = self.vm.calls_lua("text") || self.vm.calls_lua("text0");
        match event {
            Event::Command { name, args } => {
                if name == "print" && self.has_nothing_to_print() {
                    return Ok(());
                }
                if self.text_shown && self.window_goes_for(name) {
                    self.show_window(false);
                    self.postponed = Some(Event::Command { name, args });
                } else if !self.text_shown && crate::commands::shows_text(name) {
                    self.show_window(true);
                    self.postponed = Some(Event::Command { name, args });
                } else {
                    self.command(name, &args)?;
                }
            }
            Event::Text { .. } if !self.text_shown && !shown_by_lua => {
                self.show_window(true);
                self.postponed = Some(event);
            }
            Event::Text { text, .. } if shown_by_lua => {
                let purpose = match self.vm.calls_lua("text0") {
                    true => Purpose::Text0,
                    false => Purpose::Text,
                };
                self.lua.plan(purpose, vec![Value::Str(text)]);
            }
            Event::Text { mut text, mode } => {
                self.extras.page_has_text = true;
                if !self.draws {
                    self.shown_texts.push(self.vm.text_offset());
                }
                self.note_text(&mut text);
                self.feed_text(text, mode);
            }
            Event::Newline => self.text.end_line(),
            // With `pagetag` only a tag at the start of a page counts.
            Event::Pretext(_) if self.extras.tag_for_page && self.extras.page_has_text => {}
            Event::Pretext(tag) => {
                self.extras.set_tag(&tag);
                if self.plan_lua("tag", Purpose::Tag, vec![Value::Str(tag)]) {
                    return Ok(());
                }
                if let Some(label) = self.tag_routine.clone() {
                    self.vm.gosub(&label)?;
                }
            }
            Event::Lua { name, args } => self.plan_lua_command(name, args),
            Event::Unsupported(name) => {
                self.ignored.insert(name);
            }
            Event::End => self.end_game(),
            _ => {}
        }
        Ok(())
    }

    /// Whether the buttons are around a text, and a click beside them goes on.
    pub fn waits_in_text(&self) -> bool {
        let any_click = matches!(self.wait, Wait::Button { any_click, .. } if any_click);
        any_click && !self.menu_is_open()
    }

    /// Skips waits and shortens effects.
    pub fn is_skipping(&self) -> bool {
        self.skipping || self.control_held
    }

    pub(crate) fn pause(&mut self, duration: Option<i32>, click_ends: bool) {
        let until = duration.map(|d| self.now + d.max(0) as u64);
        self.wait = Wait::Pause {
            until,
            click_ends,
            result: false,
        };
    }

    /// Ends the present wait if its time has come.
    fn advance_wait(&mut self) {
        self.advance_movie();
        self.advance_roll();
        match &mut self.wait {
            Wait::Effect(running) => {
                let random = &mut self.random;
                let last = running.draw(&mut self.screen, self.now, || {
                    // xorshift32
                    *random ^= *random << 13;
                    *random ^= *random >> 17;
                    *random ^= *random << 5;
                    *random >> 8
                });
                if last {
                    self.wait = Wait::Nothing;
                    let pauses = !self.is_skipping() && !self.is_in_lua_animation();
                    if self.effect_blank > 0 && pauses {
                        self.pause(Some(self.effect_blank), false);
                    }
                }
            }
            Wait::Pause {
                until: Some(until), ..
            } if *until <= self.now => {
                self.wait = Wait::Nothing;
            }
            Wait::Character { until } if *until <= self.now => self.wait = Wait::Nothing,
            Wait::TextClick {
                new_page,
                until: Some(until),
            } if *until <= self.now => {
                let new_page = *new_page;
                self.wait = Wait::Nothing;
                self.end_text_click(new_page);
            }
            Wait::Button {
                deadline: Some(deadline),
                late_number,
                ..
            } if *deadline <= self.now => {
                let number = *late_number;
                self.extras.set_key(b"TIMEOUT");
                self.press_button(number);
            }
            _ => {}
        }
    }

    fn advance_animations(&mut self) {
        // As in ONScripter, nothing moves while an effect runs.
        if matches!(self.wait, Wait::Effect(_) | Wait::Movie(_) | Wait::Roll(_)) {
            return;
        }
        let now = self.now;
        let sprites = self
            .scene
            .sprites
            .values_mut()
            .chain(&mut self.scene.portraits);
        let changed: Vec<_> = sprites
            .filter_map(|s| s.advance(now).then(|| area_of(s)))
            .collect();
        if self.advance_layers() {
            self.redraw_all();
        } else {
            for area in changed {
                self.redraw(area);
            }
        }
        self.advance_cursor();
    }

    /// Copies part of the scene to the screen.
    pub(crate) fn redraw(&mut self, area: Rect) {
        if !self.draws {
            return;
        }
        self.compose();
        self.scene.draw(&mut self.screen, area);
    }

    pub(crate) fn redraw_all(&mut self) {
        self.redraw(self.screen.rect());
    }

    /// Puts the parts that the engine keeps by itself into the scene.
    fn compose(&mut self) {
        (self.scene.window, self.scene.text) = match self.text_shown {
            true => (self.window.clone(), Some(self.text_sprite())),
            false => (None, None),
        };
        self.scene.overlays.clear();
        if let Some(menu) = &self.menu {
            self.scene.overlays.extend_from_slice(&menu.labels);
        }
        for (i, button) in self.buttons.list.iter().enumerate().rev() {
            let is_over = self.buttons.over == Some(i);
            match &button.look {
                Look::Link { image, .. } if is_over && self.text_shown => {
                    self.scene.overlays.push(image.clone());
                }
                Look::Image(image) if is_over => self.scene.overlays.push(image.clone()),
                Look::Choice(image) => {
                    let mut image = image.clone();
                    image.set_cell(i32::from(is_over));
                    self.scene.overlays.push(image);
                }
                Look::Image(_) | Look::Sprite { .. } | Look::Link { .. } => {}
            }
        }
        let cursor = self.click_cursor();
        self.scene.overlays.extend(cursor);
    }

    pub(crate) fn update_portraits(&mut self) {
        let back_to_front = self.portrait_order.iter().rev();
        let sprites = back_to_front.filter_map(|&i| self.portraits[i].clone());
        self.scene.portraits = sprites.collect();
    }

    /// Whether the text window goes away before this command. With `erasetextwindow 2` it stays
    /// while the portraits change.
    fn window_goes_for(&self, command: &str) -> bool {
        match self.window_hiding {
            0 => false,
            2 if matches!(command, "ld" | "cl") => false,
            _ if self.keeps_text_for_buttons && matches!(command, "btnwait" | "btnwait2") => false,
            _ => crate::commands::hides_text(command),
        }
    }

    /// NScripter leaves out a `print` that would change nothing, so the text window stays.
    fn has_nothing_to_print(&mut self) -> bool {
        if !self.text_shown || self.window_hiding == 0 || self.vm.dialect().is_ponscripter() {
            return false;
        }
        self.compose();
        let mut scene = self.screen.clone();
        self.scene.draw(&mut scene, self.screen.rect());
        scene.pixels() == self.screen.pixels()
    }

    /// Changes the screen to the scene as it is now.
    pub(crate) fn start_effect(&mut self, effect: &Effect) {
        if effect.number == 0 {
            // Nothing is shown until a later command.
            return;
        }
        if !self.draws {
            self.wait = Wait::Nothing;
            return;
        }
        self.compose();
        let mut to = self.screen.clone();
        self.scene.draw(&mut to, self.screen.rect());
        self.start_effect_to(effect, to);
    }

    /// Changes the screen to a picture.
    pub(crate) fn start_effect_to(&mut self, effect: &Effect, to: Surface) {
        if !self.draws {
            self.wait = Wait::Nothing;
            return;
        }
        let (number, duration) = self.shorten(effect);
        let from = self.screen.clone();
        let mask = effect.mask.as_ref().filter(|_| matches!(number, 15 | 18));
        let mask = mask.and_then(|name| {
            let sprite = images::load_image(name, &mut self.vm, &mut self.files)?;
            Some(sprite.surface)
        });
        let plugin = effect.mask.as_ref().filter(|_| number == 99);
        let plugin = plugin.and_then(|p| PluginEffect::parse(p, from.width(), from.height()));
        let running = match plugin {
            Some(plugin) => Running::plugin(plugin, from, to, self.now, duration),
            None => Running::transition(number, mask, from, to, self.now, duration),
        };
        self.wait = Wait::Effect(Box::new(running));
    }

    /// Number and duration of an effect, while the player may be skipping.
    fn shorten(&self, effect: &Effect) -> (i32, u32) {
        let duration = effect.duration.max(0) as u32;
        match self.is_skipping() {
            false => (effect.number, duration),
            true if self.effect_cut => (1, 0),
            true if duration > 100 => (effect.number, duration / 10),
            true => (effect.number, duration.clamp(1, 10)),
        }
    }

    pub(crate) fn show_window(&mut self, shown: bool) {
        self.text_shown = shown;
        let effect = self.window_effect.clone();
        self.start_effect(&effect);
    }

    pub fn input(&mut self, input: Input) {
        self.lua.inputs.note(input);
        if matches!(input, Input::Release(_)) || self.extra_input(input) {
            return;
        }
        if self.text_settings.automatic && !matches!(input, Input::Move { .. } | Input::Skip(false))
        {
            self.stop_automatic();
            return;
        }
        match input {
            Input::Move { x, y } => {
                self.pointer = Pointer { x, y };
                self.update_hover();
            }
            Input::Skip(held) => {
                self.control_held = held;
                if held {
                    self.click(false);
                }
            }
            Input::Click | Input::Press(Key::Enter) => self.click(true),
            Input::Press(Key::Space) => self.click(true),
            Input::RightClick | Input::Press(Key::Escape) => self.right_click(input),
            Input::WheelUp if matches!(self.wait, Wait::Menu) => self.press_menu(-2),
            Input::WheelDown if matches!(self.wait, Wait::Menu) => self.press_menu(-3),
            Input::WheelUp if matches!(self.wait, Wait::TextClick { .. }) => {
                self.open_menu(Page::Log(self.saving.pages.len().wrapping_sub(1)));
            }
            Input::WheelDown => {
                if matches!(self.wait, Wait::TextClick { .. }) {
                    self.click(true);
                }
            }
            Input::Press(Key::S) => self.start_skipping(),
            Input::Press(Key::A) => self.start_automatic(),
            Input::Press(Key::F(10)) => self.open_menu_bar(),
            Input::Press(Key::Up) => self.move_to_button(1),
            Input::Press(Key::Down) => self.move_to_button(-1),
            Input::MouseDown
            | Input::MiddleClick
            | Input::WheelUp
            | Input::Press(_)
            | Input::Release(_) => {}
        }
    }

    pub(crate) fn start_skipping(&mut self) {
        if !matches!(self.wait, Wait::Menu) {
            self.skipping = true;
            self.click(false);
        }
    }

    /// Pages turn by themselves from now on.
    pub(crate) fn start_automatic(&mut self) {
        if matches!(self.wait, Wait::Menu | Wait::Choice) {
            return;
        }
        self.skipping = false;
        self.text_settings.automatic = true;
        self.set_page_time();
    }

    pub(crate) fn stop_automatic(&mut self) {
        self.text_settings.automatic = false;
        self.set_page_time();
    }

    /// Changes how long the present wait in the text lasts.
    fn set_page_time(&mut self) {
        let end = self.text_settings.time_for_page();
        let end = end.map(|time| self.now + time as u64);
        match &mut self.wait {
            Wait::TextClick { until, .. } => *until = end,
            Wait::Button {
                deadline,
                late_number: 0,
                ..
            } => *deadline = end,
            _ => {}
        }
    }

    /// Ends a wait for a click. `real` is not set when the player only starts to skip, which
    /// does not press buttons.
    fn click(&mut self, real: bool) {
        if real {
            self.skipping = false;
            if self.click_trap(false) {
                return;
            }
        }
        match &mut self.wait {
            Wait::Effect(running) if self.effect_skip => running.finish(),
            Wait::Movie(playing) if real && playing.click_ends => self.end_movie(),
            Wait::Pause {
                click_ends: true,
                result,
                ..
            } if real || !*result => {
                if *result {
                    self.result = 1;
                }
                self.wait = Wait::Nothing;
            }
            Wait::Character { .. } if real => self.rush_text(),
            Wait::Character { .. } => self.wait = Wait::Nothing,
            Wait::TextClick { new_page, .. } => {
                let new_page = *new_page;
                self.wait = Wait::Nothing;
                if real {
                    self.click_sound(new_page);
                }
                self.end_text_click(new_page);
            }
            Wait::Menu if real => {
                let over = self.buttons.over.and_then(|i| self.buttons.list.get(i));
                self.press_menu(over.map_or(0, |b| b.number));
            }
            Wait::Button {
                any_click: true, ..
            } if !real => self.press_button(0),
            Wait::Button { .. } if real => {
                let over = self.buttons.over.and_then(|i| self.buttons.list.get(i));
                self.press_button(over.map_or(0, |b| b.number));
            }
            Wait::Choice if real => {
                if let Some(button) = self.buttons.over.and_then(|i| self.buttons.list.get(i)) {
                    self.choose(button.number as usize - 1);
                }
            }
            _ => {}
        }
    }

    fn right_click(&mut self, input: Input) {
        self.skipping = false;
        if self.click_trap(true) {
            return;
        }
        match &self.wait {
            Wait::Pause { result: true, .. } => {
                self.result = 0;
                self.wait = Wait::Nothing;
            }
            Wait::Button { .. } => {
                let escape = self.uses_escape && input == Input::Press(Key::Escape);
                self.press_button(if escape { -10 } else { -1 });
            }
            Wait::TextClick { .. } | Wait::Choice if self.menu_enabled => {
                self.open_right_click_menu();
            }
            Wait::Menu => self.press_menu(-1),
            _ => {}
        }
    }

    /// Ends `btnwait` and similar commands with this result.
    pub(crate) fn press_button(&mut self, number: i32) {
        let Wait::Button {
            targets,
            all_keys,
            clears,
            ..
        } = std::mem::replace(&mut self.wait, Wait::Nothing)
        else {
            return;
        };
        self.extras.end_button_wait();
        let elapsed = self.now - self.button_wait_start;
        self.button_wait_time = i32::try_from(elapsed).unwrap_or(i32::MAX);
        // The interpreter checked the variables when it read the arguments.
        let _ = self.store_button(&targets, number, all_keys);
        if clears && number >= 1 {
            self.buttons.clear();
        }
    }

    fn choose(&mut self, index: usize) {
        let Some(choices) = self.choices.take() else {
            return;
        };
        self.wait = Wait::Nothing;
        self.choice_sound(true);
        self.buttons.clear();
        let label = choices
            .items
            .get(index)
            .map(|(_, label)| label.clone())
            .unwrap_or_default();
        let jumped = match choices.kind {
            ChoiceKind::Goto => self.vm.goto(&label),
            ChoiceKind::Gosub => self.vm.gosub(&label),
            ChoiceKind::Number => match &choices.target {
                Some(target) => self.vm.memory_mut().set_number(target, 0, index as i32),
                None => Ok(()),
            },
        };
        self.failure = jumped.err();
        self.new_page();
    }

    /// Moves the pointer to the next button in the order of the script, or the one before.
    fn move_to_button(&mut self, step: isize) {
        if !self.offers_buttons() || self.buttons.list.is_empty() {
            return;
        }
        let count = self.buttons.list.len();
        let next = match self.buttons.over {
            Some(i) => (i as isize + step).rem_euclid(count as isize) as usize,
            None => count - 1,
        };
        let area = self.buttons.list[next].area;
        self.pointer = Pointer {
            x: area.x + area.w / 2,
            y: area.y + area.h / 2,
        };
        self.update_hover();
    }

    fn offers_buttons(&self) -> bool {
        matches!(self.wait, Wait::Button { .. } | Wait::Choice | Wait::Menu)
    }

    /// Shows the button under the pointer as active.
    pub(crate) fn update_hover(&mut self) {
        if !self.offers_buttons() {
            return;
        }
        let over = self.button_under(self.pointer.x, self.pointer.y);
        if over == self.buttons.over {
            return;
        }
        let before = self
            .buttons
            .over
            .and_then(|i| self.buttons.list.get(i))
            .cloned();
        self.buttons.over = over;
        if over.is_some() {
            self.hover_sound();
        }
        if let Some(button) = before {
            self.show_released(&button.look);
        }
        if let Some(control) = self.buttons.on_leave.clone() {
            self.run_control(&control);
        }
        let after = over.and_then(|i| self.buttons.list.get(i)).cloned();
        if let Some(Look::Sprite {
            sprite, on_enter, ..
        }) = after.as_ref().map(|b| b.look.clone())
        {
            if on_enter.is_none() || !matches!(self.wait, Wait::Button { all_keys: true, .. }) {
                self.show_cell(sprite, 1);
            }
            if let Some(control) = on_enter {
                self.run_control(&control);
            }
        }
        if let Some(Look::Link {
            on_enter: Some(control),
            ..
        }) = after.map(|b| b.look)
        {
            self.run_control(&control);
        }
        self.redraw_all();
    }

    pub(crate) fn show_cell(&mut self, number: u32, cell: i32) {
        if let Some(sprite) = self.scene.sprites.get_mut(&number) {
            sprite.visible = true;
            sprite.set_cell(cell);
        }
    }

    pub(crate) fn run_control(&mut self, control: &[u8]) {
        for step in parse_control(control) {
            match step {
                Control::Hide(first, last) => {
                    for (number, sprite) in &mut self.scene.sprites {
                        if (first..=last).contains(&(*number as i32)) {
                            sprite.visible = false;
                        }
                    }
                }
                Control::Show(sprite, cell) => self.show_cell(sprite as u32, cell),
                Control::Move(sprite, x, y) => {
                    if let Some(sprite) = self.scene.sprites.get_mut(&(sprite as u32)) {
                        (sprite.x, sprite.y, sprite.visible) = (x, y, true);
                    }
                }
                Control::Sound(channel, file) => {
                    self.requests.push(Request::ButtonSound { channel, file });
                }
            }
        }
    }
}

/// The place of a sprite on the screen, without rotation.
pub(crate) fn area_of(sprite: &Sprite) -> Rect {
    Rect::new(
        sprite.x,
        sprite.y,
        sprite.width() as i32,
        sprite.height() as i32,
    )
}
