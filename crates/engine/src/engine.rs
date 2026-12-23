// SPDX-License-Identifier: GPL-2.0-or-later

//! The main loop: when things happen, and what a click means.

use std::collections::BTreeSet;

use nscript_render::{Rect, Scene, Sprite, Surface, Transparency, Window, rgb};
use nscript_script::{ArgValue, VarRef};
use nscript_vm::{Error, Event, Result, Vm};

use crate::{
    Assets, Input, Key,
    buttons::{Buttons, Control, Look, parse_control},
    effect::{Effect, Effects, Running},
    images,
    text::{Step, TextBox},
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
    /// The window title, in the encoding of the script.
    Title(Vec<u8>),
    /// `systemcall` and other uses of menus that this crate does not have yet.
    Menu(Vec<u8>),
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

#[derive(Clone, Debug)]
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
    },
    Button {
        target: Option<VarRef>,
        clears: bool,
        deadline: Option<u64>,
        any_click: bool,
    },
    Choice,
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

/// A `textgosub` call in the middle of text.
#[derive(Clone, Debug)]
struct TextCall {
    /// Depth of the interpreter when the call is done.
    depth: usize,
    text: TextBox,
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
    pub(crate) assets: Box<dyn Assets>,
    pub(crate) scene: Scene,
    /// What the player sees. It follows the scene only where a command says so.
    pub(crate) screen: Surface,
    pub(crate) now: u64,
    pub(crate) wait: Wait,
    /// An event that must wait until the text window has faded.
    postponed: Option<Event>,
    /// An error from input, for the next update to return.
    failure: Option<Error>,
    pub(crate) requests: Vec<Request>,
    pub(crate) ignored: BTreeSet<Vec<u8>>,

    pub(crate) transparency: Transparency,
    pub(crate) effects: Effects,
    pub(crate) window_effect: Effect,
    pub(crate) effect_blank: i32,
    pub(crate) effect_cut: bool,
    pub(crate) underline: i32,
    /// Left, centre and right.
    pub(crate) portraits: [Option<Sprite>; 3],
    pub(crate) portrait_x: [i32; 3],
    /// Indexes of `portraits` from front to back.
    pub(crate) portrait_order: Vec<usize>,

    pub(crate) text: TextBox,
    pub(crate) window: Option<Window>,
    /// The text window is on the screen.
    pub(crate) text_shown: bool,
    /// `erasetextwindow`: whether the window goes away for picture commands.
    pub(crate) hides_window: bool,
    pub(crate) text_routine: Option<Vec<u8>>,
    pub(crate) tag_routine: Option<Vec<u8>>,
    pub(crate) text_wait: TextWait,
    /// Text is only partly shown.
    in_text: bool,
    text_calls: Vec<TextCall>,

    pub(crate) buttons: Buttons,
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
    random: u32,
}

impl Engine {
    /// `vm` must not have run yet.
    pub fn new(vm: Vm, assets: Box<dyn Assets>) -> Self {
        let (width, height) = (vm.header().width, vm.header().height);
        Self {
            scene: Scene::new(width, height),
            screen: Surface::new(width, height, rgb(0, 0, 0)),
            vm,
            assets,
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
            underline: height as i32,
            portraits: [const { None }; 3],
            portrait_x: [1, 2, 3].map(|n| width as i32 * n / 4),
            portrait_order: vec![2, 1, 0],
            text: TextBox::default(),
            window: Some(Window::Shade {
                area: Rect::new(0, 0, width as i32, height as i32),
                color: [0x99; 3],
            }),
            text_shown: false,
            hides_window: true,
            text_routine: None,
            tag_routine: None,
            text_wait: TextWait::None,
            in_text: false,
            text_calls: Vec::new(),
            buttons: Buttons::default(),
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
            random: 0x2545_f491,
        }
    }

    /// The picture to show.
    pub fn screen(&self) -> &Surface {
        &self.screen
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
            | Wait::Pause {
                click_ends: false, ..
            } => Waiting::Time,
            Wait::Pause { .. } | Wait::TextClick { .. } => Waiting::Click,
            Wait::Button { .. } | Wait::Choice => Waiting::Button(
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
            Wait::Pause { until, .. } => *until,
            Wait::Button { deadline, .. } => *deadline,
            Wait::TextClick { .. } | Wait::Choice => None,
        };
        let sprites = self.scene.sprites.values().chain(&self.scene.portraits);
        sprites.filter_map(Sprite::next_change).chain(end).min()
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
        loop {
            self.advance_wait();
            if !matches!(self.wait, Wait::Nothing) {
                return Ok(());
            }
            if self.postponed.is_none() && self.in_text {
                self.advance_text()?;
                continue;
            }
            if self
                .text_calls
                .last()
                .is_some_and(|c| c.depth >= self.vm.depth())
            {
                if let Some(call) = self.text_calls.pop() {
                    // The routine may have moved or cleared the text.
                    self.text.resume(call.text);
                    self.in_text = true;
                }
                continue;
            }
            let event = match self.postponed.take() {
                Some(event) => event,
                None => self.vm.run()?,
            };
            if event == Event::Busy {
                return Ok(());
            }
            self.handle(event)?;
        }
    }

