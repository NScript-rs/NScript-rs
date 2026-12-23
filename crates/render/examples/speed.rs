// SPDX-License-Identifier: GPL-2.0-or-later

//! Times heavy scenes. Run it with `--release`.

use std::{hint::black_box, time::Instant};

use nscript_render::{
    Affine, Animation, BlendMode, DecodedImage, LoopMode, Mask, Scene, Sprite, Surface, Transition,
    TransitionKind, Transparency, resize,
};

fn picture(width: u32, height: u32, seed: u32, alpha: bool) -> Surface {
    let mut state = seed;
    let pixels = (0..width * height)
        .map(|i| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let alpha = if alpha { i % width * 255 / width } else { 255 };
            state >> 8 | alpha << 24
        })
        .collect();
    Surface::from_pixels(width, height, pixels).unwrap()
}

fn sprite(image: Surface, x: i32, y: i32) -> Sprite {
    let animation = Animation {
        durations: vec![0],
        loop_mode: LoopMode::Manual,
    };
    let image = DecodedImage {
        surface: image,
        has_alpha: true,
        palette: Vec::new(),
    };
    let mut sprite = Sprite::new(image, &Transparency::Alpha, None, animation, 0).unwrap();
    (sprite.x, sprite.y) = (x, y);
    sprite
}

/// Prints the median time of a frame.
fn time(name: &str, mut frame: impl FnMut()) {
    let mut times: Vec<_> = (0..15)
        .map(|_| {
            let start = Instant::now();
            frame();
            start.elapsed()
        })
        .collect();
    times.sort();
    println!("  {name:<44} {:7.2} ms", times[7].as_secs_f64() * 1000.0);
}

fn main() {
    for (width, height) in [(640, 480), (1280, 720), (1920, 1080)] {
        println!("{width}x{height}");
        let (from, to) = (
            picture(width, height, 1, false),
            picture(width, height, 2, false),
        );
        let mask = picture(width, height, 3, false);
        let mut screen = from.clone();
        let area = screen.rect();

        for (name, kind) in [
            ("crossfade", TransitionKind::Crossfade),
            ("mask fade", TransitionKind::MaskFade),
            ("mask crossfade", TransitionKind::MaskCrossfade),
            ("scroll", TransitionKind::ScrollLeft),
        ] {
            let transition = Transition {
                kind,
                mask: Some(Mask(&mask)),
                area,
            };
            time(name, || {
                transition.draw(&mut screen, &from, &to, 400, 1000);
            });
        }

        let mut scene = Scene::new(width, height);
        scene.background = from.clone();
        time("background alone", || scene.draw(&mut screen, area));
        for i in 0..8 {
            scene
                .sprites
                .insert(i, sprite(picture(width, height, i, true), 0, 0));
        }
        time("8 full-screen sprites", || scene.draw(&mut screen, area));
        scene.sprites.clear();
        for i in 0..200 {
            let place = |by: u32, size: u32| (i * by % size) as i32;
            let s = sprite(
                picture(128, 128, i, true),
                place(97, width),
                place(61, height),
            );
            scene.sprites.insert(i, s);
        }
        time("200 sprites of 128x128", || scene.draw(&mut screen, area));
        scene.sprites.clear();
        for i in 0..4 {
            let mut s = sprite(
                picture(width, height, i, true),
                width as i32 / 2,
                height as i32 / 2,
            );
            s.affine = Some(Affine {
                scale_x: 110,
                scale_y: 110,
                rotation: 10 * (i as i32 + 1),
                blend: BlendMode::Normal,
            });
            scene.extended_sprites.insert(i, s);
        }
        time("4 full-screen rotated and scaled sprites", || {
            scene.draw(&mut screen, area)
        });
        scene.extended_sprites.clear();
        scene.monochrome = Some([255, 200, 150]);
        time("monochrome", || scene.draw(&mut screen, area));

        for (w, h) in [(1920, 1080), (2560, 1440), (3840, 2160)] {
            if w > width {
                time(&format!("enlarging to a {w}x{h} window"), || {
                    black_box(resize(&from, w, h));
                });
            }
        }
    }
}
