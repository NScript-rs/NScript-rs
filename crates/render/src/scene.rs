// SPDX-License-Identifier: GPL-2.0-or-later
// Ported from ONScripter (ONScripter_image.cpp), Copyright (c) 2001-2023 Ogapee. All rights
// reserved.

use crate::{Canvas, Filter, Rect, Snow, Sprite, Surface, rgb};
use std::{collections::BTreeMap, ops::RangeBounds};

/// When the `nega` command inverts colours, relative to `monocro`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Negative {
    BeforeMonochrome,
    AfterMonochrome,
}

/// Everything on the screen. In every numbered group, lower numbers are nearer the viewer.
#[derive(Debug, Clone)]
pub struct Scene {
    /// Same size as the screen.
    pub background: Surface,
    /// `lsp` sprites.
    pub sprites: BTreeMap<u32, Sprite>,
    /// `setlayer` effects by layer number. One is drawn only where `layer_sprites` puts it.
    pub layers: BTreeMap<u32, Snow>,
    /// Visible `lsp` sprites showing a layer (the image string `*0` is layer 0), as sprite
    /// number to layer number. The layer covers the screen at that number among `sprites`.
    pub layer_sprites: BTreeMap<u32, u32>,
    /// `lsp2` sprites.
    pub extended_sprites: BTreeMap<u32, Sprite>,
    /// Standing portraits from back to front.
    pub portraits: Vec<Sprite>,
    /// `humanz`: portraits are drawn in front of sprites with a higher number than this.
    pub portrait_depth: u32,
    pub negative: Option<Negative>,
    /// `monocro`: the tint for pure white.
    pub monochrome: Option<[u8; 3]>,
    /// `windowback`: draw the text window behind sprites up to `portrait_depth`.
    pub window_behind_sprites: bool,
    /// Bars, then number displays. Lower keys are drawn first in these two groups.
    pub bars: BTreeMap<u32, Sprite>,
    pub numbers: BTreeMap<u32, Sprite>,
    /// Text window, then the text in it.
    pub window: Option<Window>,
    pub text: Option<Sprite>,
    /// Click-wait cursor, dialog and active button images, from back to front.
    pub overlays: Vec<Sprite>,
    /// `allsphide` and `allsp2hide`.
    pub hide_sprites: bool,
    pub hide_extended_sprites: bool,
}

/// The background of the text window.
#[derive(Debug, Clone)]
pub enum Window {
    /// Darkens the area by multiplying it with a colour.
    Shade {
        area: Rect,
        color: [u8; 3],
    },
    Image(Sprite),
}

/// What `humanz` is before a script sets it.
const DEFAULT_PORTRAIT_DEPTH: u32 = 499;

