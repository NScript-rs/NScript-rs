// SPDX-License-Identifier: GPL-2.0-or-later
// Ported from ONScripter-EN (ONScripterLabel_command.cpp), Copyright (c) 2001-2011 Ogapee,
// 2007-2011 "Uncle" Mion Sonozaki and others. All rights reserved.

//! Text buttons: `<3text>` in the message window is a link. The next wait for a button offers
//! the links of the page as buttons.

use std::collections::HashMap;

use nscript_render::Sprite;
use nscript_vm::Result;

use crate::{
    Engine,
    args::Args,
    buttons::{Button, Look},
    text::{hex, still},
};

/// `linkcolor` before the script changes it: without and with the pointer on the link.
const COLORS: [u32; 2] = [0xffff22, 0x88ffff];

pub(crate) struct LinkSettings {
    /// The colour with the pointer on it. The text window knows the other one.
    over_color: u32,
    /// `textbtnoff`: the next wait does not offer them.
    pub off: bool,
    /// `textexbtn`: control strings by number.
    pub controls: HashMap<i32, Vec<u8>>,
}

impl Default for LinkSettings {
    fn default() -> Self {
        Self {
            over_color: COLORS[1],
            off: false,
            controls: HashMap::new(),
        }
    }
}

impl Engine {
    /// Carries out a command about text buttons. Returns whether it is one.
    pub(crate) fn link_command(&mut self, name: &str, a: Args<'_>) -> Result<bool> {
        match name {
            "linkcolor" => {
                if let (Some(off), Some(over)) = (a.color(0), a.color(1)) {
                    self.text.set_link_color(hex(off));
                    self.extras.links.over_color = hex(over);
                }
            }
            "textbtnstart" => self.text.set_first_link(a.int(0)),
            "textbtnoff" => self.extras.links.off = true,
            "textexbtn" => {
                let control = a.bytes(1).to_vec();
                self.extras.links.controls.insert(a.int(0), control);
            }
            "gettextbtnstr" | "gettextbtn" => {
                let number = a.int(1);
                let link = self.text.links().iter().find(|link| link.number == number);
                let text = link.map(|link| link.text.clone());
                self.store_str(a.target(0), text.unwrap_or_default())?;
            }
            "erasetextbtn" => {
                let button = self.buttons.over.and_then(|i| self.buttons.list.get(i));
                if let Some(Look::Link { image, .. }) = button.map(|b| &b.look) {
                    let area = crate::engine::area_of(image);
                    self.buttons.over = None;
                    self.redraw(area);
                }
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    /// Offers the links of the page as buttons, if it is on the screen.
    pub(crate) fn add_link_buttons(&mut self) {
        self.buttons.remove_links();
        if self.extras.links.off || !self.text_shown {
            return;
        }
        for index in 0..self.text.links().len() {
            let color = self.extras.links.over_color;
            let Some((area, image)) = self.text.draw_link(index, color) else {
                continue;
            };
            let mut image = Sprite::from_premultiplied(image, still(1), self.now);
            (image.x, image.y) = (area.x, area.y);
            let link = &self.text.links()[index];
            let number = link.number;
            for area in link.areas.clone() {
                let on_enter = self.extras.links.controls.get(&number).cloned();
                self.buttons.add(Button {
                    number,
                    area,
                    look: Look::Link {
                        image: image.clone(),
                        on_enter,
                    },
                });
            }
        }
    }

    /// The text of the page is gone.
    pub(crate) fn forget_links(&mut self) {
        self.buttons.remove_links();
        self.extras.links.controls.clear();
    }

    pub(crate) fn reset_links(&mut self) {
        self.text.set_link_color(COLORS[0]);
        self.text.set_first_link(1);
    }
}
