// SPDX-License-Identifier: GPL-2.0-or-later

//! Loading the images that commands name.

use nscript_render::{
    Animation, DecodedImage, LoopMode, Sprite, Surface, TextTag, Transparency, decode_image,
    parse_tag, resize, rgb,
};
use nscript_script::Encoding;
use nscript_text::TextWindow;
use nscript_vm::Vm;

use crate::Assets;

/// Loads an image string such as `":a/3,200,0;x.png"`. `None` if the file is missing or
/// damaged. `text` draws the ones that are made of text.
pub(crate) fn load_sprite(
    name: &[u8],
    default: &Transparency,
    vm: &mut Vm,
    assets: &mut dyn Assets,
    text: &mut TextWindow,
    now: u64,
) -> Option<Sprite> {
    let mut read_int = |bytes: &[u8]| vm.evaluate_int(bytes).unwrap_or((0, bytes.len()));
    let tag = parse_tag(name, default.clone(), &mut read_int);
    if let Some(TextTag { font, mut colors }) = tag.text {
        let mut style = text.style().clone();
        if let Some([width, height, space]) = font {
            (style.size, style.space) = ([width, height], [space, 0]);
        }
        if colors.is_empty() {
            colors.push(0xffffff);
        }
        // A text that starts with a variable is only that variable.
        let variable = tag.name.split(|&b| b == b'+').next();
        let variable = variable.filter(|v| v.starts_with(b"$"));
        let words = match variable.map(|v| vm.evaluate_str(v)) {
            Some(Ok((value, _))) => value,
            _ => tag.name,
        };
        let image = text.draw_sprite(&words, &style, &colors, true);
        let animation = Animation {
            durations: vec![0; colors.len()],
            loop_mode: LoopMode::Manual,
        };
        return Some(Sprite::from_premultiplied(image, animation, now));
    }
    if tag.name.starts_with(b">") {
        return Sprite::rectangle(&tag.name, tag.animation, now);
    }
    let mut image = load_image(&tag.name, vm, assets)?;
    let mut mask = match &tag.transparency {
        Transparency::Mask(Some(file)) => load_image(file, vm, assets).map(|m| m.surface),
        _ => None,
    };
    if tag.mirrored {
        mirror(&mut image.surface);
        mask.iter_mut().for_each(mirror);
    }
    if tag.half_size && vm.header().width == 640 {
        halve(&mut image.surface);
        mask.iter_mut().for_each(halve);
    }
    let mut transparency = &tag.transparency;
    if vm.dialect().is_ponscripter() {
        // An alpha channel that makes nothing transparent does not count, so `:a` then looks
        // for a mask in the right half.
        image.has_alpha &= image.surface.pixels().iter().any(|&p| p >> 24 != 0xff);
        // One that does counts more than the way of transparency, except for a mask file.
        if image.has_alpha && !matches!(transparency, Transparency::Mask(_)) {
            transparency = &Transparency::Alpha;
        }
    } else if image.has_alpha && vm.dialect().encoding == Encoding::Utf8 {
        // ogapee's engine always uses the alpha channel of an image in UTF-8 games.
        transparency = &Transparency::Alpha;
    }
    Sprite::new(image, transparency, mask.as_ref(), tag.animation, now)
}

/// The picture behind everything: a file, a colour name or `#RRGGBB`. A file is centred.
pub(crate) fn load_background(name: &[u8], vm: &mut Vm, assets: &mut dyn Assets) -> Surface {
    let (width, height) = (vm.header().width, vm.header().height);
    let plain = |color| Surface::new(width, height, color);
    match name {
        b"white" => return plain(rgb(255, 255, 255)),
        b"black" => return plain(rgb(0, 0, 0)),
        [b'#', digits @ ..] => {
            let digits = std::str::from_utf8(digits).unwrap_or_default();
            let color = u32::from_str_radix(digits, 16).unwrap_or(0);
            return plain(0xff00_0000 | color);
        }
        _ => {}
    }
    let mut read_int = |bytes: &[u8]| vm.evaluate_int(bytes).unwrap_or((0, bytes.len()));
    let tag = parse_tag(name, Transparency::Copy, &mut read_int);
    let mut screen = plain(rgb(0, 0, 0));
    if tag.name.starts_with(b">") {
        if let Some(mut sprite) = Sprite::rectangle(&tag.name, tag.animation, 0) {
            sprite.x = (width as i32 - sprite.width() as i32) / 2;
            sprite.y = (height as i32 - sprite.height() as i32) / 2;
            let clip = screen.rect();
            sprite.draw(&mut screen, clip);
        }
        return screen;
    }
    if let Some(mut image) = load_image(&tag.name, vm, assets) {
        // The background has no transparency.
        image
            .surface
            .pixels_mut()
            .iter_mut()
            .for_each(|p| *p |= 0xff00_0000);
        let x = (width as i32 - image.surface.width() as i32) / 2;
        let y = (height as i32 - image.surface.height() as i32) / 2;
        let (area, clip) = (image.surface.rect(), screen.rect());
        screen.copy_from(&image.surface, area, x, y, clip);
    }
    screen
}

pub(crate) fn load_image(
    name: &[u8],
    vm: &mut Vm,
    assets: &mut dyn Assets,
) -> Option<DecodedImage> {
    let data = assets.read(name)?;
    vm.memory_mut().log_file(name);
    decode_image(&data).ok()
}

fn mirror(image: &mut Surface) {
    let width = image.width() as usize;
    if width > 0 {
        image
            .pixels_mut()
            .chunks_exact_mut(width)
            .for_each(<[u32]>::reverse);
    }
}

fn halve(image: &mut Surface) {
    *image = resize(
        image,
        (image.width() / 2).max(1),
        (image.height() / 2).max(1),
    );
}