    fn handle(&mut self, event: Event) -> Result<()> {
        match event {
            Event::Command { name, args } => {
                if self.text_shown && self.hides_window && crate::commands::hides_text(name) {
                    self.show_window(false);
                    self.postponed = Some(Event::Command { name, args });
                } else if !self.text_shown && crate::commands::shows_text(name) {
                    self.show_window(true);
                    self.postponed = Some(Event::Command { name, args });
                } else {
                    self.command(name, &args)?;
                }
            }
            Event::Text { .. } if !self.text_shown => {
                self.show_window(true);
                self.postponed = Some(event);
            }
            Event::Text { text, mode } => {
                self.text.feed(text, mode);
                self.in_text = true;
            }
            Event::Newline => self.text.end_line(),
            Event::Pretext(_) => {
                if let Some(label) = self.tag_routine.clone() {
                    self.vm.gosub(&label)?;
                }
            }
            Event::Unsupported(name) => {
                self.ignored.insert(name);
            }
            Event::End => self.wait = Wait::Ended,
            _ => {}
        }
        Ok(())
    }

    /// Skips waits and shortens effects.
    pub(crate) fn is_skipping(&self) -> bool {
        self.skipping || self.control_held
    }

    fn advance_text(&mut self) -> Result<()> {
        let step = self.text.step(self.vm.dialect().encoding);
        let kind = match step {
            Step::Done => {
                self.in_text = false;
                return Ok(());
            }
            Step::Wait {
                duration,
                click_ends,
            } => {
                if !self.is_skipping() {
                    self.pause(Some(duration), click_ends);
                }
                return Ok(());
            }
            Step::Click { at_end: false } => TextWait::Click,
            Step::Click { at_end: true } => TextWait::ClickAtLineEnd,
            Step::NewPage => TextWait::NewPage,
        };
        if let Some(label) = self.text_routine.clone() {
            self.text_wait = kind;
            self.in_text = false;
            let call = TextCall {
                depth: self.vm.depth(),
                text: self.text.clone(),
            };
            self.vm.gosub(&label)?;
            self.text_calls.push(call);
        } else {
            let new_page = kind == TextWait::NewPage;
            if self.is_skipping() {
                self.end_text_click(new_page);
            } else {
                self.wait = Wait::TextClick { new_page };
            }
        }
        Ok(())
    }

    fn end_text_click(&mut self, new_page: bool) {
        if new_page {
            self.new_page();
        }
    }

    /// Clears the text and redraws the window.
    pub(crate) fn new_page(&mut self) {
        self.text.clear();
        self.redraw_all();
    }

