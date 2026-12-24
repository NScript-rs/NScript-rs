// SPDX-License-Identifier: GPL-2.0-or-later

//! Areas that the player can click.

use nscript_render::{Rect, Sprite};

#[derive(Clone, Debug)]
pub(crate) enum Look {
    /// `spbtn`: the sprite shows its second cell under the pointer. `on_enter` is the control
    /// string of `exbtn`. `bsp` also has one for when the pointer is elsewhere, and one for a
    /// press.
    Sprite {
        sprite: u32,
        on_enter: Option<Vec<u8>>,
        on_leave: Option<Vec<u8>>,
        on_press: Option<Vec<u8>>,
    },
    /// `btn`: this image appears under the pointer.
    Image(Sprite),
    /// Text in the message window. This image of it in another colour appears under the
    /// pointer. `on_enter` is the control string of `textexbtn`.
    Link {
        image: Sprite,
        on_enter: Option<Vec<u8>>,
    },
    /// A choice, which has its own image all the time and a second cell under the pointer.
    Choice(Sprite),
}

#[derive(Clone, Debug)]
pub(crate) struct Button {
    pub number: i32,
    pub area: Rect,
    pub look: Look,
}

/// The buttons on the screen, the newest first. The first one under the pointer counts.
#[derive(Clone, Debug, Default)]
pub(crate) struct Buttons {
    pub list: Vec<Button>,
    /// Position in `list` of the button under the pointer.
    pub over: Option<usize>,
    /// Control string of `exbtn_d`, for when no button is under the pointer.
    pub on_leave: Option<Vec<u8>>,
}

impl Buttons {
    pub fn add(&mut self, button: Button) {
        self.list.insert(0, button);
        self.over = None;
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Removes the buttons of a sprite that is gone.
    pub fn remove_sprite(&mut self, gone: impl Fn(u32) -> bool) {
        self.list
            .retain(|b| !matches!(b.look, Look::Sprite { sprite, .. } if gone(sprite)));
        self.over = None;
    }

    /// Removes the links, but the button under the pointer stays the same.
    pub fn remove_links(&mut self) {
        let is_link = |b: &Button| matches!(b.look, Look::Link { .. });
        let over = self.over.filter(|&i| !self.list.get(i).is_none_or(is_link));
        self.over = over.map(|i| i - self.list[..i].iter().filter(|b| is_link(b)).count());
        self.list.retain(|b| !is_link(b));
    }

    pub fn at(&self, x: i32, y: i32) -> Option<usize> {
        let point = Rect::new(x, y, 1, 1);
        self.list
            .iter()
            .position(|b| b.area.intersect(point).is_some())
    }
}

/// One step of an `exbtn` control string.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Control {
    /// `C1` or `C1-5`: hide these sprites.
    Hide(i32, i32),
    /// `P1` or `P1,2`: show a sprite, at this cell.
    Show(i32, i32),
    /// `S0,(file)`: play a sound on a channel.
    Sound(i32, Vec<u8>),
    /// `M1,20,30`: move a sprite.
    Move(i32, i32, i32),
}

/// Reads an `exbtn` control string. What does not make sense is skipped, as in ONScripter.
pub(crate) fn parse_control(mut text: &[u8]) -> Vec<Control> {
    let mut steps = Vec::new();
    while let Some((&command, rest)) = text.split_first() {
        text = rest;
        match command.to_ascii_uppercase() {
            b'C' => {
                let first = number(&mut text);
                let last = if eat(&mut text, b'-') {
                    number(&mut text)
                } else {
                    first
                };
                steps.push(Control::Hide(first, last));
            }
            b'P' => {
                let sprite = number(&mut text);
                let cell = if eat(&mut text, b',') {
                    number(&mut text)
                } else {
                    0
                };
                steps.push(Control::Show(sprite, cell));
            }
            b'S' => {
                let channel = number(&mut text);
                if eat(&mut text, b',') && eat(&mut text, b'(') {
                    let end = text.iter().position(|&b| b == b')').unwrap_or(text.len());
                    steps.push(Control::Sound(channel, text[..end].to_vec()));
                    text = text.get(end + 1..).unwrap_or_default();
                }
            }
            b'M' => {
                let sprite = number(&mut text);
                if eat(&mut text, b',') {
                    let x = number(&mut text);
                    if eat(&mut text, b',') {
                        steps.push(Control::Move(sprite, x, number(&mut text)));
                    }
                }
            }
            _ => {}
        }
    }
    steps
}

fn eat(text: &mut &[u8], byte: u8) -> bool {
    let found = text.first() == Some(&byte);
    *text = &text[usize::from(found)..];
    found
}

fn number(text: &mut &[u8]) -> i32 {
    let negative = eat(text, b'-');
    let mut value = 0i32;
    while let Some((digit @ b'0'..=b'9', rest)) = text.split_first() {
        value = value
            .saturating_mul(10)
            .saturating_add(i32::from(digit - b'0'));
        *text = rest;
    }
    if negative { -value } else { value }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn control_strings() {
        let steps = parse_control(b"C10-12P3p4,1S1,(a.wav)M5,-6,7xS2");
        assert_eq!(
            steps,
            [
                Control::Hide(10, 12),
                Control::Show(3, 0),
                Control::Show(4, 1),
                Control::Sound(1, b"a.wav".to_vec()),
                Control::Move(5, -6, 7),
            ]
        );
        assert_eq!(
            parse_control(b"S1,(open"),
            [Control::Sound(1, b"open".to_vec())]
        );
        assert_eq!(parse_control(b"P99999999999"), [Control::Show(i32::MAX, 0)]);
    }

    #[test]
    fn the_newest_button_is_on_top() {
        let mut buttons = Buttons::default();
        for number in [1, 2] {
            let area = Rect::new(0, 0, 10 * number, 10);
            buttons.add(Button {
                number,
                area,
                look: Look::Sprite {
                    sprite: 0,
                    on_enter: None,
                    on_leave: None,
                    on_press: None,
                },
            });
        }
        let hit = |x| buttons.at(x, 5).map(|i| buttons.list[i].number);
        assert_eq!([hit(5), hit(15), hit(25)], [Some(2), Some(2), None]);
    }
}
