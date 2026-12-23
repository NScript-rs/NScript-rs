// SPDX-License-Identifier: GPL-2.0-or-later

//! Times heavy scenes on the processor and on the graphics card. Run it with `--release`.

use std::{hint::black_box, time::Instant};

use nscript_gpu::{Gpu, GpuCanvas};
use nscript_render::{
    Affine, Animation, BlendMode, Canvas, DecodedImage, LoopMode, Mask, Scene, Sprite, Surface,
    Transition, TransitionKind, Transparency, resize,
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

fn sprite(surface: Surface, x: i32, y: i32) -> Sprite {
    let animation = Animation {
        durations: vec![0],
        loop_mode: LoopMode::Manual,
    };
    let image = DecodedImage {
        surface,
        has_alpha: true,
        palette: Vec::new(),
    };
    let mut sprite = Sprite::new(image, &Transparency::Alpha, None, animation, 0).unwrap();
    (sprite.x, sprite.y) = (x, y);
    sprite
}

fn scenes(width: u32, height: u32) -> Vec<(&'static str, Scene)> {
    let empty = || {
        let mut scene = Scene::new(width, height);
        scene.background = picture(width, height, 1, false);
        scene
    };
    let mut large = empty();
    for i in 0..8 {
        let s = sprite(picture(width, height, i, true), 0, 0);
        large.sprites.insert(i, s);
    }
    let mut small = empty();
    for i in 0..200 {
        let place = |by: u32, size: u32| (i * by % size) as i32;
        let (x, y) = (place(97, width), place(61, height));
        let s = sprite(picture(128, 128, i, true), x, y);
        small.sprites.insert(i, s);
    }
    let mut turned = empty();
    for i in 0..4 {
        let (x, y) = (width as i32 / 2, height as i32 / 2);
        let mut s = sprite(picture(width, height, i, true), x, y);
        s.affine = Some(Affine {
            scale_x: 110,
            scale_y: 110,
            rotation: 10 * (i as i32 + 1),
            blend: BlendMode::Normal,
        });
        turned.extended_sprites.insert(i, s);
    }
    let mut monochrome = empty();
    monochrome.monochrome = Some([255, 200, 150]);
    vec![
        ("background alone", empty()),
        ("8 full-screen sprites", large),
        ("200 sprites of 128x128", small),
        ("4 full-screen rotated and scaled sprites", turned),
        ("monochrome", monochrome),
    ]
}

/// The median time of a frame in milliseconds.
fn time(mut frame: impl FnMut()) -> f64 {
    let mut times: Vec<_> = (0..15)
        .map(|_| {
            let start = Instant::now();
            frame();
            start.elapsed()
        })
        .collect();
    times.sort();
    times[7].as_secs_f64() * 1000.0
}

/// Times everything on one kind of canvas. `finish` waits until the drawing is done.
fn run<C: Canvas>(
    size: (u32, u32),
    canvas: impl Fn(&Surface) -> C,
    finish: impl Fn(),
) -> Vec<(&'static str, f64)> {
    let (width, height) = size;
    let from = canvas(&picture(width, height, 1, false));
    let to = canvas(&picture(width, height, 2, false));
    let mask = picture(width, height, 3, false);
    let mut screen = from.clone();
    let area = screen.rect();
    let mut times = Vec::new();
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
        let frame = || {
            transition.draw(&mut screen, &from, &to, 400, 1000);
            finish();
        };
        times.push((name, time(frame)));
    }
    for (name, scene) in scenes(width, height) {
        let frame = || {
            scene.draw(&mut screen, area);
            finish();
        };
        times.push((name, time(frame)));
    }
    times
}

fn main() {
    let gpu = Gpu::new(true);
    match &gpu {
        Ok(gpu) => println!("Graphics card: {}", gpu.name()),
        Err(e) => println!("No graphics card: {e}"),
    }
    println!("Milliseconds per frame, processor and card");
    for size in [(1280, 720), (1920, 1080)] {
        println!("{}x{}", size.0, size.1);
        let memory = run(size, Surface::clone, || {});
        let card = gpu.as_ref().ok().map(|gpu| {
            let canvas = |s: &Surface| GpuCanvas::from_surface(gpu, s);
            run(size, canvas, || gpu.wait())
        });
        for (i, (name, ms)) in memory.iter().enumerate() {
            let card = card.as_ref().map_or(f64::NAN, |c| c[i].1);
            println!("  {name:<42} {ms:7.2} {card:7.2}");
        }
        let picture = picture(size.0, size.1, 1, false);
        for (w, h) in [(1920, 1080), (2560, 1440), (3840, 2160)] {
            if w > size.0 {
                let ms = time(|| {
                    black_box(resize(&picture, w, h));
                });
                println!("  {:<42} {ms:7.2}", format!("enlarging to {w}x{h}"));
            }
        }
    }
}
