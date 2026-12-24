// SPDX-License-Identifier: GPL-2.0-or-later

//! What each command does.

use nscript_render::{Affine, BlendMode, Quake, Rect, Sprite, Surface, Transparency};
use nscript_saves::{Bar, Number};
use nscript_script::{ArgValue, VarRef};
use nscript_text::Style;
use nscript_vm::Result;

use crate::{
    Engine, Request,
    args::Args,
    buttons::{Button, Look},
    effect::{Effect, Running},
    engine::{ChoiceKind, Choices, TextWait, Wait, area_of},
    game::codec,
    lua::Purpose,
    saving::{background_name, negative},
    sounds::Sounds,
    text::{hex, still},
};

/// The NScripter version that `getversion` gives, as in ONScripter.
const VERSION: i32 = 296;
const MAX_BARS: u32 = 100;
const MAX_SPRITES: i32 = 1000;
const MAX_EXTENDED_SPRITES: i32 = 256;

/// Whether the text window goes away before this command.
pub(crate) fn hides_text(command: &str) -> bool {
    #[rustfmt::skip]
    let hides = matches!(
        command,
        "bg" | "ld" | "cl" | "tal" | "humanorder" | "print" | "lsp" | "lsph" | "lsp2" | "lsph2" | "lsp2add"
            | "lsph2add" | "lsp2sub" | "lsph2sub" | "csp" | "csp2" | "vsp" | "vsp2" | "msp" | "msp2"
            | "logsp" | "logsp2" | "logsp2utf" | "amsp" | "amsp2" | "btnwait" | "btnwait2"
            | "selectbtnwait"
    );
    hides
}

/// Whether the text window appears before this command.
pub(crate) fn shows_text(command: &str) -> bool {
    matches!(command, "select" | "selgosub" | "selnum" | "puttext")
}

