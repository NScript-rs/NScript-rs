// SPDX-License-Identifier: GPL-2.0-or-later

//! What each command does.

use nscript_render::{
    Affine, BlendMode, Negative, Quake, Rect, Sprite, Surface, Transparency, Window,
};
use nscript_script::{ArgValue, VarRef};
use nscript_vm::Result;

use crate::{
    Engine, Request,
    args::Args,
    buttons::{Button, Look},
    effect::{Effect, Running},
    engine::{ChoiceKind, Choices, TextWait, Wait, area_of},
    images,
    text::Style,
};

/// The NScripter version that `getversion` gives, as in ONScripter.
const VERSION: i32 = 296;
const MAX_SPRITES: i32 = 1000;
const MAX_EXTENDED_SPRITES: i32 = 256;

/// Whether the text window goes away before this command.
pub(crate) fn hides_text(command: &str) -> bool {
    #[rustfmt::skip]
    let hides = matches!(
        command,
        "bg" | "ld" | "cl" | "humanorder" | "print" | "lsp" | "lsph" | "lsp2" | "lsph2" | "lsp2add"
            | "lsph2add" | "lsp2sub" | "lsph2sub" | "csp" | "csp2" | "vsp" | "vsp2" | "msp" | "msp2"
            | "amsp" | "amsp2" | "btnwait" | "btnwait2" | "selectbtnwait"
    );
    hides
}

/// Whether the text window appears before this command.
pub(crate) fn shows_text(command: &str) -> bool {
    matches!(command, "select" | "selgosub" | "selnum")
}

