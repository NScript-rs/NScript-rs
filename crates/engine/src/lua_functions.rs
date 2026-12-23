// SPDX-License-Identifier: GPL-2.0-or-later

//! The functions that Lua scripts call. NaokiTakahashi's description of NSLua says what they
//! do. Most stand for a command, as in LUAHandler.cpp of ogapee's ONScripter, Copyright (c)
//! 2001-2020 Ogapee.

use nscript_lua::Value;
use nscript_render::BlendMode;
use nscript_script::{ArgValue, Env, IntArg, Source, StrArg, VarRef};
use nscript_vm::{Error, Event, Result};

use crate::{
    Assets, Engine, Key,
    lua::{Purpose, State},
};

/// After so many questions for the time without a wait, the script is waiting for time to pass.
const TIMER_LIMIT: u32 = 200;

/// What a script passed. Missing values are 0 or empty.
#[derive(Clone, Copy)]
pub(crate) struct Values<'a>(pub &'a [Value]);

impl<'a> Values<'a> {
    pub fn number(self, i: usize) -> f64 {
        match self.0.get(i) {
            Some(Value::Number(n)) => *n,
            // Lua turns text into numbers where it needs one.
            Some(Value::Str(text)) => {
                let text = std::str::from_utf8(text).ok();
                text.and_then(|t| t.trim().parse().ok()).unwrap_or(0.0)
            }
            Some(Value::Bool(true)) => 1.0,
            _ => 0.0,
        }
    }

    pub fn int(self, i: usize) -> i32 {
        // NSLua rounds, and does not cut off.
        self.number(i).round() as i32
    }

    pub fn is_true(self, i: usize) -> bool {
        self.0.get(i).is_some_and(Value::is_true)
    }

    pub fn has(self, i: usize) -> bool {
        self.0.get(i).is_some_and(|value| *value != Value::Nil)
    }

    pub fn text(self, i: usize) -> Vec<u8> {
        match self.0.get(i) {
            Some(Value::Str(text)) => text.clone(),
            Some(Value::Number(n)) => n.to_string().into_bytes(),
            _ => Vec::new(),
        }
    }
}

pub(crate) fn int(value: i32) -> ArgValue {
    ArgValue::Int(IntArg {
        value,
        source: Source::Const,
    })
}

pub(crate) fn text(value: Vec<u8>) -> ArgValue {
    ArgValue::Str(StrArg {
        value,
        source: Source::Const,
    })
}

fn numbers(values: impl IntoIterator<Item = i32>) -> Option<State> {
    let values = values.into_iter().map(|n| Value::Number(n.into()));
    Some(State::Answer(values.collect()))
}

fn boolean(value: bool) -> Option<State> {
    Some(State::Answer(vec![Value::Bool(value)]))
}

fn string(text: Vec<u8>) -> Option<State> {
    Some(State::Answer(vec![Value::Str(text)]))
}

/// 0 to -10000, in hundredths of a decibel, as a volume in percent. ONScripter counts evenly.
fn percent(volume: i32) -> i32 {
    (volume.clamp(-10_000, 0) + 10_000) / 100
}

fn key(name: &[u8]) -> Option<Key> {
    let name = name.to_ascii_uppercase();
    Some(match name.as_slice() {
        b"ESC" => Key::Escape,
        b"SPACE" | b" " => Key::Space,
        b"RETURN" | b"ENTER" => Key::Enter,
        b"UP" => Key::Up,
        b"DOWN" => Key::Down,
        b"LEFT" => Key::Left,
        b"RIGHT" => Key::Right,
        b"PAGEUP" => Key::PageUp,
        b"PAGEDOWN" => Key::PageDown,
        b"SHIFT" => Key::Shift,
        b"TAB" => Key::Tab,
        b"S" => Key::S,
        b"A" => Key::A,
        [digit @ b'0'..=b'9'] => Key::Digit(digit - b'0'),
        [letter @ b'A'..=b'Z'] => Key::Letter(*letter),
        [b'F', number @ ..] => Key::F(std::str::from_utf8(number).ok()?.parse().ok()?),
        _ => return None,
    })
}

impl Engine {
    /// Carries out a command for Lua.
    fn lua_command(&mut self, name: &'static str, args: Vec<ArgValue>) -> Result<()> {
        self.handle(Event::Command { name, args })
    }

