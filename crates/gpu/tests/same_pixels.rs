// SPDX-License-Identifier: GPL-2.0-or-later

//! Compares the graphics card with drawing in memory. Any driver will do, a software one
//! included. Without one, nothing is tested.

use nscript_gpu::{Gpu, GpuCanvas, GpuError};
use nscript_render::{
    Affine, Animation, BlendMode, Canvas, DecodedImage, Filter, LoopMode, Mask, Negative, Quake,
    Rect, Scene, Sprite, Surface, Transition, TransitionKind, Transparency, Weight, Window,
};

fn gpu() -> Option<Gpu> {
    match Gpu::new(true) {
        Err(GpuError::Unavailable(e)) => {
            eprintln!("skipped: {e}");
            None
        }
        gpu => Some(gpu.unwrap()),
    }
}

struct Random(u64);

impl Random {
    fn next(&mut self) -> u32 {
        // xorshift64*
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        (self.0.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 32) as u32
    }

    fn range(&mut self, from: i32, to: i32) -> i32 {
        from + (self.next() % (to - from) as u32) as i32
    }

    fn pick<T: Copy>(&mut self, from: &[T]) -> T {
        from[self.next() as usize % from.len()]
    }

    fn rect(&mut self, w: i32, h: i32) -> Rect {
        Rect::new(
            self.range(-w, w),
            self.range(-h, h),
            self.range(0, 2 * w),
            self.range(0, 2 * h),
        )
    }

    fn surface(&mut self, width: u32, height: u32) -> Surface {
        let pixels = (0..width * height).map(|_| {
            let alpha = self.pick(&[0, 1, 127, 128, 254, 255, 255]);
            self.next() >> 8 | alpha << 24
        });
        Surface::from_pixels(width, height, pixels.collect()).unwrap()
    }

    fn sprite(&mut self) -> Sprite {
        let animation = Animation {
            durations: vec![0; self.range(1, 4) as usize],
            loop_mode: LoopMode::Manual,
        };
        let (w, h) = (self.range(3, 90) as u32, self.range(1, 70) as u32);
        let surface = self.surface(w, h);
        let mut s = if self.next().is_multiple_of(4) {
            Sprite::from_premultiplied(surface, animation, 0)
        } else {
            let image = DecodedImage {
                surface,
                has_alpha: true,
                palette: Vec::new(),
            };
            Sprite::new(image, &Transparency::Alpha, None, animation, 0).unwrap()
        };
        s.set_cell(self.range(0, 3));
        s.blend = self.pick(&[BlendMode::Normal, BlendMode::Add, BlendMode::Subtract]);
        s.opacity = self.pick(&[0, 1, 127, 254, 255, 255]);
        (s.x, s.y) = (self.range(-60, 150), self.range(-60, 110));
        if self.next().is_multiple_of(16) {
            s.x = self.pick(&[i32::MIN, -1_000_000, 1_000_000, i32::MAX]);
        }
        if self.next().is_multiple_of(2) {
            let mut scale = || match self.next() % 5 {
                0 => self.pick(&[i32::MIN, -100_000, -1, 0, 1, 100_000, i32::MAX]),
                1 => 100,
                _ => self.range(-300, 300),
            };
            s.affine = Some(Affine {
                scale_x: scale(),
                scale_y: scale(),
                rotation: self.pick(&[0, 0, 30, 45, 90, -200, i32::MIN]),
                blend: self.pick(&[BlendMode::Normal, BlendMode::Add, BlendMode::Subtract]),
            });
        }
        s
    }
}

/// The same picture in both places.
struct Pair {
    memory: Surface,
    card: GpuCanvas,
}

impl Pair {
    fn new(gpu: &Gpu, picture: Surface) -> Self {
        Self {
            card: GpuCanvas::from_surface(gpu, &picture),
            memory: picture,
        }
    }

    fn check(&self, what: impl std::fmt::Debug) {
        let card = self.card.read();
        let differs = |(a, b): (&u32, &u32)| a != b;
        let first = self
            .memory
            .pixels()
            .iter()
            .zip(card.pixels())
            .position(differs);
        if let Some(i) = first {
            let width = self.memory.width() as usize;
            let (want, got) = (self.memory.pixels()[i], card.pixels()[i]);
            panic!(
                "{what:?} at {},{}: {got:08x}, not {want:08x}",
                i % width,
                i / width
            );
        }
    }
}