    /// Forgets text that is only partly shown, for a jump out of it.
    pub(crate) fn reset_text(&mut self) {
        self.in_text = false;
        self.text_calls.clear();
        self.text_wait = TextWait::None;
        self.text.clear();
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
        match &self.wait {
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
                    if self.effect_blank > 0 && !self.is_skipping() {
                        self.pause(Some(self.effect_blank), false);
                    }
                }
            }
            Wait::Pause {
                until: Some(until), ..
            } if *until <= self.now => {
                self.wait = Wait::Nothing;
            }
            Wait::Button {
                deadline: Some(deadline),
                ..
            } if *deadline <= self.now => {
                self.press_button(-2);
            }
            _ => {}
        }
    }

    fn advance_animations(&mut self) {
        // As in ONScripter, nothing moves while an effect runs.
        if matches!(self.wait, Wait::Effect(_)) {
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
        for area in changed {
            self.redraw(area);
        }
    }

    /// Copies part of the scene to the screen.
    pub(crate) fn redraw(&mut self, area: Rect) {
        self.compose();
        self.scene.draw(&mut self.screen, area);
    }

    pub(crate) fn redraw_all(&mut self) {
        self.redraw(self.screen.rect());
    }

    /// Puts the parts that the engine keeps by itself into the scene.
    fn compose(&mut self) {
        let shown = if self.text_shown {
            self.window.clone()
        } else {
            None
        };
        self.scene.window = shown;
        let over = self.buttons.over.and_then(|i| self.buttons.list.get(i));
        self.scene.overlays = match over.map(|b| &b.look) {
            Some(Look::Image(image)) => vec![image.clone()],
            _ => Vec::new(),
        };
    }

    pub(crate) fn update_portraits(&mut self) {
        let back_to_front = self.portrait_order.iter().rev();
        let sprites = back_to_front.filter_map(|&i| self.portraits[i].clone());
        self.scene.portraits = sprites.collect();
    }

    /// Changes the screen to the scene as it is now.
    pub(crate) fn start_effect(&mut self, effect: &Effect) {
        if effect.number == 0 {
            // Nothing is shown until a later command.
            return;
        }
        let (number, duration) = self.shorten(effect);
        let from = self.screen.clone();
        self.compose();
        let mut to = from.clone();
        self.scene.draw(&mut to, from.rect());
        let mask = effect.mask.as_ref().filter(|_| matches!(number, 15 | 18));
        let mask = mask.and_then(|name| {
            let sprite = images::load_image(name, &mut self.vm, self.assets.as_mut())?;
            Some(sprite.surface)
        });
        let running = Running::transition(number, mask, from, to, self.now, duration);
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
            Input::WheelUp | Input::Press(Key::Left) if self.uses_wheel => self.press_special(-2),
            Input::WheelDown | Input::Press(Key::Right) if self.uses_wheel => {
                self.press_special(-3);
            }
            Input::WheelDown => {
                if matches!(self.wait, Wait::TextClick { .. }) {
                    self.click(true);
                }
            }
            Input::Press(Key::S) => {
                self.skipping = true;
                self.click(false);
            }
            Input::Press(Key::Up) if self.uses_cursor => self.press_special(-40),
            Input::Press(Key::Right) if self.uses_cursor => self.press_special(-41),
            Input::Press(Key::Down) if self.uses_cursor => self.press_special(-42),
            Input::Press(Key::Left) if self.uses_cursor => self.press_special(-43),
            Input::Press(Key::Up) => self.move_to_button(1),
            Input::Press(Key::Down) => self.move_to_button(-1),
            Input::WheelUp | Input::Press(_) => {}
        }
    }

    /// Ends a wait for a click. `real` is not set when the player only starts to skip, which
    /// does not press buttons.
    fn click(&mut self, real: bool) {
        if real {
            self.skipping = false;
        }
        match &mut self.wait {
            Wait::Effect(running) => running.finish(),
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
            Wait::TextClick { new_page } => {
                let new_page = *new_page;
                self.wait = Wait::Nothing;
                self.end_text_click(new_page);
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
        match &self.wait {
            Wait::Pause { result: true, .. } => {
                self.result = 0;
                self.wait = Wait::Nothing;
            }
            Wait::Button { .. } => {
                let escape = self.uses_escape && input == Input::Press(Key::Escape);
                self.press_button(if escape { -10 } else { -1 });
            }
            Wait::TextClick { .. } | Wait::Choice => {
                self.requests.push(Request::Menu(b"rmenu".to_vec()))
            }
            _ => {}
        }
    }

    fn press_special(&mut self, number: i32) {
        if matches!(self.wait, Wait::Button { .. }) {
            self.press_button(number);
        }
    }

    /// Ends `btnwait` and similar commands with this result.
    fn press_button(&mut self, number: i32) {
        let Wait::Button { target, clears, .. } = std::mem::replace(&mut self.wait, Wait::Nothing)
        else {
            return;
        };
        let elapsed = self.now - self.button_wait_start;
        self.button_wait_time = i32::try_from(elapsed).unwrap_or(i32::MAX);
        if let Some(target) = target {
            // The interpreter checked the variable when it read the arguments.
            let _ = self.vm.memory_mut().set_number(&target, 0, number);
        }
        if clears && number >= 1 {
            self.buttons.clear();
        }
    }

    fn choose(&mut self, index: usize) {
        let Some(choices) = self.choices.take() else {
            return;
        };
        self.wait = Wait::Nothing;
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
        if !matches!(self.wait, Wait::Button { .. } | Wait::Choice) || self.buttons.list.is_empty()
        {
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

    /// Shows the button under the pointer as active.
    pub(crate) fn update_hover(&mut self) {
        if !matches!(self.wait, Wait::Button { .. } | Wait::Choice) {
            return;
        }
        let over = self.buttons.at(self.pointer.x, self.pointer.y);
        if over == self.buttons.over {
            return;
        }
        let before = self
            .buttons
            .over
            .and_then(|i| self.buttons.list.get(i))
            .cloned();
        self.buttons.over = over;
        if let Some(Look::Sprite { sprite, .. }) = before.map(|b| b.look) {
            self.show_cell(sprite, 0);
        }
        if let Some(control) = self.buttons.on_leave.clone() {
            self.run_control(&control);
        }
        let after = over.and_then(|i| self.buttons.list.get(i)).cloned();
        if let Some(Look::Sprite { sprite, on_enter }) = after.map(|b| b.look) {
            self.show_cell(sprite, 1);
            if let Some(control) = on_enter {
                self.run_control(&control);
            }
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