    /// `print` with this effect.
    fn lua_print(&mut self, number: i32) -> Result<()> {
        let effect = ArgValue::Effect {
            number,
            duration: None,
            mask: None,
        };
        self.lua_command("print", vec![effect])
    }

    /// Carries out a function of the engine. `None` is a function without a result.
    pub(crate) fn lua_function(&mut self, name: &str, args: &[Value]) -> Result<Option<State>> {
        let a = Values(args);
        let answer = match name {
            "read" => match self.files.read(&a.text(0)) {
                Some(data) => string(data),
                None => None,
            },
            "write" => {
                self.write_file(&a.text(0), &a.text(1));
                None
            }

            "NSCheckComma" => boolean(self.lua_arguments().starts_with(b",")),
            "NSPopComma" => {
                if !self.lua_arguments().starts_with(b",") {
                    return Err(Error::Lua("there is no comma".into()));
                }
                self.skip_lua_arguments(1);
                None
            }
            "NSPopInt" => {
                let (value, used) = self.vm.evaluate_int(self.lua_argument()?)?;
                self.skip_lua_arguments(used);
                numbers([value])
            }
            "NSPopStr" => {
                let (value, used) = self.vm.evaluate_str(self.lua_argument()?)?;
                self.skip_lua_arguments(used);
                string(value)
            }
            "NSPopIntRef" | "NSPopStrRef" => {
                let (var, used) = self.vm.evaluate_var(self.lua_argument()?)?;
                let number = match var {
                    Some(VarRef::Int(n)) if name == "NSPopIntRef" => n,
                    Some(VarRef::Str(n)) if name == "NSPopStrRef" => n,
                    _ => return Err(Error::Lua("there is no such variable".into())),
                };
                self.skip_lua_arguments(used);
                numbers([number])
            }
            "NSPopLabel" | "NSPopID" => {
                let (word, used) = self.vm.evaluate_name(self.lua_argument()?)?;
                if name == "NSPopLabel" && !word.starts_with(b"*") {
                    return Err(Error::Lua("there is no label".into()));
                }
                self.skip_lua_arguments(used);
                // The label comes without its star.
                string(match name {
                    "NSPopLabel" => word[1..].to_vec(),
                    _ => word,
                })
            }

            "NSSetIntValue" => {
                self.vm.memory_mut().set_int(a.int(0), a.int(1));
                None
            }
            "NSSetStrValue" => {
                self.vm.memory_mut().set_str(a.int(0), a.text(1))?;
                None
            }
            "NSGetIntValue" => numbers([self.vm.memory().int(a.int(0))]),
            "NSGetStrValue" => string(self.vm.memory().str(a.int(0)).to_vec()),

            "NSExec" => Some(State::Commands(a.text(0).into(), 0)),
            "NSGoto" => {
                self.vm.goto(&a.text(0))?;
                None
            }
            "NSGosub" => {
                self.vm.gosub(&a.text(0))?;
                None
            }
            "NSReturn" => {
                self.vm.leave_subroutine()?;
                None
            }

            "NSDoEvents" => {
                self.pause(Some(1), false);
                boolean(false)
            }
            "NSSleep" => {
                self.pause(Some(a.int(0)), false);
                None
            }
            "NSClick" => {
                self.lua_command("click", Vec::new())?;
                None
            }
            "NSOkBox" => {
                self.lua_command("mesbox", vec![text(a.text(0)), text(a.text(1))])?;
                None
            }
            "NSYesNoBox" => {
                self.lua.yes = false;
                // The menu keeps the answer for Lua, too.
                self.ask_for_lua(a.text(0));
                Some(State::PlayersAnswer)
            }
            "NSEnd" => {
                self.end_game();
                None
            }
            "NSSystemCall" => {
                self.lua_system_call(&a.text(0))?;
                None
            }

            "NSTimer" => {
                let (time, count) = self.lua.timer;
                self.lua.timer = match time == self.now {
                    true => (time, count + 1),
                    false => (self.now, 0),
                };
                if self.lua.timer.1 >= TIMER_LIMIT {
                    self.pause(Some(1), false);
                }
                Some(State::Answer(vec![Value::Number(self.now as f64)]))
            }
            "NSLuaAnimationInterval" => {
                self.lua.interval = a.int(0).max(1) as u64;
                None
            }
            "NSLuaAnimationMode" => {
                self.lua.animates = a.is_true(0);
                self.lua.next_animation = self.now + self.lua.interval;
                None
            }
            "NSExecAnimation" => {
                if !self.is_in_lua_animation() {
                    self.plan_lua("animation", Purpose::Animation, Vec::new());
                }
                None
            }

            "NSGetWindowSize" => {
                numbers([self.screen.width(), self.screen.height()].map(|n| n as i32))
            }
            "NSGetSkip" => numbers([match (self.is_skipping(), self.text_settings.automatic) {
                (true, _) => 1,
                (false, true) => 2,
                (false, false) => 0,
            }]),
            "NSGetMouse" => {
                let (x, y) = (self.pointer.x, self.pointer.y);
                let (width, height) = (self.screen.width() as i32, self.screen.height() as i32);
                match (0..width).contains(&x) && (0..height).contains(&y) {
                    true => numbers([x, y]),
                    false => numbers([-1, -1]),
                }
            }
            "NSGetClick" => {
                let inputs = &mut self.lua.inputs;
                let right = std::mem::take(&mut inputs.right);
                Some(State::Answer(vec![
                    Value::Bool(std::mem::take(&mut inputs.left)),
                    Value::Bool(right),
                    Value::Number(std::mem::take(&mut inputs.wheel).into()),
                    Value::Bool(std::mem::take(&mut inputs.left_down)),
                    Value::Bool(right),
                ]))
            }
            "NSGetKey" => {
                let name = a.text(0);
                boolean(match key(&name) {
                    Some(key) => self.lua.inputs.take_key(key),
                    None => name.eq_ignore_ascii_case(b"CTRL") && self.control_held,
                })
            }
            "NSGetFileInfo" => {
                // Where a file lies in an archive is of no use without the archive.
                let name = a.text(0);
                let is_there = self.files.read(&name).is_some();
                is_there.then(|| {
                    let zero = Value::Number(0.0);
                    State::Answer(vec![Value::Str(name), zero.clone(), zero])
                })
            }
            // `NSUpdate` draws everything.
            "NSInvalidate" => None,
            "NSUpdate" => {
                self.lua_print(1)?;
                None
            }

            _ if name.starts_with("NSSp") => self.lua_sprite_function(name, a)?,
            _ if name.starts_with("NSOgg") => self.lua_sound_function(name, a)?,
            _ if name.starts_with("NSD") => self.lua_draw_function(name, a)?,
            _ => return Err(Error::Lua("unknown function".into())),
        };
        Ok(answer)
    }

