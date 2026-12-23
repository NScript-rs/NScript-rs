// SPDX-License-Identifier: GPL-2.0-or-later
// Ported from ONScripter-EN (Layer.cpp), Copyright (c) 2009-2011 "Uncle" Mion Sonozaki.
// Emulation of Takashi Toyama's "snow.dll".

//! `setlayer` with `snow.dll`: three kinds of pictures that fall, for snow and rain.

use std::{collections::VecDeque, f64::consts::PI};

use crate::{Animation, BlendMode, Canvas, DecodedImage, LoopMode, Rect, Sprite, Transparency};

const KINDS: usize = 3;
/// The most pictures of one kind on the screen.
const MOST: usize = 511;
/// Steps in a full swing from side to side.
const ANGLES: i32 = 256;
/// How fast each kind falls.
const FALL: [f32; KINDS] = [0.9, 0.7, 0.6];
/// Screens are never larger. It keeps sums of positions small.
const MAX_SIDE: u32 = 1 << 18;

/// A falling layer. It draws nothing until it has had both pictures (`i|`) and parameters
/// (`s|`).
///
/// ONScripter draws a layer where a sprite shows it: after `lsp 509,"*0"`, layer 0 is at
/// number 509 among the sprites, and hiding or removing that sprite hides it. See
/// [`Scene::layer_sprites`](crate::Scene::layer_sprites). It only moves while such a sprite
/// is visible, so only call [`Snow::advance`] then. When that returns `true` the whole
/// screen has to be redrawn.
#[derive(Debug, Clone)]
pub struct Snow {
    width: i32,
    height: i32,
    /// Milliseconds between movements, from `setlayer`.
    step_time: u64,
    next_time: u64,
    seed: u64,
    pictures: [Option<Sprite>; KINDS],
    /// The width of the widest picture. Pictures wrap from one side to the other over the
    /// screen's width and this.
    margin: i32,
    flakes: [Kind; KINDS],
    /// Movements between new pictures.
    interval: i32,
    fall: i32,
    wind: i32,
    amplitude: i32,
    /// How fast the swing goes round: degrees in the message, then steps.
    frequency: i32,
    angle: i32,
    /// Where each kind is in its swing, for each angle.
    swing: [[i32; ANGLES as usize]; KINDS],
    running: bool,
    paused: bool,
    halted: bool,
}

#[derive(Debug, Clone, Default)]
struct Kind {
    /// Oldest first.
    flakes: VecDeque<Flake>,
    /// Movements until the next new one.
    wait: i32,
    speed: i32,
}

#[derive(Debug, Clone, Copy)]
struct Flake {
    x: i32,
    y: i32,
    angle: i32,
}

/// What `getret` reads after a message.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SnowReply {
    pub number: i32,
    pub text: Option<String>,
}

impl Snow {
    /// `interval` is the second argument of `setlayer`, in milliseconds. The same `seed`
    /// gives the same snow.
    pub fn new(width: u32, height: u32, interval: u32, seed: u64) -> Self {
        Self {
            width: width.min(MAX_SIDE) as i32,
            height: height.min(MAX_SIDE) as i32,
            step_time: u64::from(interval.max(1)),
            next_time: 0,
            seed,
            pictures: Default::default(),
            margin: 0,
            flakes: Default::default(),
            interval: 0,
            fall: 0,
            wind: 0,
            amplitude: 0,
            frequency: 0,
            angle: 0,
            swing: [[0; ANGLES as usize]; KINDS],
            running: false,
            paused: false,
            halted: false,
        }
    }

    /// Carries out a `layermessage`. `load` decodes a picture file, and is only called for
    /// `i|`. Unknown messages do nothing.
    ///
    /// The form of `i|` that takes sprite numbers is not supported.
    pub fn message(
        &mut self,
        message: &[u8],
        load: &mut dyn FnMut(&[u8]) -> Option<DecodedImage>,
    ) -> SnowReply {
        let mut reply = SnowReply::default();
        if let Some(names) = message.strip_prefix(b"i|") {
            self.load(names, load);
        } else if let Some(values) = message.strip_prefix(b"s|") {
            let now = [
                self.interval,
                self.fall,
                self.wind,
                self.amplitude,
                self.frequency,
            ];
            self.flakes = Default::default();
            self.set(numbers(values, now));
            self.angle = 0;
            (self.running, self.paused, self.halted) = (true, false, false);
        } else if let Some(values) = message.strip_prefix(b"t|") {
            let [a, b, c, d, e] = numbers(values, [0; 5]);
            // As in ONScripter, the frequency is converted to steps again each time.
            self.set([
                self.interval.saturating_add(a),
                self.fall.saturating_add(b),
                self.wind.saturating_add(c),
                self.amplitude.saturating_add(d),
                self.frequency.saturating_add(e),
            ]);
        } else {
            match message {
                b"f" => self.fill(),
                b"g" => {
                    reply.number = i32::from(self.paused);
                    let degrees = self.frequency * 360 / ANGLES;
                    reply.text = Some(format!(
                        "s|{},{},{},{},{degrees}",
                        self.interval, self.fall, self.wind, self.amplitude
                    ));
                }
                b"n" => {
                    let count: usize = self.flakes.iter().map(|k| k.flakes.len()).sum();
                    reply.number = count as i32;
                }
                b"h" => self.halted = true,
                b"p" => self.paused = true,
                b"r" => self.paused = false,
                b"x" => {
                    self.pictures = Default::default();
                    self.flakes = Default::default();
                    self.running = false;
                }
                _ => {}
            }
        }
        reply
    }

