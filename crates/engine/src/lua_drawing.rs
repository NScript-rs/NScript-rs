// SPDX-License-Identifier: GPL-2.0-or-later

//! Functions with which Lua draws on the screen directly. What they draw stays until a command
//! draws there.

use nscript_render::{
    BlendMode, DecodedImage, Rect, Sprite, Surface, Transparency, parse_tag, rgb,
};
use nscript_text::Style;
use nscript_vm::{Error, Result};

use crate::{
    Engine, effect::Effect, images::load_image, lua::State, lua_functions::Values, text::still,
};

const BLACK: u32 = rgb(0, 0, 0);
/// Largest side of a texture that a script can make without a file.
const MAX_SIDE: i32 = 8192;
/// The functions of DLLs that this engine has by itself: the font of `deffont.dll`.
const NOTHING: f64 = 0.0;
const FONT: f64 = 1.0;

impl Engine {
    pub(crate) fn lua_draw_function(&mut self, name: &str, a: Values<'_>) -> Result<Option<State>> {
        let number = a.int(0);
        match name {
            "NSDClear" => {
                let target = self.lua_target();
                target.fill(target.rect(), BLACK);
            }
            "NSDFill" => {
                let [left, top, right, bottom] = [0, 1, 2, 3].map(|i| a.int(i));
                let [red, green, blue] = [4, 5, 6].map(|i| a.int(i).clamp(0, 255) as u8);
                let area = Rect::new(
                    left,
                    top,
                    right.saturating_sub(left),
                    bottom.saturating_sub(top),
                );
                self.lua_target().fill(area, rgb(red, green, blue));
            }
            "NSDLoad" => self.load_texture(number, &a.text(1))?,
            "NSDDelete" => _ = self.lua.textures.remove(&number),
            "NSDGetSize" => {
                let texture = self.lua.textures.get(&number);
                let size = texture.map_or((0, 0), |t| (t.width(), t.height()));
                let values = [size.0, size.1].map(|n| nscript_lua::Value::Number(n.into()));
                return Ok(Some(State::Answer(values.to_vec())));
            }
            "NSDBlt" => {
                let [x, y, width, height, from_x, from_y] = [1, 2, 3, 4, 5, 6].map(|i| a.int(i));
                if let Some(texture) = self.lua.textures.get(&number).cloned() {
                    let target = self.lua_target();
                    let clip = target.rect();
                    let area = Rect::new(from_x, from_y, width, height);
                    target.copy_from(&texture, area, x, y, clip);
                    // The screen has no holes.
                    let changed = Rect::new(x, y, width, height).intersect(clip);
                    if let Some(changed) = changed {
                        make_solid(target, changed);
                    }
                }
            }
            "NSDSp" | "NSDSpAdd" => {
                let area = Rect::new(a.int(5), a.int(6), a.int(3), a.int(4));
                if let Some(part) = self.texture_part(number, area) {
                    let mut sprite = self.texture_sprite(part);
                    (sprite.x, sprite.y) = (a.int(1), a.int(2));
                    if name == "NSDSpAdd" {
                        sprite.blend = BlendMode::Add;
                    }
                    self.draw_texture(sprite, a.int(7));
                }
            }
            "NSDSp2" | "NSDSp2Add" => {
                let area = Rect::new(a.int(3), a.int(4), a.int(5), a.int(6));
                let part = self.texture_part(number, area);
                let clip = self.lua_target().rect();
                let turned = part.and_then(|part| {
                    let (center, scale) = ([a.int(1), a.int(2)], [a.number(7), a.number(8)]);
                    turn(&part, center, scale, a.number(9), clip)
                });
                if let Some((picture, left, top)) = turned {
                    let mut sprite = self.texture_sprite(picture);
                    (sprite.x, sprite.y) = (left, top);
                    if name == "NSDSp2Add" {
                        sprite.blend = BlendMode::Add;
                    }
                    self.draw_texture(sprite, a.int(10));
                }
            }
            // The screen shows everything anyway.
            "NSDPresent" | "NSDPresentRect" => {}
            "NSDCopyToBg" => {
                self.scene.background = self.lua_target().clone();
                self.portraits = [const { None }; 3];
                self.update_portraits();
            }
            "NSDOffMode" => {
                self.lua.hidden_screen = match a.is_true(0) {
                    true => Some(self.screen.clone()),
                    false => None,
                };
            }
            "NSDTransition" | "NSDTransitionF" => {
                if let Some(picture) = self.lua.hidden_screen.clone() {
                    let effect = Effect {
                        number: a.int(0),
                        duration: a.int(1),
                        mask: a.has(2).then(|| a.text(2)),
                    };
                    self.start_effect_to(&effect, picture);
                }
            }
            "NSDDLL" => {
                let (file, function) = (a.text(0).to_ascii_lowercase(), a.text(1));
                let is_font = file.ends_with(b"deffont.dll") || file.ends_with(b"deffontd.dll");
                let known = if is_font && function == b"Font" {
                    FONT
                } else {
                    NOTHING
                };
                let known = vec![nscript_lua::Value::Number(known)];
                return Ok(Some(State::Answer(known)));
            }
            "NSDCall" => {
                self.load_texture(number, &a.text(1))?;
                if a.number(2) == FONT {
                    self.write_on_texture(number, &a.text(3));
                }
            }
            "NSDSetSprite" => {
                let Ok(sprite) = u32::try_from(number) else {
                    return Ok(None);
                };
                let tag = if a.has(2) { a.text(2) } else { b":a;".to_vec() };
                let vm = &self.vm;
                let mut read = |b: &[u8]| vm.evaluate_int(b).unwrap_or((0, b.len()));
                let tag = parse_tag(&tag, Transparency::Alpha, &mut read);
                let texture = self.lua.textures.get(&a.int(1)).cloned();
                let image = texture.and_then(|surface| {
                    let image = with_alpha(surface);
                    Sprite::new(image, &Transparency::Alpha, None, tag.animation, self.now)
                });
                if let Some(image) = image {
                    // A save cannot name this picture.
                    self.saving.names.sprites.remove(&sprite);
                    self.scene.sprites.insert(sprite, image);
                }
            }
            _ => return Err(Error::Lua("unknown function".into())),
        }
        Ok(None)
    }