    /// What the function has not read of its arguments.
    fn lua_arguments(&self) -> &[u8] {
        let call = self.lua.calls.last();
        call.map_or(&[], |call| call.source.trim_ascii_start())
    }

    /// The same, if there is an argument next.
    fn lua_argument(&self) -> Result<&[u8]> {
        match self.lua_arguments() {
            [] | [b',', ..] => Err(Error::Lua("there is no argument".into())),
            rest => Ok(rest),
        }
    }

    fn skip_lua_arguments(&mut self, count: usize) {
        let rest = self.lua_arguments();
        let rest = rest.get(count..).unwrap_or_default().to_vec();
        if let Some(call) = self.lua.calls.last_mut() {
            call.source = rest;
        }
    }

    fn lua_system_call(&mut self, name: &[u8]) -> Result<()> {
        match name {
            b"close" => {
                if self.close() {
                    self.end_game();
                }
            }
            b"end" => self.end_game(),
            b"reset" => {
                self.vm.restart()?;
                self.wait = crate::engine::Wait::Nothing;
                self.reset();
            }
            b"full" => self.lua_command("menu_full", Vec::new())?,
            b"window" => self.lua_command("menu_window", Vec::new())?,
            b"automode" => self.start_automatic(),
            b"skip" => self.start_skipping(),
            b"skipoff" => self.skipping = false,
            _ => self.lua_command("systemcall", vec![ArgValue::Name(name.to_vec())])?,
        }
        Ok(())
    }