impl Engine {
    pub(crate) fn command(&mut self, name: &'static str, args: &[ArgValue]) -> Result<()> {
        let a = Args(args);
        match name {
            "game" => {}
            "reset" => self.reset(),
            "caption" => self.requests.push(Request::Title(a.bytes(0).to_vec())),
            "effect" => {
                let effect = Effect {
                    number: a.int(1),
                    duration: a.int(2),
                    mask: (a.len() > 3).then(|| a.bytes(3).to_vec()),
                };
                self.effects.define(a.int(0), effect);
            }
            "windoweffect" => self.window_effect = self.effects.resolve(args.first()),
            "effectblank" => self.effect_blank = a.int(0),
            "effectcut" => self.effect_cut = true,
            "transmode" => {
                self.transparency = match a.bytes(0) {
                    b"copy" => Transparency::Copy,
                    b"alpha" => Transparency::Alpha,
                    _ => Transparency::TopLeft,
                };
            }
            "humanz" => self.scene.portrait_depth = a.int(0).max(0) as u32,
            "humanpos" => self.portrait_x = [a.int(0), a.int(1), a.int(2)],
            "underline" => self.underline = a.int(0),
            "windowback" => self.scene.window_behind_sprites = true,
            "textgosub" => self.text_routine = Some(a.bytes(0).to_vec()),
            "pretextgosub" => self.tag_routine = Some(a.bytes(0).to_vec()),
            "usewheel" => self.uses_wheel = true,
            "useescspc" => self.uses_escape = true,
            "getcursor" => self.uses_cursor = true,

            "bg" => {
                let name = match a.color(0) {
                    Some([r, g, b]) => format!("#{r:02x}{g:02x}{b:02x}").into_bytes(),
                    None => a.bytes(0).to_vec(),
                };
                self.portraits = [const { None }; 3];
                self.update_portraits();
                self.scene.background =
                    images::load_background(&name, &mut self.vm, self.assets.as_mut());
                self.effect_from(args.get(1));
            }
            "bgcopy" => {
                self.scene.background = self.screen.clone();
            }
            "ld" => {
                if let Some(place) = place_of(a.bytes(0)) {
                    self.load_portrait(place, a.bytes(1));
                }
                self.effect_from(args.get(2));
            }
            "cl" => {
                match place_of(a.bytes(0)) {
                    Some(place) => self.portraits[place] = None,
                    None => self.portraits = [const { None }; 3],
                }
                self.update_portraits();
                self.effect_from(args.get(1));
            }
            "humanorder" => {
                let order = a.bytes(0).iter().filter_map(|&b| place_of(&[b]));
                self.portrait_order = order.collect();
                self.update_portraits();
                self.effect_from(args.get(1));
            }
            "print" => self.effect_from(args.first()),
            "repaint" => self.redraw_all(),
            "quake" | "quakex" | "quakey" => {
                let quake = match name {
                    "quakey" => Quake::Vertical,
                    "quakex" => Quake::Horizontal,
                    _ => Quake::Random,
                };
                let picture = self.screen.clone();
                let running = Running::quake(quake, a.int(0), picture, self.now, a.int(1));
                if !self.is_skipping() {
                    self.wait = Wait::Effect(Box::new(running));
                }
            }
            "monocro" => self.scene.monochrome = a.color(0),
            "nega" => {
                self.scene.negative = match a.int(0) {
                    1 => Some(Negative::BeforeMonochrome),
                    2 => Some(Negative::AfterMonochrome),
                    _ => None,
                };
            }

            "lsp" | "lsph" => {
                let visible = name == "lsp";
                self.load_sprite(a, visible);
            }
            "lsp2" | "lsph2" | "lsp2add" | "lsph2add" | "lsp2sub" | "lsph2sub" => {
                self.load_extended_sprite(name, a);
            }
            "csp" => {
                let (first, last, _) = a.range(1);
                let is_gone = |n: u32| first == -1 || (first..=last).contains(&(n as i32));
                self.scene.sprites.retain(|&n, _| !is_gone(n));
                self.buttons.remove_sprite(is_gone);
            }
            "csp2" => {
                let (first, last, _) = a.range(1);
                let is_gone = |n: u32| first == -1 || (first..=last).contains(&(n as i32));
                self.scene.extended_sprites.retain(|&n, _| !is_gone(n));
            }
            "vsp" | "vsp2" => {
                let (first, last, rest) = a.range(2);
                for (_, sprite) in self.sprites_mut(name == "vsp2", first, last) {
                    sprite.visible = rest.int(0) == 1;
                }
            }
            "msp" | "msp2" | "amsp" | "amsp2" => self.move_sprite(name, a),
            // Ponscripter's form gives one sprite of a range one cell and the others another.
            "cell" if a.len() > 2 => {
                let (first, last, rest) = a.range(2);
                let (chosen, others) = (rest.find_int(1).unwrap_or(1), rest.int(2));
                for (number, sprite) in self.sprites_mut(false, first, last) {
                    sprite.set_cell(if number == rest.int(0) {
                        chosen
                    } else {
                        others
                    });
                }
            }
            "cell" => {
                for (_, sprite) in self.sprites_mut(false, a.int(0), a.int(0)) {
                    sprite.set_cell(a.int(1));
                }
            }
            "allsphide" => self.scene.hide_sprites = true,
            "allspresume" => self.scene.hide_sprites = false,
            "allsp2hide" => self.scene.hide_extended_sprites = true,
            "allsp2resume" => self.scene.hide_extended_sprites = false,
            "getspsize" => {
                let sprite = self.scene.sprites.get(&(a.int(0) as u32));
                let size = sprite.map(|s| [s.width(), s.height(), s.cells()]);
                for (i, value) in size.unwrap_or_default().into_iter().enumerate() {
                    self.store(a.target(i + 1), value as i32)?;
                }
            }
            "getsppos" => {
                let sprite = self.scene.sprites.get(&(a.int(0) as u32));
                let (x, y) = sprite.map_or((0, 0), |s| (s.x, s.y));
                self.store(a.target(1), x)?;
                self.store(a.target(2), y)?;
            }
            "getspmode" => {
                let sprite = self.scene.sprites.get(&(a.int(1) as u32));
                self.store(a.target(0), sprite.is_some_and(|s| s.visible).into())?;
            }

            "setwindow" | "setwindow3" => self.set_window(a),
            "setwindow2" => {
                match a.color(0) {
                    Some(color) => {
                        let area = match &self.window {
                            Some(Window::Shade { area, .. }) => *area,
                            Some(Window::Image(sprite)) => area_of(sprite),
                            None => self.screen.rect(),
                        };
                        self.window = Some(Window::Shade { area, color });
                    }
                    None => self.set_window_image(a.bytes(0), None),
                }
                self.redraw_all();
            }
            "erasetextwindow" => self.hides_window = a.int(0) != 0,
            "texton" if !self.text_shown => self.show_window(true),
            "textoff" if self.text_shown => self.show_window(false),
            "texton" | "textoff" => {}
            "textclear" => self.new_page(),
            "br" => self.text.new_line(),
            "locate" => {
                self.text.column = a.int(0).clamp(0, 10_000) * 2;
                self.text.row = a.int(1).clamp(0, 10_000);
            }
            "getcursorpos" => {
                let (x, y) = self.text.cursor();
                self.store(a.target(0), x)?;
                self.store(a.target(1), y)?;
            }
            "texec" => match self.text_wait {
                TextWait::NewPage => self.new_page(),
                TextWait::ClickAtLineEnd => self.text.end_line(),
                TextWait::Click | TextWait::None => {}
            },

            "delay" if !self.is_skipping() => self.pause(Some(a.int(0)), true),
            "delay" => {}
            "wait" => self.pause(Some(a.int(0)), false),
            "click" | "lrclick" => {
                self.skipping = false;
                self.wait = Wait::Pause {
                    until: None,
                    click_ends: true,
                    result: name == "lrclick",
                };
            }
            "resettimer" => self.timer = self.now,
            "waittimer" => {
                let until = self.timer + a.int(0).max(0) as u64;
                self.wait = Wait::Pause {
                    until: Some(until),
                    click_ends: false,
                    result: false,
                };
            }
            "gettimer" => {
                let elapsed = i32::try_from(self.now - self.timer).unwrap_or(i32::MAX);
                self.store(a.target(0), elapsed)?;
            }

            "btndef" | "bclear" => {
                self.buttons.clear();
                self.button_time = None;
                if name == "btndef" && !a.is_word(0, b"clear") {
                    let name = a.bytes(0);
                    let image = images::load_image(name, &mut self.vm, self.assets.as_mut());
                    self.button_image = image.map(|i| i.surface);
                }
            }
            "btn" => self.add_image_button(a),
            "spbtn" | "cellcheckspbtn" => {
                let (first, last, rest) = a.range(2);
                let present = self
                    .sprites_mut(false, first, last)
                    .map(|(number, _)| number);
                for sprite in present.collect::<Vec<_>>() {
                    let number = rest.int(0).saturating_add(sprite - first);
                    self.add_sprite_button(name, sprite, number, None);
                }
            }
            "exbtn" | "cellcheckexbtn" => {
                self.add_sprite_button(name, a.int(0), a.int(1), Some(a.bytes(2)));
            }
            "exbtn_d" | "bdef" => self.buttons.on_leave = Some(a.bytes(0).to_vec()),
            "btntime" | "btntime2" | "btime" => self.button_time = Some(a.int(0)),
            "btnwait" | "btnwait2" | "textbtnwait" | "selectbtnwait" => {
                self.wait_for_button(name, a.target(0).cloned())?;
            }
            "getbtntimer" => self.store(a.target(0), self.button_wait_time)?,
            "getmousepos" => {
                self.store(a.target(0), self.pointer.x)?;
                self.store(a.target(1), self.pointer.y)?;
            }

            "select" => self.offer_choices(ChoiceKind::Goto, args),
            "selgosub" => self.offer_choices(ChoiceKind::Gosub, args),
            "selnum" => self.offer_choices(ChoiceKind::Number, args),
            "csel" => {
                self.choices = Some(read_choices(ChoiceKind::Goto, args));
                self.vm.goto(b"customsel")?;
            }
            "getcselnum" => {
                let count = self.choices.as_ref().map_or(0, |c| c.items.len());
                self.store(a.target(0), count as i32)?;
            }
            "getcselstr" => {
                let text = self.choice(a.int(1)).map(|(text, _)| text.clone());
                if let Some(VarRef::Str(n)) = a.target(0) {
                    self.vm.memory_mut().set_str(*n, text.unwrap_or_default())?;
                }
            }
            "cselbtn" => {
                if let Some((text, _)) = self.choice(a.int(0)).cloned() {
                    let mut place = self.text.clone();
                    (place.style.x, place.style.y) = (a.int(2), a.int(3));
                    place.clear();
                    let area = place.place_choice(&text);
                    self.buttons.add(Button {
                        number: a.int(1),
                        area,
                        look: Look::Choice,
                    });
                }
            }
            "cselgoto" => {
                if let Some((_, label)) = self.choice(a.int(0)).cloned() {
                    self.vm.goto(&label)?;
                    self.choices = None;
                    self.new_page();
                }
            }

            "getret" => self.store(a.target(0), self.result)?,
            "getversion" => self.store(a.target(0), VERSION)?,
            "isskip" => self.store(a.target(0), self.skipping.into())?,
            "isdown" => self.store(a.target(0), 0)?,
            "ispage" => {
                self.store(a.target(0), (self.text_wait == TextWait::NewPage).into())?;
            }
            "skipoff" => self.skipping = false,
            "systemcall" => self.requests.push(Request::Menu(a.bytes(0).to_vec())),

            _ if is_sound(name) => {
                let args = args.to_vec();
                self.requests.push(Request::Sound {
                    command: name,
                    args,
                });
            }
            _ => {
                self.ignored.insert(name.into());
            }
        }
        Ok(())
    }