    /// Where the functions draw.
    fn lua_target(&mut self) -> &mut Surface {
        match &mut self.lua.hidden_screen {
            Some(hidden) => hidden,
            None => &mut self.screen,
        }
    }

    /// `name` is a file, or `*width,height[,red,green,blue,alpha]`.
    fn load_texture(&mut self, number: i32, name: &[u8]) -> Result<()> {
        let texture = match name {
            [b'*', numbers @ ..] => {
                let numbers = String::from_utf8_lossy(numbers);
                let mut numbers = numbers.split(',').map(|n| n.trim().parse().unwrap_or(0));
                let mut next = || numbers.next().unwrap_or(0);
                let [width, height] = [next(), next()].map(|n: i32| n.clamp(0, MAX_SIDE) as u32);
                let [red, green, blue, alpha] =
                    [next(), next(), next(), next()].map(|n| n.clamp(0, 255) as u32);
                let color = alpha << 24 | red << 16 | green << 8 | blue;
                Some(Surface::new(width, height, color))
            }
            name => load_image(name, &mut self.vm, &mut self.files).map(|image| image.surface),
        };
        match texture {
            Some(texture) => _ = self.lua.textures.insert(number, texture),
            None => {
                let name = self.decode(name);
                return Err(Error::Lua(format!("cannot load {name}")));
            }
        }
        Ok(())
    }

    fn texture_part(&self, number: i32, area: Rect) -> Option<Surface> {
        let texture = self.lua.textures.get(&number)?;
        let area = area.intersect(Rect::new(area.x, area.y, MAX_SIDE, MAX_SIDE))?;
        let mut part = Surface::new(area.w as u32, area.h as u32, 0);
        let clip = part.rect();
        part.copy_from(texture, area, 0, 0, clip);
        Some(part)
    }

    fn texture_sprite(&self, picture: Surface) -> Sprite {
        let picture = with_alpha(picture);
        Sprite::new(picture, &Transparency::Alpha, None, still(1), self.now)
            .expect("a picture with its own alpha is never too narrow")
    }

    fn draw_texture(&mut self, mut sprite: Sprite, alpha: i32) {
        sprite.opacity = alpha.clamp(0, 255) as u8;
        let target = self.lua_target();
        let clip = target.rect();
        sprite.draw(target, clip);
    }

    /// The function `Font` of `deffont.dll`, with `width,height,text`. The width is that of a
    /// half-width character. `%#RRGGBB` changes the colour and `%%` is a `%`.
    fn write_on_texture(&mut self, number: i32, parameters: &[u8]) {
        let mut parts = parameters.splitn(3, |&b| b == b',');
        let mut size = || {
            let part = String::from_utf8_lossy(parts.next().unwrap_or_default());
            part.trim().parse().unwrap_or(0).clamp(1, 512)
        };
        let (width, height): (i32, i32) = (size(), size());
        let style = Style {
            size: [2 * width, height],
            space: [0, 0],
            shadow: None,
            ..self.text.style().clone()
        };
        let encoding = self.vm.dialect().encoding;
        let mut rest = parts.next().unwrap_or_default();
        let mut color = 0xffffff;
        let (mut x, mut y) = (0, 0);
        while let [lead, ..] = rest {
            match rest {
                [b'\n', after @ ..] => {
                    (x, y) = (0, y + height);
                    rest = after;
                    continue;
                }
                [b'%', b'#', after @ ..] => {
                    let (digits, after) = after.split_at(after.len().min(6));
                    let digits = std::str::from_utf8(digits).unwrap_or_default();
                    color = u32::from_str_radix(digits, 16).unwrap_or(color);
                    rest = after;
                    continue;
                }
                [b'%', after @ ..] if after.starts_with(b"%") => rest = after,
                _ => {}
            }
            let (character, after) = rest.split_at(encoding.char_len(*lead).min(rest.len()));
            rest = after;
            // As in the DLL, only ASCII is half as wide.
            let is_half = character.len() == 1;
            let written = self.text.draw_sprite(character, &style, &[color], true);
            if let Some(texture) = self.lua.textures.get_mut(&number) {
                lay_over(texture, &written, x, y);
            }
            x += if is_half { width } else { 2 * width };
        }
    }
}