    /// Up to three file names separated by commas.
    fn load(&mut self, names: &[u8], load: &mut dyn FnMut(&[u8]) -> Option<DecodedImage>) {
        let mut names = names.split(|&c| c == b',');
        self.margin = 0;
        for picture in &mut self.pictures {
            let name = names.next().filter(|n| !n.is_empty());
            *picture = name.and_then(&mut *load).and_then(picture_sprite);
            if let Some(picture) = picture {
                self.margin = self.margin.max(picture.width().min(MAX_SIDE) as i32);
            }
        }
    }

    /// Sets interval, fall speed, wind, amplitude and frequency, within their limits.
    fn set(&mut self, [interval, fall, wind, amplitude, frequency]: [i32; 5]) {
        let half = self.width / 2;
        self.interval = interval.clamp(1, 10000);
        self.fall = fall.max(1).min(self.height);
        for (kind, rate) in self.flakes.iter_mut().zip(FALL) {
            kind.speed = (rate * (self.fall + 1) as f32) as i32;
        }
        self.wind = wind.clamp(-half, half);
        self.amplitude = amplitude.clamp(0, half);
        self.frequency = frequency.clamp(0, 359) * ANGLES / 360;
        if self.amplitude != 0 {
            let mut size = self.amplitude as f32;
            for swing in &mut self.swing {
                for (angle, swing) in (0..).zip(swing) {
                    *swing = (size * wave(angle)) as i32;
                }
                size = (f64::from(size) * 0.8) as f32;
            }
        }
    }

    /// `f`: covers the screen at once.
    fn fill(&mut self) {
        if !self.running {
            return;
        }
        let across = self.width + self.margin;
        for (kind, picture) in self.flakes.iter_mut().zip(&self.pictures) {
            if picture.is_none() || across == 0 {
                continue;
            }
            let step = (i64::from(self.interval) * i64::from(kind.speed)).max(1);
            let mut y = 0;
            while y < i64::from(self.height) && kind.flakes.len() < MOST {
                let x = below(&mut self.seed, across);
                // ONScripter picks a cell here, and there is only one.
                below(&mut self.seed, 1);
                let angle = below(&mut self.seed, ANGLES);
                kind.flakes.push_back(Flake {
                    x,
                    y: y as i32,
                    angle,
                });
                y += step;
            }
        }
    }

    fn moving(&self) -> bool {
        let empty = self.flakes.iter().all(|k| k.flakes.is_empty());
        self.running && !self.paused && !(self.halted && empty)
    }

    /// When [`Snow::advance`] next has something to do.
    pub fn next_change(&self) -> Option<u64> {
        self.moving().then_some(self.next_time)
    }

    /// Moves once if it is time to, and reports whether it did. As in ONScripter, a late
    /// call does not make up for the movements that were missed.
    pub fn advance(&mut self, now: u64) -> bool {
        if self.next_change().is_none_or(|next| next > now) {
            return false;
        }
        self.step();
        self.next_time = self.next_time.saturating_add(self.step_time);
        if self.next_time <= now {
            self.next_time = now.saturating_add(self.step_time);
        }
        true
    }

    fn step(&mut self) {
        if self.amplitude != 0 {
            self.angle = (self.angle - self.frequency).rem_euclid(ANGLES);
        }
        let across = self.width + self.margin;
        for (kind, picture) in self.flakes.iter_mut().zip(&self.pictures) {
            let Some(picture) = picture else { continue };
            if across == 0 {
                continue;
            }
            for flake in &mut kind.flakes {
                flake.x = (flake.x + self.wind + across) % across;
                flake.y = flake.y.saturating_add(kind.speed);
            }
            if !self.halted {
                kind.wait -= 1;
                if kind.wait <= 0 {
                    kind.wait += self.interval;
                    if kind.flakes.len() < MOST {
                        let x = below(&mut self.seed, across);
                        let angle = below(&mut self.seed, ANGLES);
                        let y = -(picture.height().min(MAX_SIDE) as i32);
                        kind.flakes.push_back(Flake { x, y, angle });
                    }
                }
            }
            while kind.flakes.front().is_some_and(|f| f.y >= self.height) {
                kind.flakes.pop_front();
            }
        }
    }