impl Scene {
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            background: Surface::new(width, height, rgb(0, 0, 0)),
            sprites: BTreeMap::new(),
            layers: BTreeMap::new(),
            layer_sprites: BTreeMap::new(),
            extended_sprites: BTreeMap::new(),
            portraits: Vec::new(),
            portrait_depth: DEFAULT_PORTRAIT_DEPTH,
            negative: None,
            monochrome: None,
            window_behind_sprites: false,
            bars: BTreeMap::new(),
            numbers: BTreeMap::new(),
            window: None,
            text: None,
            overlays: Vec::new(),
            hide_sprites: false,
            hide_extended_sprites: false,
        }
    }

    /// Redraws `clip`. The target must be as large as the background.
    pub fn draw<C: Canvas>(&self, target: &mut C, clip: Rect) {
        let Some(clip) = clip.intersect(target.rect()) else {
            return;
        };
        target.put(&self.background, clip, clip.x, clip.y, clip);

        let depth = self.portrait_depth;
        if !self.hide_sprites {
            self.draw_numbered(target, clip, depth.saturating_add(1)..);
            // `allsphide` hides the portraits too.
            for portrait in self.portraits.iter().filter(|p| p.visible) {
                target.draw_sprite(portrait, clip);
            }
        }
        if self.window_behind_sprites {
            self.draw_filters(target, clip);
            self.draw_extended(target, clip);
            self.draw_window(target, clip);
        }
        if !self.hide_sprites {
            self.draw_numbered(target, clip, ..=depth);
        }
        if !self.window_behind_sprites {
            self.draw_extended(target, clip);
            self.draw_filters(target, clip);
        }
        draw_all(self.bars.iter(), target, clip);
        draw_all(self.numbers.iter(), target, clip);
        if !self.window_behind_sprites {
            self.draw_window(target, clip);
        }
        for overlay in self.overlays.iter().filter(|o| o.visible) {
            target.draw_sprite(overlay, clip);
        }
    }

    /// Draws the sprites and layers with numbers in `range`, the highest number first.
    fn draw_numbered<C: Canvas>(
        &self,
        target: &mut C,
        clip: Rect,
        range: impl RangeBounds<u32> + Clone,
    ) {
        let draw_layer = |target: &mut C, number: &u32| {
            if let Some(layer) = self.layers.get(number) {
                layer.draw(target, clip);
            }
        };
        let mut layers = self.layer_sprites.range(range.clone()).rev().peekable();
        for (&number, sprite) in self.sprites.range(range).rev() {
            while let Some((_, layer)) = layers.next_if(|(at, _)| **at > number) {
                draw_layer(target, layer);
            }
            if sprite.visible {
                target.draw_sprite(sprite, clip);
            }
        }
        for (_, layer) in layers {
            draw_layer(target, layer);
        }
    }

    fn draw_extended<C: Canvas>(&self, target: &mut C, clip: Rect) {
        if !self.hide_extended_sprites {
            draw_all(self.extended_sprites.iter().rev(), target, clip);
        }
    }

    fn draw_filters<C: Canvas>(&self, target: &mut C, clip: Rect) {
        if self.negative == Some(Negative::BeforeMonochrome) {
            target.filter(clip, Filter::Invert);
        }
        if let Some(tint) = self.monochrome {
            target.filter(clip, Filter::Monochrome(tint));
        }
        if self.negative == Some(Negative::AfterMonochrome) {
            target.filter(clip, Filter::Invert);
        }
    }

    fn draw_window<C: Canvas>(&self, target: &mut C, clip: Rect) {
        match &self.window {
            Some(Window::Shade { area, color }) => {
                if let Some(area) = area.intersect(clip) {
                    target.filter(area, Filter::Shade(*color));
                }
            }
            Some(Window::Image(image)) => target.draw_sprite(image, clip),
            None => {}
        }
        if let Some(text) = &self.text {
            target.draw_sprite(text, clip);
        }
    }
}

fn draw_all<'a, C: Canvas>(
    sprites: impl Iterator<Item = (&'a u32, &'a Sprite)>,
    target: &mut C,
    clip: Rect,
) {
    for (_, sprite) in sprites.filter(|(_, s)| s.visible) {
        target.draw_sprite(sprite, clip);
    }
}

pub(crate) fn filter(target: &mut Surface, area: Rect, filter: Filter) {
    let Some(area) = area.intersect(target.rect()) else {
        return;
    };
    match filter {
        Filter::Invert => map_pixels(target, area, |p| p ^ 0x00ff_ffff),
        Filter::Monochrome(tint) => map_pixels(target, area, |p| {
            let [_, r, g, b] = p.to_be_bytes().map(u32::from);
            // As in NScripter 3.07. ONScripter weighs the channels by brightness.
            let grey = (r + g + b) / 3;
            let [r, g, b] = tint.map(|t| (u32::from(t) * grey / 255) as u8);
            rgb(r, g, b)
        }),
        Filter::Shade(color) => map_pixels(target, area, |p| {
            let [_, r, g, b] = p.to_be_bytes();
            let scale = |value: u8, by: u8| (u32::from(value) * u32::from(by) / 255) as u8;
            rgb(scale(r, color[0]), scale(g, color[1]), scale(b, color[2]))
        }),
    }
}

