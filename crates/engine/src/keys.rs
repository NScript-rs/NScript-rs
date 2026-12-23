// SPDX-License-Identifier: GPL-2.0-or-later
// Ported from ONScripter (ONScripter_command.cpp, ONScripter_event.cpp), Copyright (c)
// 2001-2023 Ogapee. All rights reserved.

//! Keys that a script asks for while it waits for a button, and the newer buttons (`bexec`,
//! `bsp`), which also report the name of the key.

use nscript_script::VarRef;
use nscript_vm::Result;

use crate::{
    Engine, Input, Key,
    args::Args,
    buttons::{Button, Look},
    engine::{Wait, area_of},
};

/// What a script asked for with `getenter` and similar commands.
#[derive(Default)]
pub(crate) struct ButtonKeys {
    enter: bool,
    tab: bool,
    page_up: bool,
    page_down: bool,
    function: bool,
    insert: bool,
    zxc: bool,
    middle_button: bool,
    /// `spclclk`: space presses the button under the pointer.
    space_clicks: bool,
    /// `btndown`: a button counts when the mouse goes down.
    press: bool,
    /// `getmouseover`: these buttons count as soon as the pointer is over them.
    hover: Option<(i32, i32)>,
}

impl Engine {
    /// Carries out a command about keys. Returns whether it is one.
    pub(crate) fn key_command(&mut self, name: &str, a: Args<'_>) -> Result<bool> {
        let keys = &mut self.extras.keys;
        match name {
            "getenter" => keys.enter = true,
            "gettab" => keys.tab = true,
            "getpage" => (keys.page_up, keys.page_down) = (true, true),
            "getpageup" => keys.page_up = true,
            "getfunction" => keys.function = true,
            "getinsert" => keys.insert = true,
            "getzxc" => keys.zxc = true,
            "getmclick" => keys.middle_button = true,
            "spclclk" => keys.space_clicks = true,
            "btndown" => keys.press = a.int(0) == 1,
            "bdown" => keys.press = true,
            "getmouseover" => keys.hover = (a.len() > 1).then(|| (a.int(0), a.int(1))),
            "checkkey" => {
                let is_same = self.extras.last_key == a.bytes(1);
                self.store(a.target(0), is_same.into())?;
            }
            "bsp" => self.add_new_button(a),
            _ => return Ok(false),
        }
        Ok(true)
    }

    /// `bsp`: a sprite as a button with the same number. Its control strings are for when the
    /// pointer is elsewhere, when it is on the button, and for a press.
    fn add_new_button(&mut self, a: Args<'_>) {
        let number = a.int(0);
        let sprite = number as u32;
        let Some(image) = self.scene.sprites.get(&sprite) else {
            return;
        };
        let area = area_of(image);
        let control = |i| (a.len() > i).then(|| a.bytes(i).to_vec());
        self.buttons.add(Button {
            number,
            area,
            look: Look::Sprite {
                sprite,
                on_leave: control(1),
                on_enter: control(2),
                on_press: control(3),
            },
        });
    }

    /// Shows a button as it looks without the pointer.
    pub(crate) fn show_released(&mut self, look: &Look) {
        match look {
            Look::Sprite {
                on_leave: Some(control),
                ..
            } => self.run_control(control),
            Look::Sprite { sprite, .. } => self.show_cell(*sprite, 0),
            _ => {}
        }
    }

    /// Stores what ended a wait for a button.
    pub(crate) fn store_button(
        &mut self,
        targets: &[Option<VarRef>; 2],
        number: i32,
        all_keys: bool,
    ) -> Result<()> {
        for target in targets.iter().flatten() {
            match target {
                VarRef::Str(n) if all_keys => {
                    let name = self.extras.last_key.clone();
                    self.vm.memory_mut().set_str(*n, name)?;
                }
                _ if all_keys => self.store(Some(target), number.max(-1))?,
                _ => self.store(Some(target), number)?,
            }
        }
        Ok(())
    }