    /// Draws the pictures that are falling, changing nothing outside `clip`.
    pub fn draw<C: Canvas>(&self, target: &mut C, clip: Rect) {
        let across = self.width + self.margin;
        if !self.running || across == 0 {
            return;
        }
        let kinds = self.flakes.iter().zip(&self.pictures).zip(&self.swing);
        for ((kind, picture), swing) in kinds {
            let Some(picture) = picture else { continue };
            // A copy to move about. It shares the pixels.
            let mut picture = picture.clone();
            for flake in &kind.flakes {
                let swing = match self.amplitude {
                    0 => 0,
                    _ => swing[((self.angle + flake.angle) % ANGLES) as usize],
                };
                picture.x = (flake.x + swing + across) % across - self.margin;
                picture.y = flake.y;
                target.draw_sprite(&picture, clip);
            }
        }
    }
}

/// A picture with a black top left pixel is added to the screen. In any other that colour is
/// transparent.
fn picture_sprite(image: DecodedImage) -> Option<Sprite> {
    let first = *image.surface.pixels().first()?;
    let glows = first & 0x00ff_ffff == 0;
    let transparency = if glows {
        Transparency::Copy
    } else {
        Transparency::TopLeft
    };
    let animation = Animation {
        durations: vec![0],
        loop_mode: LoopMode::Manual,
    };
    let mut sprite = Sprite::new(image, &transparency, None, animation, 0)?;
    if glows {
        sprite.blend = BlendMode::Add;
    }
    Some(sprite)
}

/// The swing from side to side: a sine that leans to one side.
fn wave(angle: i32) -> f32 {
    let radians = (f64::from(angle as f32) * PI * 2.0 / f64::from(ANGLES)) as f32;
    let lean = f64::from(0.2_f32);
    let lean = lean * f64::from(radians.cos()) + 1.0;
    (f64::from(radians.sin()) * lean) as f32
}

/// A number from 0 to `limit - 1`. `limit` is positive.
fn below(seed: &mut u64, limit: i32) -> i32 {
    *seed = seed
        .wrapping_mul(0x5851_f42d_4c95_7f2d)
        .wrapping_add(0x1405_7b7e_f767_814f);
    (*seed >> 33) as i32 % limit
}