/// Changes every pixel of an area that lies inside the surface.
fn map_pixels(target: &mut Surface, area: Rect, change: impl Fn(u32) -> u32) {
    for y in area.y..area.y + area.h {
        for pixel in target.span_mut(area.x, y, area.w) {
            *pixel = change(*pixel);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Animation, LoopMode};

    /// A one-pixel sprite. Drawing it over anything leaves exactly its colour.
    fn dot(id: u8) -> Sprite {
        let animation = Animation {
            durations: vec![0],
            loop_mode: LoopMode::Manual,
        };
        let name = format!(">1,1,#0000{id:02x}");
        Sprite::rectangle(name.as_bytes(), animation, 0).unwrap()
    }

    /// Removes the topmost thing again and again, which gives the order from front to back.
    fn order(mut scene: Scene) -> Vec<u8> {
        let mut seen = Vec::new();
        loop {
            let mut target = Surface::new(1, 1, 0);
            scene.draw(&mut target, Rect::new(0, 0, 1, 1));
            let top = target.pixel(0, 0) as u8;
            if top == 0 {
                return seen;
            }
            seen.push(top);
            let same = |s: &Sprite| {
                let mut one = Surface::new(1, 1, 0);
                s.draw(&mut one, Rect::new(0, 0, 1, 1));
                one.pixel(0, 0) as u8 == top
            };
            for group in [
                &mut scene.sprites,
                &mut scene.extended_sprites,
                &mut scene.bars,
                &mut scene.numbers,
            ] {
                group.retain(|_, s| !same(s));
            }
            scene.portraits.retain(|s| !same(s));
            scene.overlays.retain(|s| !same(s));
            scene.text = scene.text.filter(|s| !same(s));
            scene.window = scene
                .window
                .filter(|w| !matches!(w, Window::Image(s) if same(s)));
        }
    }

    fn full_scene() -> Scene {
        let mut scene = Scene::new(1, 1);
        scene.portrait_depth = 10;
        scene.sprites = [(999, dot(1)), (11, dot(2)), (10, dot(5)), (0, dot(6))].into();
        scene.portraits = vec![dot(3), dot(4)];
        scene.extended_sprites = [(255, dot(7)), (0, dot(8))].into();
        scene.bars = [(0, dot(9)), (1, dot(10))].into();
        scene.numbers = [(0, dot(11)), (1, dot(12))].into();
        scene.window = Some(Window::Image(dot(13)));
        scene.text = Some(dot(14));
        scene.overlays = vec![dot(15), dot(16)];
        scene
    }

    #[test]
    fn default_order() {
        let front_to_back: Vec<u8> = (1..=16).rev().collect();
        assert_eq!(order(full_scene()), front_to_back);
    }

    #[test]
    fn window_behind_sprites() {
        let mut scene = full_scene();
        scene.window_behind_sprites = true;
        let want = [16, 15, 12, 11, 10, 9, 6, 5, 14, 13, 8, 7, 4, 3, 2, 1];
        assert_eq!(order(scene), want);
    }

    #[test]
    fn hiding() {
        let mut scene = full_scene();
        scene.hide_sprites = true;
        scene.hide_extended_sprites = true;
        assert_eq!(order(scene), [16, 15, 14, 13, 12, 11, 10, 9]);
        let mut scene = full_scene();
        scene.sprites.get_mut(&0).unwrap().visible = false;
        scene.draw(&mut Surface::new(1, 1, 0), Rect::new(5, 5, 1, 1));
        assert!(!order(scene).contains(&6));
    }

    #[test]
    fn filters() {
        let draw = |scene: &Scene| {
            let mut target = Surface::new(2, 1, 0);
            scene.draw(&mut target, Rect::new(0, 0, 1, 1));
            assert_eq!(target.pixel(1, 0), 0, "outside the clip");
            target.pixel(0, 0)
        };
        let mut scene = Scene::new(2, 1);
        scene.background = Surface::new(2, 1, 0xff40_2010);
        scene.negative = Some(Negative::BeforeMonochrome);
        assert_eq!(draw(&scene), 0xffbf_dfef);
        // Grey is (64 + 32 + 16) / 3 = 37, then 128 * 37 / 255 = 18.
        scene.negative = None;
        scene.monochrome = Some([255, 128, 0]);
        assert_eq!(draw(&scene), 0xff25_1200);
        scene.negative = Some(Negative::AfterMonochrome);
        assert_eq!(draw(&scene), 0xffda_edff);

        let mut scene = Scene::new(2, 1);
        scene.background = Surface::new(2, 1, 0xff40_2010);
        scene.window = Some(Window::Shade {
            area: Rect::new(-1, 0, 9, 1),
            color: [0x80, 0xff, 0],
        });
        assert_eq!(draw(&scene), 0xff20_2000);
    }
}