    fn store(&mut self, target: Option<&VarRef>, value: i32) -> Result<()> {
        match target {
            Some(target) => self.vm.memory_mut().set_number(target, 0, value),
            None => Ok(()),
        }
    }

    fn effect_from(&mut self, arg: Option<&ArgValue>) {
        let effect = self.effects.resolve(arg);
        self.start_effect(&effect);
    }

    /// Puts everything that is not a setting back to its start.
    fn reset(&mut self) {
        self.scene.background =
            Surface::new(self.screen.width(), self.screen.height(), 0xff00_0000);
        self.scene.sprites.clear();
        self.scene.extended_sprites.clear();
        self.scene.bars.clear();
        self.scene.numbers.clear();
        self.scene.negative = None;
        self.scene.monochrome = None;
        self.portraits = [const { None }; 3];
        self.portrait_order = vec![2, 1, 0];
        self.update_portraits();
        self.buttons.clear();
        self.button_image = None;
        self.choices = None;
        self.hides_window = true;
        self.text_shown = false;
        self.skipping = false;
        self.reset_text();
        self.requests.push(Request::Sound {
            command: "stop",
            args: Vec::new(),
        });
        self.redraw_all();
    }

    fn load_portrait(&mut self, place: usize, name: &[u8]) {
        let sprite = self.load_image_string(name);
        self.portraits[place] = sprite.map(|mut sprite| {
            sprite.x = self.portrait_x[place] - sprite.width() as i32 / 2;
            sprite.y = self.underline - sprite.height() as i32;
            sprite
        });
        self.update_portraits();
    }