const W: u32 = 101;
const H: u32 = 67;

#[test]
fn sprites() {
    let Some(gpu) = gpu() else { return };
    let mut random = Random(1);
    let picture = random.surface(W, H);
    let mut pair = Pair::new(&gpu, picture);
    for i in 0..600 {
        let sprite = random.sprite();
        let clip = match i % 2 {
            0 => pair.memory.rect(),
            _ => random.rect(W as i32, H as i32),
        };
        sprite.draw(&mut pair.memory, clip);
        pair.card.draw_sprite(&sprite, clip);
        pair.check((i, sprite.x, sprite.y, sprite.affine, sprite.opacity, clip));
    }
    assert_eq!(gpu.failure(), None);
}

/// Every pair of a colour behind and a colour in front, for each kind of blending.
#[test]
fn every_channel_value() {
    let Some(gpu) = gpu() else { return };
    let spread = |i: u32| i | (255 - i) << 8 | (i ^ 0x55) << 16;
    let picture = |f: &dyn Fn(u32, u32) -> u32| {
        let pixels = (0..256).flat_map(|y| (0..256).map(move |x| (x, y)));
        Surface::from_pixels(256, 256, pixels.map(|(x, y)| f(x, y)).collect()).unwrap()
    };
    let behind = picture(&|x, _| 0xff00_0000 | spread(x));
    let once = || Animation {
        durations: vec![0],
        loop_mode: LoopMode::Manual,
    };
    for alpha in [0u32, 1, 2, 63, 127, 128, 200, 254, 255] {
        let front = picture(&|_, y| alpha << 24 | spread(y));
        let mut pair = Pair::new(&gpu, behind.clone());
        let text = Sprite::from_premultiplied(front.clone(), once(), 0);
        text.draw(&mut pair.memory, behind.rect());
        pair.card.draw_sprite(&text, behind.rect());
        pair.check(("premultiplied", alpha));
        let image = DecodedImage {
            surface: front,
            has_alpha: true,
            palette: Vec::new(),
        };
        let mut sprite = Sprite::new(image, &Transparency::Alpha, None, once(), 0).unwrap();
        (sprite.x, sprite.y) = (128, 128);
        for blend in [BlendMode::Normal, BlendMode::Add, BlendMode::Subtract] {
            for opacity in [0, 100, 255] {
                sprite.opacity = opacity;
                sprite.affine = Some(Affine {
                    scale_x: 100,
                    scale_y: 100,
                    rotation: 0,
                    blend,
                });
                let mut pair = Pair::new(&gpu, behind.clone());
                sprite.draw(&mut pair.memory, behind.rect());
                pair.card.draw_sprite(&sprite, behind.rect());
                pair.check((blend, alpha, opacity));
            }
        }
    }
}

#[test]
fn fills_copies_and_filters() {
    let Some(gpu) = gpu() else { return };
    let mut random = Random(2);
    let mut pair = Pair::new(&gpu, random.surface(W, H));
    let other = Pair::new(&gpu, random.surface(70, 90));
    for i in 0..400 {
        let mut rect = || random.rect(W as i32, H as i32);
        let (area, clip) = (rect(), rect());
        let (x, y) = match i % 16 {
            0 => (i32::MIN, i32::MAX),
            _ => (random.range(-70, 100), random.range(-70, 70)),
        };
        let color = random.next();
        let [_, r, g, b] = color.to_be_bytes();
        match i % 6 {
            0 => {
                pair.memory.fill(area, color);
                pair.card.fill(area, color);
            }
            1 => {
                pair.memory.copy_from(&other.memory, area, x, y, clip);
                pair.card.copy_from(&other.card, area, x, y, clip);
            }
            2 => {
                pair.memory.put(&other.memory, area, x, y, clip);
                pair.card.put(&other.memory, area, x, y, clip);
            }
            n => {
                let filter = [
                    Filter::Invert,
                    Filter::Monochrome([r, g, b]),
                    Filter::Shade([r, g, b]),
                ][n - 3];
                pair.memory.filter(area, filter);
                pair.card.filter(area, filter);
            }
        }
        pair.check((i, area, x, y, clip));
    }
    let empty = Surface::new(0, 5, 0);
    pair.card
        .put(&empty, Rect::new(0, 0, 9, 9), 0, 0, clip_all());
    pair.check("empty picture");
}