    /// Input that only some commands ask for. Returns whether it is used up.
    pub(crate) fn extra_input(&mut self, input: Input) -> bool {
        let (waits, all_keys) = match self.wait {
            Wait::Button { all_keys, .. } => (true, all_keys),
            _ => (false, false),
        };
        match input {
            Input::MouseDown => {
                self.extras.held = true;
                if waits && self.extras.keys.press {
                    self.press_under_pointer(b"LCLICK");
                }
                return true;
            }
            Input::Move { x, y } if waits => {
                (self.pointer.x, self.pointer.y) = (x, y);
                self.update_hover();
                let over = self.button_over();
                // A drag reports every movement.
                if self.extras.held && self.extras.keys.press {
                    self.press_under_pointer(b"LCLICK");
                } else if let (Some(n), Some((first, last))) = (over, self.extras.keys.hover)
                    && (first..=last).contains(&n)
                {
                    self.press_button(n);
                }
                return true;
            }
            Input::Click => self.extras.held = false,
            _ => {}
        }
        if self.text_settings.automatic {
            return false;
        }
        // These names stay for `checkkey` after waits in the text, too.
        let in_text = matches!(self.wait, Wait::TextClick { .. });
        match input {
            Input::RightClick if waits || in_text => self.extras.set_key(b"RCLICK"),
            Input::Click if in_text => self.extras.set_key(b"LCLICK"),
            Input::WheelUp if in_text => self.extras.set_key(b"WHEELUP"),
            Input::WheelDown if in_text => self.extras.set_key(b"WHEELDOWN"),
            Input::Skip(true) => self.extras.set_key(b"CTRL"),
            _ => {}
        }
        if !waits {
            return false;
        }

        let keys = &self.extras.keys;
        let (wheel, escape) = (self.uses_wheel, self.uses_escape);
        let (number, name) = match input {
            Input::Click => return self.press_under_pointer(b"LCLICK"),
            Input::Press(Key::Enter) if !keys.enter => {
                return self.press_under_pointer(b"RETURN");
            }
            Input::Press(Key::Space) if keys.space_clicks => {
                return self.press_under_pointer(b"RETURN");
            }
            Input::Press(Key::Space) if escape => (-11, None),
            Input::Press(Key::Space) => (if all_keys { -1 } else { 0 }, Some("SPACE")),
            Input::Press(Key::Enter) => (-19, None),
            Input::Press(Key::Tab) if keys.tab => (-20, None),
            Input::Press(Key::PageUp) if keys.page_up || all_keys => (-12, Some("PAGEUP")),
            Input::Press(Key::PageDown) if keys.page_down || all_keys => (-13, Some("PAGEDOWN")),
            Input::Press(Key::F(n @ 1..=12)) if keys.function || all_keys => {
                let name = format!("F{n}");
                self.extras.set_key(name.as_bytes());
                (-20 - i32::from(n), None)
            }
            Input::Press(Key::Insert) if keys.insert => (-50, None),
            Input::Press(Key::Letter(b'Z')) if keys.zxc => (-51, None),
            Input::Press(Key::Letter(b'X')) if keys.zxc => (-52, None),
            Input::Press(Key::Letter(b'C')) if keys.zxc => (-53, None),
            Input::MiddleClick if keys.middle_button || all_keys => (-70, Some("MCLICK")),
            Input::WheelUp if wheel || all_keys => (-2, Some("WHEELUP")),
            Input::WheelDown if wheel || all_keys => (-3, Some("WHEELDOWN")),
            Input::Press(Key::Left) if wheel && !self.uses_cursor => (-2, Some("WHEELUP")),
            Input::Press(Key::Right) if wheel && !self.uses_cursor => (-3, Some("WHEELDOWN")),
            Input::Press(Key::Up) if self.uses_cursor => (-40, Some("UP")),
            Input::Press(Key::Right) if self.uses_cursor => (-41, Some("RIGHT")),
            Input::Press(Key::Down) if self.uses_cursor => (-42, Some("DOWN")),
            Input::Press(Key::Left) if self.uses_cursor => (-43, Some("LEFT")),
            Input::Press(Key::Escape) if !escape => {
                self.extras.set_key(b"RCLICK");
                return false;
            }
            Input::Press(key) if all_keys => {
                let name = match key {
                    Key::S => b'S',
                    Key::A => b'A',
                    Key::Letter(letter) => letter,
                    Key::Digit(digit) => b'0' + digit,
                    Key::Shift => {
                        self.extras.set_key(b"SHIFT");
                        self.press_button(-1);
                        return true;
                    }
                    _ => return false,
                };
                self.extras.set_key(&[name]);
                (-1, None)
            }
            Input::Skip(true) if all_keys => (-1, None),
            _ => return false,
        };
        self.control_held |= matches!(input, Input::Skip(true));
        if let Some(name) = name {
            self.extras.set_key(name.as_bytes());
        }
        self.press_button(number);
        true
    }

    /// Number of the button under the pointer.
    fn button_over(&self) -> Option<i32> {
        let i = self.buttons.over?;
        self.buttons.list.get(i).map(|button| button.number)
    }

    /// Ends a wait with the button under the pointer. `name` is for when there is none.
    fn press_under_pointer(&mut self, name: &[u8]) -> bool {
        self.skipping = false;
        let all_keys = matches!(self.wait, Wait::Button { all_keys: true, .. });
        let button = self.buttons.over.and_then(|i| self.buttons.list.get(i));
        let Some(Button { number, look, .. }) = button.cloned() else {
            self.extras.set_key(name);
            self.press_button(if all_keys { -1 } else { 0 });
            return true;
        };
        self.extras.set_key(format!("S{number}").as_bytes());
        if let Look::Sprite {
            sprite, on_press, ..
        } = look
            && all_keys
        {
            match on_press {
                Some(control) => self.run_control(&control),
                None => self.show_cell(sprite, 2),
            }
            self.redraw_all();
        }
        self.press_button(number);
        true
    }
}