/// `picture` turned anticlockwise by `degrees` and then enlarged, both around its centre, and the
/// place of its left upper corner. `clip` limits the size.
///
/// The original cuts towards zero on both sides of the centre, so the row and the column there
/// are drawn twice. It differs from `lsp2`, which enlarges first and turns then.
fn turn(
    picture: &Surface,
    center: [i32; 2],
    scale: [f64; 2],
    degrees: f64,
    clip: Rect,
) -> Option<(Surface, i32, i32)> {
    let size = [picture.width(), picture.height()].map(f64::from);
    if scale.contains(&0.0) || size.contains(&0.0) {
        return None;
    }
    let (sin, cos) = degrees.to_radians().sin_cos();
    // One pixel more on each side for the row and the column that are drawn twice.
    let half = size.map(|side| side / 2.0 + 1.0);
    let reach = [
        (half[0] * cos.abs() + half[1] * sin.abs()) * scale[0].abs(),
        (half[0] * sin.abs() + half[1] * cos.abs()) * scale[1].abs(),
    ]
    .map(|reach| reach.ceil() as i32);
    let corner = |axis: usize| center[axis].saturating_sub(reach[axis]);
    let side = |axis: usize| reach[axis].saturating_mul(2);
    let area = Rect::new(corner(0), corner(1), side(0), side(1)).intersect(clip)?;

    let mut turned = Surface::new(area.w as u32, area.h as u32, 0);
    let middle = [picture.width(), picture.height()].map(|side| i64::from(side / 2));
    for (y, row) in (area.y..).zip(turned.pixels_mut().chunks_exact_mut(area.w as usize)) {
        let down = (f64::from(y) - f64::from(center[1]) + 0.5) / scale[1];
        for (x, pixel) in (area.x..).zip(row) {
            let across = (f64::from(x) - f64::from(center[0]) + 0.5) / scale[0];
            let from_x = middle[0] + (across * cos - down * sin) as i64;
            let from_y = middle[1] + (across * sin + down * cos) as i64;
            if let (Ok(from_x), Ok(from_y)) = (u32::try_from(from_x), u32::try_from(from_y))
                && from_x < picture.width()
                && from_y < picture.height()
            {
                *pixel = picture.pixel(from_x, from_y);
            }
        }
    }
    Some((turned, area.x, area.y))
}

fn with_alpha(surface: Surface) -> DecodedImage {
    DecodedImage {
        surface,
        has_alpha: true,
        palette: Vec::new(),
    }
}

fn make_solid(surface: &mut Surface, area: Rect) {
    let width = surface.width() as usize;
    let rows = surface.pixels_mut().chunks_exact_mut(width);
    for row in rows.skip(area.y as usize).take(area.h as usize) {
        let pixels = &mut row[area.x as usize..][..area.w as usize];
        pixels.iter_mut().for_each(|p| *p |= 0xff00_0000);
    }
}

/// Puts text, whose colours are multiplied by alpha, over a picture whose colours are not.
fn lay_over(picture: &mut Surface, text: &Surface, left: i32, top: i32) {
    let (width, text_width) = (picture.width() as usize, text.width() as usize);
    if width == 0 || text_width == 0 {
        return;
    }
    let rows = picture.pixels_mut().chunks_exact_mut(width);
    let rows = rows.skip(top as usize);
    for (row, text_row) in rows.zip(text.pixels().chunks_exact(text_width)) {
        for (below, &above) in row.iter_mut().skip(left as usize).zip(text_row) {
            let rest = 255 - (above >> 24);
            let below_alpha = (*below >> 24) * rest / 255;
            let alpha = (above >> 24) + below_alpha;
            if alpha == 0 {
                continue;
            }
            let channel = |shift: u32| {
                let sum = (above >> shift & 255) * 255 + (*below >> shift & 255) * below_alpha;
                (sum / alpha).min(255) << shift
            };
            *below = alpha << 24 | channel(16) | channel(8) | channel(0);
        }
    }
}