/// Replaces the start of `values` with the numbers separated by commas that `text` begins
/// with, as `sscanf` reads `%d,%d,…`.
fn numbers(mut text: &[u8], mut values: [i32; 5]) -> [i32; 5] {
    for value in &mut values {
        text = text.trim_ascii_start();
        let negative = text.first() == Some(&b'-');
        if matches!(text.first(), Some(b'-' | b'+')) {
            text = &text[1..];
        }
        let digits = text.iter().take_while(|c| c.is_ascii_digit()).count();
        if digits == 0 {
            break;
        }
        let number = text[..digits].iter().fold(0_i32, |n, &c| {
            n.saturating_mul(10).saturating_add(i32::from(c - b'0'))
        });
        *value = if negative { -number } else { number };
        let Some(rest) = text[digits..].strip_prefix(b",") else {
            break;
        };
        text = rest;
    }
    values
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Surface, testing::Random};

    const BLACK: u32 = 0xff00_0000;
    const GREY: u32 = 0xff40_4040;

    fn image(width: u32, pixels: &[u32]) -> DecodedImage {
        let height = pixels.len() as u32 / width;
        DecodedImage {
            surface: Surface::from_pixels(width, height, pixels.to_vec()).unwrap(),
            has_alpha: false,
            palette: Vec::new(),
        }
    }

    fn send(snow: &mut Snow, message: &str) -> SnowReply {
        snow.message(message.as_bytes(), &mut |name| match name {
            // Added: black then grey. Keyed: white is transparent.
            b"add.bmp" => Some(image(2, &[BLACK, GREY])),
            b"key.bmp" => Some(image(2, &[0xffff_ffff, GREY])),
            _ => None,
        })
    }

    fn drawn(snow: &Snow, width: u32, height: u32) -> Vec<u32> {
        let mut screen = Surface::new(width, height, GREY);
        snow.draw(&mut screen, Rect::new(0, 0, width as i32, height as i32));
        screen.pixels().to_vec()
    }

    #[test]
    fn falls_after_pictures_and_parameters() {
        let mut snow = Snow::new(8, 100, 50, 1);
        assert_eq!(snow.next_change(), None);
        send(&mut snow, "i|add.bmp,key.bmp,none.bmp");
        send(&mut snow, "s|1,10,0,0,0");
        assert_eq!(drawn(&snow, 8, 100), [GREY; 800]);
        assert!(snow.advance(1000));
        assert_eq!(send(&mut snow, "n").number, 2);
        assert_eq!(snow.next_change(), Some(1050));
        assert!(!snow.advance(1049) && snow.advance(1050));
        // New pictures start one height above the screen. Speeds are 9 and 7.
        let y: Vec<i32> = snow.flakes[0].flakes.iter().map(|f| f.y).collect();
        assert_eq!(y, [8, -1]);
        assert_eq!(snow.flakes[1].flakes[0].y, 6);
        assert_eq!(snow.flakes[2].flakes.len(), 0);
    }

    #[test]
    fn black_adds_and_other_colours_key() {
        let mut snow = Snow::new(8, 4, 50, 1);
        send(&mut snow, "i|add.bmp");
        send(&mut snow, "s|10000,1,0,0,0");
        snow.advance(0);
        snow.flakes[0].flakes[0] = Flake {
            x: 3,
            y: 0,
            angle: 0,
        };
        // The margin is 2, so x 3 is at column 1. Black adds nothing, grey doubles.
        assert_eq!(drawn(&snow, 4, 1), [GREY, GREY, 0xff80_8080, GREY]);
        send(&mut snow, "i|key.bmp");
        assert_eq!(drawn(&snow, 4, 1), [GREY; 4]);
    }

    #[test]
    fn filling_halting_and_extinguishing() {
        let mut snow = Snow::new(640, 480, 50, 7);
        send(&mut snow, "i|add.bmp,add.bmp,add.bmp");
        send(&mut snow, "f");
        assert_eq!(send(&mut snow, "n").number, 0);
        send(&mut snow, "s|1,30,-9,0,0");
        send(&mut snow, "f");
        // Every 27, 21 and 18 rows.
        assert_eq!(send(&mut snow, "n").number, 18 + 23 + 27);
        send(&mut snow, "h");
        for now in 0..40 {
            snow.advance(now * 50);
        }
        assert_eq!(send(&mut snow, "n").number, 0);
        assert_eq!(snow.next_change(), None);
        send(&mut snow, "x");
        send(&mut snow, "s|1,30,-9,0,0");
        send(&mut snow, "f");
        assert_eq!(send(&mut snow, "n").number, 0);
    }

    #[test]
    fn parameters() {
        let mut snow = Snow::new(640, 480, 50, 1);
        send(&mut snow, "s|10,5,15,10,2");
        let text = |snow: &mut Snow| send(snow, "g").text.unwrap();
        // 2 degrees is 1 step of 256, which reads back as 1 degree.
        assert_eq!(text(&mut snow), "s|10,5,15,10,1");
        send(&mut snow, "s|0, +99999999999,-999,x");
        assert_eq!(text(&mut snow), "s|1,480,-320,10,0");
        send(&mut snow, "t|1,-1,1,1");
        assert_eq!(text(&mut snow), "s|2,479,-319,11,0");
        assert_eq!((wave(0), wave(64), wave(192)), (0.0, 1.0, -1.0));
    }

    #[test]
    fn any_input() {
        let mut random = Random(11);
        let values = [
            "0",
            "1",
            "-1",
            "7",
            "359",
            "99999999999",
            "-99999999999",
            "",
            "x",
        ];
        let names = ["add.bmp", "key.bmp", "no", "", "|"];
        for _ in 0..300 {
            let (w, h) = (random.side(), random.side());
            let interval = random.pick(&[0, 1, 50, u32::MAX]);
            let mut snow = Snow::new(w, h, interval, random.next().into());
            let mut now = 0;
            for _ in 0..30 {
                let list = |random: &mut Random, from: &[&str]| {
                    let count = random.below(6);
                    let parts: Vec<_> = (0..count).map(|_| random.pick(from)).collect();
                    parts.join(",")
                };
                let message = match random.below(5) {
                    0 => format!("i|{}", list(&mut random, &names)),
                    1 => format!("s|{}", list(&mut random, &values)),
                    2 => format!("t|{}", list(&mut random, &values)),
                    _ => random
                        .pick(&["f", "g", "h", "n", "p", "r", "x", ""])
                        .to_string(),
                };
                send(&mut snow, &message);
                now += u64::from(random.below(200));
                snow.advance(now);
                drawn(&snow, w, h);
            }
        }
    }
}