    /// Functions about sprites of `lsp`, and of `lsp2` with `NSSp2`.
    fn lua_sprite_function(&mut self, name: &str, a: Values<'_>) -> Result<Option<State>> {
        let number = a.int(0);
        let (is_extended, function) = match name.strip_prefix("NSSp2") {
            Some(function) => (true, function),
            None => (false, name.strip_prefix("NSSp").unwrap_or(name)),
        };
        let sprites = match is_extended {
            true => &self.scene.extended_sprites,
            false => &self.scene.sprites,
        };
        let sprite = u32::try_from(number).ok().and_then(|n| sprites.get(&n));
        let ints = |range: std::ops::RangeInclusive<usize>| range.map(|i| int(a.int(i))).collect();
        match function {
            "Load" => {
                // Out of sight.
                let x = self.screen.width() as i32;
                let mut args = vec![int(number), text(a.text(1))];
                args.extend(match is_extended {
                    true => vec![int(x), int(0), int(0), int(0), int(0)],
                    false => vec![int(x + 1), int(0)],
                });
                self.lua_command(if is_extended { "lsp2" } else { "lsp" }, args)?;
            }
            "Move" if is_extended => {
                self.lua_command("amsp2", ints(0..=6))?;
                let sprite = u32::try_from(number).ok();
                let sprite = sprite.and_then(|n| self.scene.extended_sprites.get_mut(&n));
                if let Some(affine) = sprite.and_then(|sprite| sprite.affine.as_mut()) {
                    affine.blend = match a.int(7) {
                        1 => BlendMode::Add,
                        2 => BlendMode::Subtract,
                        _ => BlendMode::Normal,
                    };
                }
            }
            "Move" => self.lua_command("amsp", ints(0..=3))?,
            "Clear" => {
                let name = if is_extended { "csp2" } else { "csp" };
                self.lua_command(name, vec![int(number)])?;
            }
            "Visible" => {
                let name = if is_extended { "vsp2" } else { "vsp" };
                self.lua_command(name, vec![int(number), int(a.is_true(1).into())])?;
            }
            "Cell" => self.lua_command("cell", ints(0..=1))?,
            "GetInfo" => {
                let size = |s: &nscript_render::Sprite| [s.width(), s.height(), s.cells()];
                return Ok(numbers(sprite.map_or([0; 3], size).map(|n| n as i32)));
            }
            "GetPos" => {
                let Some(sprite) = sprite else {
                    return Ok(numbers(vec![0; if is_extended { 7 } else { 3 }]));
                };
                let mut values = vec![sprite.x, sprite.y];
                if let Some(affine) = sprite.affine.filter(|_| is_extended) {
                    values.extend([affine.scale_x, affine.scale_y, affine.rotation]);
                }
                values.push(sprite.opacity.into());
                if let Some(affine) = sprite.affine.filter(|_| is_extended) {
                    values.push(match affine.blend {
                        BlendMode::Normal => 0,
                        BlendMode::Add => 1,
                        BlendMode::Subtract => 2,
                    });
                }
                return Ok(numbers(values));
            }
            _ => return Err(Error::Lua("unknown function".into())),
        }
        Ok(None)
    }

    fn lua_sound_function(&mut self, name: &str, a: Values<'_>) -> Result<Option<State>> {
        let channel = int(a.int(0));
        match name {
            "NSOggLoad" => self.lua_command("dwaveload", vec![channel, text(a.text(1))])?,
            "NSOggPlay" => {
                let name = match a.is_true(1) {
                    true => "dwaveplayloop",
                    false => "dwaveplay",
                };
                self.lua_command(name, vec![channel])?;
            }
            // The loop starts at the beginning, and not where the script says.
            "NSOggPlay2" => self.lua_command("dwaveplayloop", vec![channel])?,
            "NSOggClose" => self.lua_command("dwavestop", vec![channel])?,
            "NSOggVolume" => {
                self.lua_command("chvol", vec![channel, int(percent(a.int(1)))])?;
            }
            // As in ONScripter this happens at once.
            "NSOggFade" if a.is_true(4) => self.lua_command("dwavestop", vec![channel])?,
            "NSOggFade" => {
                self.lua_command("chvol", vec![channel, int(percent(a.int(2)))])?;
            }
            "NSOggIsPlaying" => return Ok(boolean(self.sounds.channels.contains(&a.int(0)))),
            _ => return Err(Error::Lua("unknown function".into())),
        }
        Ok(None)
    }
}
