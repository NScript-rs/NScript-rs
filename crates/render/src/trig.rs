// SPDX-License-Identifier: GPL-2.0-or-later
// Ported from ONScripter-EN (ONScripterLabel_effect_trig.cpp), Copyright (c) 2008-2011 "Uncle"
// Mion Sonozaki. Emulation of Takashi Toyama's "whirl.dll" and "trvswave.dll".

//! The effects made with sines. Both show a crossfade of the two pictures, moved about.

use std::f64::consts::PI;

use crate::{
    Surface,
    plugin::{Time, mix},
};

/// Steps in a full turn.
const TURN: i64 = 256;
/// The sine of a right angle.
const ONE: i64 = 16384;
const BLACK: u32 = 0xff00_0000;

fn sin(step: i64) -> i64 {
    ((step as f64 * PI * 2.0 / TURN as f64).sin() * ONE as f64) as i64
}

fn cos(step: i64) -> i64 {
    ((step as f64 * PI * 2.0 / TURN as f64).cos() * ONE as f64) as i64
}

/// Rows that swing sideways in a wave, which gets stronger and tighter until half way.
/// ONScripter ignores the parameters.
pub(crate) fn trvswave(screen: &mut Surface, from: &Surface, to: &Surface, time: Time) {
    const AMPLITUDE: u64 = 9;
    const LONGEST: f64 = 256.0;
    const SHORTEST: f64 = 32.0;

    let Time { elapsed, duration } = time;
    // Time from the nearer end.
    let near = if elapsed * 2 < duration {
        elapsed
    } else {
        duration - elapsed
    };
    let amplitude = (AMPLITUDE * 2 * near / duration) as i64;
    let rate = (1.0 / SHORTEST - 1.0 / LONGEST) * 2.0 * near as f64 / duration as f64;
    let length = (1.0 / (rate + 1.0 / LONGEST)) as i64;
    let weight = time.at(256) as u32;

    let w = screen.width() as i32;
    let middle = i64::from(screen.height() / 2);
    let area = screen.rect();
    screen.rows_mut(area, |y, line| {
        let step = (TURN * (i64::from(y) - middle) / length).rem_euclid(TURN);
        let shift = (amplitude * sin(step) / ONE) as i32;
        line.fill(BLACK);
        let (left, right) = (shift.clamp(0, w), (w + shift).clamp(0, w));
        if left < right {
            let a = from.span(left - shift, y, right - left);
            let b = to.span(left - shift, y, right - left);
            let line = &mut line[left as usize..right as usize];
            for ((out, &a), &b) in line.iter_mut().zip(a).zip(b) {
                *out = mix(a, b, weight);
            }
        }
    });
}

/// Rings around the centre that turn by different amounts.
#[derive(Debug, Clone)]
pub(crate) struct Whirl {
    /// `r`: turns the other way.
    reverse: bool,
    /// The phase of each pixel's ring, made for the first frame.
    rings: Vec<u8>,
}

impl Whirl {
    pub fn new(params: &[u8]) -> Self {
        Self {
            reverse: params.first() == Some(&b'r'),
            rings: Vec::new(),
        }
    }

    pub fn draw(&mut self, screen: &mut Surface, from: &Surface, to: &Surface, time: Time) {
        let (w, h) = (screen.width() as i32, screen.height() as i32);
        let (cx, cy) = (w / 2, h / 2);
        if self.rings.is_empty() {
            self.rings = (0..h)
                .flat_map(|i| (0..w).map(move |j| ring(j - cx, i - cy)))
                .collect();
        }

        let t = time.at(TURN as u64 / 4) as i64;
        let swing = (sin(t) + cos(t) - ONE) * (TURN / 2) / ONE;
        let base = (ONE - cos(t)) * TURN / ONE + swing;
        let direction = if self.reverse { -1 } else { 1 };
        // The cosine and sine of the angle that each ring turns by.
        let turns: [(i64, i64); TURN as usize] = std::array::from_fn(|ring| {
            let angle = (swing * sin(ring as i64) / ONE + base) * direction;
            let angle = angle.rem_euclid(TURN);
            (cos(angle), sin(angle))
        });
        let weight = time.at(256) as u32;

        let rings = &self.rings;
        let (a, b) = (from.pixels(), to.pixels());
        let area = screen.rect();
        screen.rows_mut(area, |i, line| {
            let rings = &rings[i as usize * w as usize..][..w as usize];
            // Twice the offset of the pixel's centre from the screen's.
            let y = i64::from(2 * (i - cy) + 1);
            for ((j, out), &ring) in (0..w).zip(line).zip(rings) {
                let x = i64::from(2 * (j - cx) + 1);
                let (cos, sin) = turns[usize::from(ring)];
                let back = |v: i64, centre: i32, size: i32| {
                    let at = (v / ONE - 1) / 2 + i64::from(centre);
                    at.clamp(0, i64::from(size - 1)) as usize
                };
                let jj = back(x * cos - y * sin, cx, w);
                let ii = back(x * sin + y * cos, cy, h);
                let at = ii * w as usize + jj;
                *out = mix(a[at], b[at], weight);
            }
        });
    }
}

/// Four times the distance from the centre, in steps of a turn.
fn ring(x: i32, y: i32) -> u8 {
    let (x, y) = (i64::from(x), i64::from(y));
    let square = (x * x + x + y * y + y) as f32;
    ((f64::from(square) + 0.5).sqrt() * 4.0) as i64 as u8
}

#[cfg(test)]
mod tests {
    use crate::{PluginEffect, Surface};

    fn frame(string: &[u8], elapsed: u32, size: u32) -> Surface {
        let from = Surface::from_pixels(size, size, (0..size * size).collect()).unwrap();
        let mut screen = Surface::new(size, size, 0);
        let mut effect = PluginEffect::parse(string, size, size).unwrap();
        effect.draw(&mut screen, &from, &from, elapsed, 1000);
        screen
    }

    #[test]
    fn first_frames_show_the_first_picture() {
        for string in [&b"trvswave.dll/"[..], b"whirl.dll/l", b"whirl.dll/r"] {
            let screen = frame(string, 0, 8);
            let pixels = screen.pixels().iter().map(|p| p & 0xff_ffff);
            assert!(pixels.eq(0..64), "{screen:?}");
        }
    }

    #[test]
    fn wave_rows() {
        // Half way: amplitude 9 and wavelength 32. Row 40 of 64 is a quarter wave below the
        // middle, so it moves 9 to the right, and row 24 moves 9 to the left.
        let screen = frame(b"trvswave.dll/", 500, 64);
        let at = |x, y| screen.pixel(x, y) & 0xff_ffff;
        assert_eq!(
            (at(8, 40), at(9, 40), at(63, 40)),
            (0, 40 * 64, 40 * 64 + 54)
        );
        assert_eq!(
            (at(0, 24), at(54, 24), at(55, 24)),
            (24 * 64 + 9, 24 * 64 + 63, 0)
        );
        assert_eq!(at(5, 32), 32 * 64 + 5);
    }
}