impl Engine {
    pub(crate) fn command(&mut self, name: &'static str, args: &[ArgValue]) -> Result<()> {
        let a = Args(args);
        match name {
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
            "effectskip" => self.effect_skip = a.int(0) != 0,
            "btnnowindowerase" => self.keeps_text_for_buttons = true,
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
            "getcursor" | "bcursor" => self.uses_cursor = true,

            "bg" => {
                let name = background_name(args.first());
                self.portraits = [const { None }; 3];
                self.update_portraits();
                self.set_background(&name);
                self.effect_from(args.get(1));
            }
            "bgcopy" | "bgcpy" => {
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
                self.scene.negative = negative(a.int(0));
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
                self.remove_layer_sprites(is_gone);
                self.buttons.remove_sprite(is_gone);
            }
            "csp2" => {
                let (first, last, _) = a.range(1);
                let is_gone = |n: u32| first == -1 || (first..=last).contains(&(n as i32));
                self.scene.extended_sprites.retain(|&n, _| !is_gone(n));
            }
            "vsp" | "vsp2" => {
                let (first, last, rest) = a.range(2);
                if name == "vsp" {
                    self.show_layer_sprites(first, last, rest.int(0) == 1);
                }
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
            "bar" => {
                let bar = Bar {
                    value: a.int(1),
                    x: a.int(2),
                    y: a.int(3),
                    width: a.int(4),
                    height: a.int(5),
                    max: a.int(6),
                    color: a.color(7).unwrap_or_default(),
                    ..Bar::default()
                };
                self.set_bar(a.int(0), bar);
            }
            "barclear" => {
                self.scene.bars.clear();
                self.saving.bars.clear();
            }
            "prnum" => {
                let number = Number {
                    value: a.int(1),
                    x: a.int(2),
                    y: a.int(3),
                    font_size: [a.int(4), a.int(5)],
                    color: a.color(6).unwrap_or_default(),
                    ..Number::default()
                };
                self.set_number(a.int(0), number);
            }
            "prnumclear" => {
                self.scene.numbers.clear();
                self.saving.numbers.clear();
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
                self.extras.new_buttons();
                self.button_time = None;
                if name == "btndef" && !a.is_word(0, b"clear") {
                    self.set_button_image(a.bytes(0));
                }
            }
            "btn" => self.add_image_button(a),
            "spbtn" | "existspbtn" | "cellcheckspbtn" => {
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
            "btnwait" | "btnwait2" | "textbtnwait" | "selectbtnwait" | "bexec" => {
                let targets = [0, 1].map(|i| a.target(i).cloned());
                self.wait_for_button(name, targets)?;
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
                let choice = self.choice(a.int(0)).cloned();
                if let Some((text, _)) = choice.filter(|(text, _)| !text.is_empty()) {
                    let place = Some((a.int(2), a.int(3)));
                    let (area, image) = self.draw_choice(&text, place);
                    self.buttons.add(Button {
                        number: a.int(1),
                        area,
                        look: Look::Choice(image),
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

            "getret" => match a.target(0) {
                Some(VarRef::Str(n)) => {
                    let text = self.drawing.reply.clone();
                    self.vm.memory_mut().set_str(*n, text)?;
                }
                target => self.store(target, self.result)?,
            },
            "getversion" => self.store(a.target(0), VERSION)?,
            "isskip" => {
                let value = match self.text_settings.automatic {
                    true => 2,
                    false => self.skipping.into(),
                };
                self.store(a.target(0), value)?;
            }
            "isdown" => self.store(a.target(0), 0)?,
            "ispage" => {
                self.store(a.target(0), (self.text_wait == TextWait::NewPage).into())?;
            }
            "skipoff" => self.skipping = false,
            "rmode" => self.menu_enabled = a.int(0) != 0,

            _ if self.text_command(name, a)?
                || self.save_command(name, a)?
                || self.menu_command(name, a)?
                || self.extra_command(name, a)?
                || self.key_command(name, a)?
                || self.link_command(name, a)?
                || self.csv_command(name, a)?
                || self.rare_command(name, a, args)?
                || self.draw_command(name, a)?
                || self.movie_command(name, a)?
                || self.skip_command(name, a)? => {}
            _ if is_sound(name) => {
                self.sounds.follow(name, a);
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

    pub(crate) fn store(&mut self, target: Option<&VarRef>, value: i32) -> Result<()> {
        match target {
            Some(target) => self.vm.memory_mut().set_number(target, 0, value),
            None => Ok(()),
        }
    }

    pub(crate) fn effect_from(&mut self, arg: Option<&ArgValue>) {
        let effect = self.effects.resolve(arg);
        self.start_effect(&effect);
    }

    pub(crate) fn reset(&mut self) {
        self.clear_state();
        self.redraw_all();
        self.lua.forget_interrupted();
        self.plan_lua("reset", Purpose::Reset, Vec::new());
    }

    /// Puts everything that is not a setting back to its start, but does not show it yet.
    pub(crate) fn clear_state(&mut self) {
        self.close_csv();
        self.effect_skip = true;
        self.set_background(b"black");
        self.scene.sprites.clear();
        self.remove_layer_sprites(|_| true);
        self.scene.extended_sprites.clear();
        self.scene.bars.clear();
        self.scene.numbers.clear();
        self.saving.bars.clear();
        self.saving.numbers.clear();
        self.scene.negative = None;
        self.scene.monochrome = None;
        self.portraits = [const { None }; 3];
        self.portrait_order = vec![2, 1, 0];
        self.update_portraits();
        self.buttons.clear();
        self.button_image = None;
        self.choices = None;
        self.window_hiding = 1;
        self.text_shown = false;
        self.skipping = false;
        self.reset_text();
        self.saving.pages.clear();
        self.extras.forget_tags();
        self.saving.page_is_new = true;
        self.requests.extend(self.sounds.stop_requests());
        self.sounds = Sounds::default();
    }

    pub(crate) fn set_bar(&mut self, number: i32, bar: Bar) {
        let Some(key) = u32::try_from(number).ok().filter(|&n| n < MAX_BARS) else {
            return;
        };
        let length = i64::from(bar.width) * i64::from(bar.value) / i64::from(bar.max.max(1));
        let length = length.clamp(0, self.screen.width().into()) as u32;
        let height = bar.height.clamp(0, self.screen.height() as i32) as u32;
        let image = Surface::new(length, height, 0xff00_0000 | hex(bar.color));
        let mut sprite = Sprite::from_premultiplied(image, still(1), self.now);
        (sprite.x, sprite.y) = (bar.x, bar.y);
        self.scene.bars.insert(key, sprite);
        self.saving.bars.insert(key, bar);
    }

    pub(crate) fn set_number(&mut self, place: i32, number: Number) {
        let Some(key) = u32::try_from(place).ok().filter(|&n| n < MAX_BARS) else {
            return;
        };
        // Three full-width characters, with the last digits of a longer number left out.
        let text: String = format!("{:>3}", number.value)
            .chars()
            .take(3)
            .map(|c| match c {
                ' ' => '\u{3000}',
                '-' => '－',
                digit => char::from_u32(digit as u32 + 0xfee0).unwrap_or(digit),
            })
            .collect();
        let text = codec(self.vm.dialect().encoding)
            .encode(&text)
            .0
            .into_owned();
        let style = Style {
            size: number.font_size,
            space: [0, 0],
            shadow: None,
            ..self.text.style().clone()
        };
        let image = (self.text).draw_sprite(&text, &style, &[hex(number.color)], true);
        let mut sprite = Sprite::from_premultiplied(image, still(1), self.now);
        (sprite.x, sprite.y) = (number.x, number.y);
        self.scene.numbers.insert(key, sprite);
        self.saving.numbers.insert(key, number);
    }

    fn load_portrait(&mut self, place: usize, name: &[u8]) {
        let sprite = self.load_image_string(name);
        self.saving.names.portraits[place] = name.to_vec();
        self.portraits[place] = sprite.map(|mut sprite| {
            sprite.x = self.portrait_x[place] - sprite.width() as i32 / 2;
            sprite.y = self.underline - sprite.height() as i32;
            sprite
        });
        self.update_portraits();
    }

    fn load_sprite(&mut self, a: Args<'_>, visible: bool) {
        let number = a.int(0);
        if !(0..MAX_SPRITES).contains(&number) {
            return;
        }
        if self.load_layer_sprite(number as u32, a.bytes(1), visible) {
            self.scene.sprites.remove(&(number as u32));
            let names = &mut self.saving.names.sprites;
            names.insert(number as u32, a.bytes(1).to_vec());
            return;
        }
        let sprite = self.load_image_string(a.bytes(1));
        self.scene.sprites.remove(&(number as u32));
        if let Some(mut sprite) = sprite {
            (sprite.x, sprite.y, sprite.visible) = (a.int(2), a.int(3), visible);
            sprite.opacity = opacity(a.find_int(4));
            self.scene.sprites.insert(number as u32, sprite);
            let names = &mut self.saving.names.sprites;
            names.insert(number as u32, a.bytes(1).to_vec());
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
            let names = &mut self.saving.names.extended_sprites;
            names.insert(number as u32, a.bytes(1).to_vec());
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
            look: Look::Sprite {
                sprite,
                on_enter,
                on_leave: None,
                on_press: None,
            },
        });
    }

    fn wait_for_button(&mut self, command: &str, targets: [Option<VarRef>; 2]) -> Result<()> {
        let any_click = command == "textbtnwait";
        let skips_wait = self.skips.to_page_end && self.text_wait == TextWait::Click;
        let all_keys = command == "bexec";
        // Some scripts wait again and again until the answer is a choice, such as 缘之空. They
        // would never end while the player skips, so the second time is a real wait.
        let place = Some(self.vm.line());
        let is_again = self.skips.passed_wait == place;
        self.skips.passed_wait = place;
        if (any_click || all_keys) && !is_again && (self.is_skipping() || skips_wait) {
            let by_key = self.control_held && !self.skipping;
            self.extras.set_key(if by_key { b"CTRL" } else { b"SKIP" });
            return self.store_button(&targets, if all_keys { -1 } else { 0 }, all_keys);
        }
        self.skipping = false;
        self.add_link_buttons();
        for button in self.buttons.list.clone() {
            self.show_released(&button.look);
        }
        if let Some(control) = self.buttons.on_leave.clone() {
            self.run_control(&control);
        }
        self.button_wait_start = self.now;
        let mut time = self.button_time.filter(|&t| t > 0);
        // -2 would be the wheel, with which many games open their log.
        let mut late_number = if self.uses_wheel { -5 } else { -2 };
        if any_click && time.is_none() {
            time = self.text_settings.time_for_page();
            late_number = 0;
        }
        self.wait = Wait::Button {
            targets,
            all_keys,
            clears: command == "btnwait",
            deadline: time.map(|t| self.now + t as u64),
            late_number,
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
        let start = self.text.place();
        self.buttons.clear();
        for (i, (text, _)) in choices.items.iter().enumerate() {
            if !text.is_empty() {
                let (area, image) = self.draw_choice(text, None);
                self.buttons.add(Button {
                    number: i as i32 + 1,
                    area,
                    look: Look::Choice(image),
                });
            }
        }
        self.text.locate(Some(start.0), Some(start.1));
        self.choices = Some(choices);
        self.skipping = false;
        self.text_settings.automatic = false;
        self.choice_sound(false);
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
pub(crate) fn place_of(word: &[u8]) -> Option<usize> {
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
