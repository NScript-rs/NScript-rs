// SPDX-License-Identifier: GPL-2.0-or-later
// Ported from ONScripter (ONScripter_command.cpp), Copyright (c) 2001-2020 Ogapee. All rights
// reserved.

//! Commands that draw on the screen directly, past the scene, and layers of falling pictures.

use std::collections::BTreeMap;

use nscript_render::{Affine, BlendMode, Rect, Snow, Sprite, Surface, rgb};
use nscript_vm::Result;

use crate::{Engine, args::Args, engine::Wait, images, text::still};

const BLACK: u32 = rgb(0, 0, 0);

/// Drawn pictures that are not on the screen yet, and layers.
#[derive(Default)]
pub(crate) struct Drawing {
    /// What `draw` shows.
    back: Option<Surface>,
    /// Sprites that show a layer (`lsp 5,"*0"`) and are not visible, with their layers. The
    /// scene has the visible ones.
    hidden_layers: BTreeMap<u32, u32>,
    /// The text that a layer answered, for `getret`.
    pub reply: Vec<u8>,
}

impl Engine {
    /// Carries out a command that draws directly or is about layers. Returns whether it is
    /// one.
    pub(crate) fn draw_command(&mut self, name: &str, a: Args<'_>) -> Result<bool> {
        match name {
            "blt" => {
                let numbers = [0, 1, 2, 3, 4, 5, 6, 7].map(|i| a.int(i));
                if let Some(image) = &self.button_image {
                    stretch(&mut self.screen, image, numbers);
                }
            }
            "endroll" => self.start_roll(a),
            // The picture on the screen is already the one that later commands start from.
            "ofscpy" => self.drawing.back = None,
            "drawclear" => self.back().fill_all(BLACK),
            "drawfill" => {
                let color = [0, 1, 2].map(|i| a.int(i) as u8);
                self.back().fill_all(rgb(color[0], color[1], color[2]));
            }
            "draw" => {
                if let Some(back) = &self.drawing.back {
                    self.screen = back.clone();
                }
            }
            "drawsp" | "drawsp2" | "drawsp3" => {
                let sprite = u32::try_from(a.int(0)).ok();
                let sprite = sprite.and_then(|n| self.scene.sprites.get(&n)).cloned();
                if let Some(mut sprite) = sprite {
                    sprite.set_cell(a.int(1));
                    sprite.opacity = a.int(2).clamp(0, 255) as u8;
                    (sprite.x, sprite.y) = (a.int(3), a.int(4));
                    sprite.affine = match name {
                        "drawsp2" => Some(affine(a, 5)),
                        "drawsp3" => Some(from_matrix([5, 6, 7, 8].map(|i| a.int(i)))),
                        _ => None,
                    };
                    self.draw_back(sprite);
                }
            }
            "drawbg" | "drawbg2" => {
                let background = self.scene.background.clone();
                let mut sprite = Sprite::from_premultiplied(background, still(1), self.now);
                if name == "drawbg2" {
                    (sprite.x, sprite.y) = (a.int(0), a.int(1));
                    sprite.affine = Some(affine(a, 2));
                }
                self.draw_back(sprite);
            }
            "drawtext" => {
                let text = self.text_sprite();
                self.draw_back(text);
            }

            "setlayer" => {
                // The path of the plug-in does not matter.
                let plugin = a.bytes(2).to_ascii_lowercase();
                if let (true, Ok(layer)) = (plugin.ends_with(b"snow.dll"), a.int(0).try_into()) {
                    let (width, height) = (self.screen.width(), self.screen.height());
                    let interval = a.int(1).max(0) as u32;
                    let snow = Snow::new(width, height, interval, u64::from(layer) + 1);
                    self.scene.layers.insert(layer, snow);
                }
            }
            "layermessage" => {
                let layer = u32::try_from(a.int(0)).ok();
                if let Some(layer) = layer.and_then(|n| self.scene.layers.get_mut(&n)) {
                    let reply = layer.message(a.bytes(1), &mut |name| {
                        images::load_image(name, &mut self.vm, &mut self.files)
                    });
                    self.result = reply.number;
                    self.drawing.reply = reply.text.unwrap_or_default().into_bytes();
                }
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    fn back(&mut self) -> &mut Surface {
        let screen = &self.screen;
        self.drawing.back.get_or_insert_with(|| screen.clone())
    }

    fn draw_back(&mut self, sprite: Sprite) {
        let back = self.back();
        let clip = back.rect();
        sprite.draw(back, clip);
    }

    /// `lsp` with the name of a layer. Returns whether it is one.
    pub(crate) fn load_layer_sprite(&mut self, number: u32, name: &[u8], visible: bool) -> bool {
        self.remove_layer_sprites(|n| n == number);
        let digits = name.strip_prefix(b"*").map(std::str::from_utf8);
        let Some(Some(layer)) = digits.map(|digits| digits.ok()?.trim().parse().ok()) else {
            return false;
        };
        if visible {
            self.scene.layer_sprites.insert(number, layer);
        } else {
            self.drawing.hidden_layers.insert(number, layer);
        }
        true
    }

    pub(crate) fn remove_layer_sprites(&mut self, is_gone: impl Fn(u32) -> bool) {
        self.scene.layer_sprites.retain(|&n, _| !is_gone(n));
        self.drawing.hidden_layers.retain(|&n, _| !is_gone(n));
    }

    /// `vsp` for sprites that show a layer.
    pub(crate) fn show_layer_sprites(&mut self, first: i32, last: i32, visible: bool) {
        let shown = &mut self.scene.layer_sprites;
        let hidden = &mut self.drawing.hidden_layers;
        let (from, to) = if visible {
            (hidden, shown)
        } else {
            (shown, hidden)
        };
        let is_meant = |n: u32| (first..=last).contains(&(n as i32));
        to.extend(from.iter().filter(|(n, _)| is_meant(**n)));
        from.retain(|n, _| !is_meant(*n));
    }

    /// Sprites that show a layer, with their layers and whether they are visible.
    pub(crate) fn layer_sprites(&self) -> impl Iterator<Item = (u32, u32, bool)> {
        let shown = self.scene.layer_sprites.iter();
        let hidden = self.drawing.hidden_layers.iter();
        shown
            .map(|(&n, &layer)| (n, layer, true))
            .chain(hidden.map(|(&n, &layer)| (n, layer, false)))
    }

    fn visible_layers(&self) -> impl Iterator<Item = &Snow> {
        let layers = self.scene.layer_sprites.values();
        layers.filter_map(|layer| self.scene.layers.get(layer))
    }

    /// When a layer moves next.
    pub(crate) fn next_layer_change(&self) -> Option<u64> {
        self.visible_layers().filter_map(Snow::next_change).min()
    }

    /// Moves the visible layers. Returns whether one did.
    pub(crate) fn advance_layers(&mut self) -> bool {
        let mut moved = false;
        for layer in self.scene.layer_sprites.values() {
            if let Some(layer) = self.scene.layers.get_mut(layer) {
                moved |= layer.advance(self.now);
            }
        }
        moved
    }
}

trait FillAll {
    fn fill_all(&mut self, color: u32);
}

impl FillAll for Surface {
    fn fill_all(&mut self, color: u32) {
        self.fill(self.rect(), color);
    }
}

/// Scale and rotation from three arguments.
fn affine(a: Args<'_>, first: usize) -> Affine {
    Affine {
        scale_x: a.int(first),
        scale_y: a.int(first + 1),
        rotation: a.int(first + 2),
        blend: BlendMode::Normal,
    }
}

/// The nearest scale and rotation to a matrix in thousandths. Matrices that also slant lose
/// that.
fn from_matrix([a, b, c, d]: [i32; 4]) -> Affine {
    let [a, b, c, d] = [a, b, c, d].map(|v| f64::from(v) / 10.0);
    let scale_x = a.hypot(c);
    let determinant = a * d - b * c;
    let scale_y = if scale_x > 0.0 {
        determinant / scale_x
    } else {
        0.0
    };
    Affine {
        scale_x: scale_x.round() as i32,
        scale_y: scale_y.round() as i32,
        rotation: (-c).atan2(a).to_degrees().round() as i32,
        blend: BlendMode::Normal,
    }
}

/// `endroll`: a part of the button image that moves down, so that the picture moves up.
pub(crate) struct Roll {
    start: u64,
    /// Place and size on the screen, then the first place in the image.
    numbers: [i32; 6],
    step: i32,
    /// Tenths of a millisecond.
    interval: u64,
    last: u64,
    pub next: u64,
}

impl Engine {
    fn start_roll(&mut self, a: Args<'_>) {
        let step = a.int(8);
        let is_scaled = (a.int(2), a.int(3)) != (a.int(6), a.int(7));
        // Ponscripter's form with a change of size is not used by any known game.
        if self.button_image.is_none() || step < 1 || is_scaled {
            return;
        }
        self.wait = Wait::Roll(Roll {
            start: self.now,
            numbers: [0, 1, 2, 3, 4, 5].map(|i| a.int(i)),
            step,
            interval: a.int(9).max(0) as u64 * step as u64,
            last: (a.int(10) / step).max(0) as u64,
            next: self.now,
        });
    }

    pub(crate) fn advance_roll(&mut self) {
        let is_skipping = self.is_skipping();
        let Wait::Roll(roll) = &mut self.wait else {
            return;
        };
        let elapsed = (self.now - roll.start) * 10;
        let index = elapsed.checked_div(roll.interval).unwrap_or(u64::MAX);
        if index > roll.last || is_skipping {
            self.wait = Wait::Nothing;
            return;
        }
        roll.next = roll.start + ((index + 1) * roll.interval).div_ceil(10);
        let [x, y, w, h, from_x, from_y] = roll.numbers;
        // The first picture is already one step down.
        let moved = (index as i32 + 1).saturating_mul(roll.step);
        if let Some(image) = &self.button_image {
            let part = Rect::new(from_x, from_y.saturating_add(moved), w, h);
            let clip = self.screen.rect();
            self.screen.copy_from(image, part, x, y, clip);
        }
    }
}

/// `blt`: copies a part of an image to a part of the screen, larger or smaller if they differ
/// in size. A negative size turns the picture over. What is outside the image is black, unless
/// the sizes are the same.
fn stretch(screen: &mut Surface, image: &Surface, numbers: [i32; 8]) {
    let [to_x, to_y, to_w, to_h, from_x, from_y, from_w, from_h] = numbers;
    if to_w == from_w && to_h == from_h && to_w > 0 && to_h > 0 {
        let clip = screen.rect();
        let area = Rect::new(from_x, from_y, from_w, from_h);
        return screen.copy_from(image, area, to_x, to_y, clip);
    }
    if [to_w, to_h, from_w, from_h].contains(&0) {
        return;
    }
    // For each pixel of the screen along one direction, where it comes from.
    let sources = |start: i32, size: i32, from: i32, from_size: i32, limit: u32, screen: u32| {
        let pixels = 0..i64::from(screen);
        let pixels = pixels.filter_map(move |at| {
            let distance = at - i64::from(start);
            let is_inside =
                distance * i64::from(size.signum()) >= 0 && distance.abs() < i64::from(size).abs();
            let source = i64::from(from) + i64::from(from_size) * distance / i64::from(size);
            let source = usize::try_from(source).ok().filter(|&s| s < limit as usize);
            is_inside.then_some((at as usize, source))
        });
        pixels.collect::<Vec<_>>()
    };
    let (width, height) = (screen.width(), screen.height());
    let columns = sources(to_x, to_w, from_x, from_w, image.width(), width);
    let rows = sources(to_y, to_h, from_y, from_h, image.height(), height);
    let image_width = image.width() as usize;
    let (source, target) = (image.pixels(), screen.pixels_mut());
    for (y, from_y) in rows {
        let row = &mut target[y * width as usize..][..width as usize];
        for &(x, from_x) in &columns {
            row[x] = match (from_x, from_y) {
                (Some(from_x), Some(from_y)) => source[from_y * image_width + from_x],
                _ => BLACK,
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blt_scales_and_turns() {
        let image = Surface::from_pixels(2, 1, vec![1, 2]).unwrap();
        let row = |numbers| {
            let mut screen = Surface::new(6, 1, 9);
            stretch(&mut screen, &image, numbers);
            screen.pixels().to_vec()
        };
        assert_eq!(row([1, 0, 4, 1, 0, 0, 2, 1]), [9, 1, 1, 2, 2, 9]);
        assert_eq!(row([4, 0, -4, 1, 0, 0, 2, 1]), [9, 2, 2, 1, 1, 9]);
        assert_eq!(row([0, 0, 2, 1, 1, 0, 2, 1]), [2, 9, 9, 9, 9, 9]);
        assert_eq!(row([0, 0, 4, 1, 1, 0, 2, 1]), [2, 2, BLACK, BLACK, 9, 9]);
    }
}