    fn load_image_string(&mut self, name: &[u8]) -> Option<Sprite> {
        images::load_sprite(
            name,
            &self.transparency,
            &mut self.vm,
            self.assets.as_mut(),
            self.now,
        )
    }

    fn load_sprite(&mut self, a: Args<'_>, visible: bool) {
        let number = a.int(0);
        if !(0..MAX_SPRITES).contains(&number) {
            return;
        }
        let sprite = self.load_image_string(a.bytes(1));
        self.scene.sprites.remove(&(number as u32));
        if let Some(mut sprite) = sprite {
            (sprite.x, sprite.y, sprite.visible) = (a.int(2), a.int(3), visible);
            sprite.opacity = opacity(a.find_int(4));
            self.scene.sprites.insert(number as u32, sprite);
        }
    }

    fn load_extended_sprite(&mut self, command: &str, a: Args<'_>) {
        let number = a.int(0);
        if !(0..MAX_EXTENDED_SPRITES).contains(&number) {
            return;
        }
        let sprite = self.load_image_string(a.bytes(1));
        self.scene.extended_sprites.remove(&(number as u32));
        if let Some(mut sprite) = sprite {
            (sprite.x, sprite.y) = (a.int(2), a.int(3));
            sprite.visible = !command.starts_with("lsph");
            sprite.opacity = opacity(a.find_int(7));
            sprite.affine = Some(Affine {
                scale_x: a.int(4),
                scale_y: a.int(5),
                rotation: a.int(6),
                blend: match command {
                    "lsp2add" | "lsph2add" => BlendMode::Add,
                    "lsp2sub" | "lsph2sub" => BlendMode::Subtract,
                    _ => BlendMode::Normal,
                },
            });
            self.scene.extended_sprites.insert(number as u32, sprite);
        }
    }