fn clip_all() -> Rect {
    Rect::new(0, 0, i32::MAX, i32::MAX)
}

#[test]
fn transitions_and_shakes() {
    let Some(gpu) = gpu() else { return };
    let mut random = Random(3);
    // Larger than the largest mosaic block.
    let (w, h) = (330, 170);
    let from = Pair::new(&gpu, random.surface(w, h));
    let to = Pair::new(&gpu, random.surface(w, h));
    let mut screen = Pair::new(&gpu, random.surface(w, h));
    let masks = [
        random.surface(w, h),
        random.surface(31, 200),
        Surface::new(0, 0, 0),
    ];
    for number in 1..=18 {
        let kind = TransitionKind::from_number(number).unwrap();
        for i in 0..14 {
            let transition = Transition {
                kind,
                mask: [None, Some(Mask(&masks[i % 3]))][i / 2 % 2],
                area: match i % 3 {
                    0 => random.rect(w as i32, h as i32),
                    _ => clip_all(),
                },
            };
            let elapsed = i as u32 * 77;
            transition.draw(&mut screen.memory, &from.memory, &to.memory, elapsed, 1000);
            transition.draw(&mut screen.card, &from.card, &to.card, elapsed, 1000);
            screen.check((kind, elapsed));
        }
    }
    for quake in [Quake::Vertical, Quake::Horizontal, Quake::Random] {
        for elapsed in (0..1100).step_by(130) {
            quake.draw(&mut screen.memory, &to.memory, 5, elapsed, 1000, || elapsed);
            quake.draw(&mut screen.card, &to.card, 5, elapsed, 1000, || elapsed);
            screen.check((quake, elapsed));
        }
    }
    for value in [0, 255] {
        let all = screen.memory.rect();
        screen
            .memory
            .mix(&from.memory, &to.memory, all, Weight::Even(value));
        screen
            .card
            .mix(&from.card, &to.card, all, Weight::Even(value));
        screen.check(value);
    }
}

#[test]
fn whole_scenes() {
    let Some(gpu) = gpu() else { return };
    let mut random = Random(4);
    let mut pair = Pair::new(&gpu, random.surface(W, H));
    for i in 0..25 {
        let mut scene = Scene::new(W, H);
        scene.background = random.surface(W, H);
        // More commands than fit into one batch.
        for n in 0..300 {
            scene.sprites.insert(n * 3, random.sprite());
        }
        for n in 0..5 {
            scene.extended_sprites.insert(n, random.sprite());
        }
        scene.portraits = vec![random.sprite(), random.sprite()];
        scene.negative = random.pick(&[None, Some(Negative::BeforeMonochrome)]);
        scene.monochrome = random.pick(&[None, Some([200, 255, 90])]);
        scene.window_behind_sprites = i % 2 == 0;
        scene.window = Some(Window::Shade {
            area: Rect::new(5, 5, 60, 500),
            color: [120, 130, 255],
        });
        scene.text = Some(random.sprite());
        scene.overlays = vec![random.sprite()];
        let clip = match i % 3 {
            0 => random.rect(W as i32, H as i32),
            _ => clip_all(),
        };
        scene.draw(&mut pair.memory, clip);
        scene.draw(&mut pair.card, clip);
        pair.check((i, clip));
    }
    assert_eq!(gpu.failure(), None);
}

#[test]
fn changed_pictures_and_clones() {
    let Some(gpu) = gpu() else { return };
    let mut random = Random(5);
    let mut picture = random.surface(W, H);
    let mut pair = Pair::new(&gpu, picture.clone());
    let all = picture.rect();
    for i in 0..5 {
        picture.pixels_mut()[i] ^= 0xff;
        pair.memory = picture.clone();
        pair.card.put(&picture, all, 0, 0, all);
        pair.check(i);
    }
    let before = pair.card.clone();
    pair.card.fill(all, 7);
    assert_eq!(before.read(), picture);
}