    /// The sprites numbered from `first` to `last` that exist.
    fn sprites_mut(
        &mut self,
        extended: bool,
        first: i32,
        last: i32,
    ) -> impl Iterator<Item = (i32, &mut Sprite)> {
        let sprites = match extended {
            true => &mut self.scene.extended_sprites,
            false => &mut self.scene.sprites,
        };
        let all = sprites
            .iter_mut()
            .map(|(&number, sprite)| (number as i32, sprite));
        all.filter(move |(number, _)| (first..=last).contains(number))
    }

    /// `msp` moves by a distance and `amsp` to a place. The forms with a 2 also scale and turn.
    fn move_sprite(&mut self, command: &str, a: Args<'_>) {
        let (absolute, extended) = (command.starts_with('a'), command.ends_with('2'));
        let Some((_, sprite)) = self.sprites_mut(extended, a.int(0), a.int(0)).next() else {
            return;
        };
        let change = |old: i32, i: usize| match absolute {
            true => a.int(i),
            false => old.saturating_add(a.int(i)),
        };
        if a.len() == 2 {
            // Ponscripter's short form changes only the transparency.
            sprite.opacity = change(sprite.opacity.into(), 1).clamp(0, 255) as u8;
            return;
        }
        sprite.x = change(sprite.x, 1);
        sprite.y = change(sprite.y, 2);
        if let Some(affine) = &mut sprite.affine {
            affine.scale_x = change(affine.scale_x, 3);
            affine.scale_y = change(affine.scale_y, 4);
            affine.rotation = change(affine.rotation, 5);
        }
        let last = if extended { 6 } else { 3 };
        if a.len() > last {
            sprite.opacity = change(sprite.opacity.into(), last).clamp(0, 255) as u8;
        }
    }

    fn set_window(&mut self, a: Args<'_>) {
        let size = |i: usize| a.int(i).clamp(1, 1000);
        self.text.style = Style {
            x: a.int(0),
            y: a.int(1),
            columns: size(2),
            pitch: [
                size(4) + a.int(6).clamp(-999, 1000),
                size(5) + a.int(7).clamp(-999, 1000),
            ],
        };
        let (x, y) = (a.int(12), a.int(13));
        match a.color(11) {
            Some(color) => {
                let width = a.int(14).saturating_sub(x).saturating_add(1);
                let height = a.int(15).saturating_sub(y).saturating_add(1);
                let area = Rect::new(x, y, width, height);
                self.window = Some(Window::Shade { area, color });
            }
            None => self.set_window_image(a.bytes(11), Some((x, y))),
        }
        self.text_shown = false;
        self.text.clear();
        self.redraw_all();
    }

    /// Without a place the new image takes that of the old one.
    fn set_window_image(&mut self, name: &[u8], place: Option<(i32, i32)>) {
        let old = match &self.window {
            Some(Window::Image(sprite)) => (sprite.x, sprite.y),
            Some(Window::Shade { area, .. }) => (area.x, area.y),
            None => (0, 0),
        };
        let sprite = self.load_image_string(name);
        self.window = sprite.map(|mut sprite| {
            (sprite.x, sprite.y) = place.unwrap_or(old);
            Window::Image(sprite)
        });
    }

    fn add_image_button(&mut self, a: Args<'_>) {
        let mut area = Rect::new(a.int(1), a.int(2), a.int(3), a.int(4));
        let source = Rect::new(a.int(5), a.int(6), area.w, area.h);
        let mut picture = None;
        if let Some(image) = &self.button_image {
            area.w = area.w.min((image.width() as i32).saturating_sub(source.x));
            area.h = area.h.min((image.height() as i32).saturating_sub(source.y));
            picture = Some(image);
        }
        let screen = self.screen.rect();
        let (width, height) = (area.w.clamp(0, screen.w), area.h.clamp(0, screen.h));
        let mut cut = Surface::new(width as u32, height as u32, 0);
        if let Some(image) = picture {
            let clip = cut.rect();
            cut.copy_from(
                image,
                Rect {
                    w: width,
                    h: height,
                    ..source
                },
                0,
                0,
                clip,
            );
        }
        let animation = nscript_render::Animation {
            durations: vec![0],
            loop_mode: nscript_render::LoopMode::Manual,
        };
        let mut sprite = Sprite::from_premultiplied(cut, animation, self.now);
        (sprite.x, sprite.y) = (area.x, area.y);
        self.buttons.add(Button {
            number: a.int(0),
            area,
            look: Look::Image(sprite),
        });
    }

    fn add_sprite_button(
        &mut self,
        command: &str,
        sprite: i32,
        number: i32,
        control: Option<&[u8]>,
    ) {
        let sprite = sprite as u32;
        let Some(image) = self.scene.sprites.get(&sprite) else {
            return;
        };
        if number < 1 || (command.starts_with("cellcheck") && image.cells() < 2) {
            return;
        }
        let area = area_of(image);
        let on_enter = control.map(<[u8]>::to_vec);
        self.buttons.add(Button {
            number,
            area,
            look: Look::Sprite { sprite, on_enter },
        });
    }

    fn wait_for_button(&mut self, command: &str, target: Option<VarRef>) -> Result<()> {
        let any_click = command == "textbtnwait";
        if any_click && self.is_skipping() {
            return self.store(target.as_ref(), 0);
        }
        self.skipping = false;
        for button in self.buttons.list.clone() {
            if let Look::Sprite { sprite, .. } = button.look {
                self.show_cell(sprite, 0);
            }
        }
        if let Some(control) = self.buttons.on_leave.clone() {
            self.run_control(&control);
        }
        self.button_wait_start = self.now;
        let time = self.button_time.filter(|&t| t >= 0);
        self.wait = Wait::Button {
            target,
            clears: command == "btnwait",
            deadline: time.map(|t| self.now + t as u64),
            any_click,
        };
        self.buttons.over = None;
        self.redraw_all();
        self.update_hover();
        Ok(())
    }

    fn choice(&self, index: i32) -> Option<&(Vec<u8>, Vec<u8>)> {
        self.choices
            .as_ref()?
            .items
            .get(usize::try_from(index).ok()?)
    }

    fn offer_choices(&mut self, kind: ChoiceKind, args: &[ArgValue]) {
        let choices = read_choices(kind, args);
        let (column, row) = (self.text.column, self.text.row);
        self.buttons.clear();
        for (i, (text, _)) in choices.items.iter().enumerate() {
            if !text.is_empty() {
                let area = self.text.place_choice(text);
                self.buttons.add(Button {
                    number: i as i32 + 1,
                    area,
                    look: Look::Choice,
                });
            }
        }
        (self.text.column, self.text.row) = (column, row);
        self.choices = Some(choices);
        self.skipping = false;
        self.wait = Wait::Choice;
        self.redraw_all();
        self.update_hover();
    }
}

/// Reads the text and label of each choice. `selnum` has a variable and no labels.
fn read_choices(kind: ChoiceKind, args: &[ArgValue]) -> Choices {
    let a = Args(args);
    let (target, items) = if kind == ChoiceKind::Number {
        let texts = (1..a.len()).map(|i| (a.bytes(i).to_vec(), Vec::new()));
        (a.target(0).cloned(), texts.collect())
    } else {
        let pairs =
            (0..a.len() / 2).map(|i| (a.bytes(i * 2).to_vec(), a.bytes(i * 2 + 1).to_vec()));
        (None, pairs.collect())
    };
    Choices {
        kind,
        items,
        target,
    }
}

/// Index of a portrait in `Engine::portraits`. `None` for `a`, which is all of them.
fn place_of(word: &[u8]) -> Option<usize> {
    match word.first()? {
        b'l' => Some(0),
        b'c' => Some(1),
        b'r' => Some(2),
        _ => None,
    }
}

fn opacity(value: Option<i32>) -> u8 {
    // -1 stands for a sprite without its own transparency.
    match value {
        None | Some(-1) => 255,
        Some(value) => value.clamp(0, 255) as u8,
    }
}

#[rustfmt::skip]
fn is_sound(command: &str) -> bool {
    matches!(
        command,
        "play" | "playonce" | "playstop" | "stop" | "wave" | "waveloop" | "wavestop" | "mp3" | "mp3loop"
            | "mp3save" | "mp3stop" | "mp3fadeout" | "mp3fadein" | "mp3vol" | "bgm" | "bgmonce" | "bgmstop"
            | "bgmfadeout" | "bgmfadein" | "bgmvol" | "dwave" | "dwaveloop" | "dwavestop" | "dwaveload"
            | "dwaveplay" | "dwaveplayloop" | "sevol" | "voicevol" | "chvol" | "v" | "dv" | "dvolume"
            | "loopbgm" | "loopbgmstop" | "cdfadeout" | "clickvoice" | "selectvoice" | "menuselectvoice"
    )
}
