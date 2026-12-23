// SPDX-License-Identifier: GPL-2.0-or-later
// Ported from ONScripter-EN (ONScripterLabel_effect_cascade.cpp), Copyright (c) 2008-2011
// "Uncle" Mion Sonozaki. Emulation of Takashi Toyama's "cascade.dll".

//! An edge that crosses the screen and smears the line of pixels under it ahead of itself.

use crate::{
    Surface,
    plugin::{Time, mix},
};

#[derive(Debug, Clone, Copy)]
pub(crate) struct Cascade {
    /// `l` (the default) and `r` work on columns, `u` and `d` on rows.
    columns: bool,
    /// Down or right.
    forward: bool,
    /// `i` or `x`: the second picture comes in. Otherwise the first one smears away.
    incoming: bool,
    /// `x`: the first picture smears away while the second comes in, and they are crossfaded.
    cross: bool,
}

/// Which line of which picture a line of the frame shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Line {
    second: bool,
    at: usize,
}

impl Cascade {
    pub fn new(params: &[u8]) -> Self {
        let direction = params.first().copied().unwrap_or(0);
        let mode = params.get(1).copied().unwrap_or(0);
        Self {
            columns: !matches!(direction, b'u' | b'd'),
            forward: matches!(direction, b'd' | b'r'),
            incoming: matches!(mode, b'i' | b'x'),
            cross: mode == b'x',
        }
    }

    pub fn draw(&self, screen: &mut Surface, from: &Surface, to: &Surface, time: Time) {
        let (w, h) = (screen.width() as usize, screen.height() as usize);
        let size = if self.columns { w } else { h };
        let moved = time.at(size as u64) as usize;
        let width = if self.incoming { moved } else { size - moved };
        // Where the edge is, counted from the left or top.
        let edge = if self.forward { width } else { size - width };

        // The smeared picture. Lines behind the edge are left as they come.
        let main: Vec<Line> = (0..size)
            .map(|t| {
                let smeared = if self.forward { t >= edge } else { t < edge };
                if smeared && edge < size {
                    Line {
                        second: self.incoming,
                        at: edge,
                    }
                } else {
                    // Before the incoming picture has a width there is nothing to show of it.
                    Line {
                        second: self.incoming && width > 0,
                        at: t,
                    }
                }
            })
            .collect();
        // With `x`, the first picture as it smears away.
        let under: Option<Vec<Line>> = self.cross.then(|| {
            // It smears from the same place as the second picture, but the other way.
            (0..size)
                .map(|t| {
                    let smeared = width > 0
                        && if self.forward {
                            t < width
                        } else {
                            t >= size - width
                        };
                    let at = if smeared { edge } else { t };
                    Line { second: false, at }
                })
                .collect()
        });
        let weight = time.at(256) as u32;

        let source = |line: Line| if line.second { to } else { from }.pixels();
        let area = screen.rect();
        screen.rows_mut(area, |y, out| {
            let y = y as usize;
            let pixel = |lines: &[Line], x: usize| {
                let (line, at) = if self.columns {
                    (lines[x], y * w + lines[x].at)
                } else {
                    (lines[y], lines[y].at * w + x)
                };
                source(line)[at]
            };
            for (x, out) in out.iter_mut().enumerate() {
                *out = match &under {
                    Some(under) => mix(pixel(under, x), pixel(&main, x), weight),
                    None => pixel(&main, x),
                };
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use crate::{PluginEffect, Surface};

    /// One row or column, the first picture 1, 2, 3, 4 and the second 5, 6, 7, 8.
    fn frame(string: &[u8], w: u32, h: u32, elapsed: u32) -> Vec<u32> {
        let from = Surface::from_pixels(w, h, (1..=4).collect()).unwrap();
        let to = Surface::from_pixels(w, h, (5..=8).collect()).unwrap();
        let mut screen = Surface::new(w, h, 0);
        let mut effect = PluginEffect::parse(string, w, h).unwrap();
        effect.draw(&mut screen, &from, &to, elapsed, 4);
        screen.pixels().to_vec()
    }

    #[test]
    fn smears() {
        for (string, w, h) in [(&b"cascade.dll/l"[..], 4, 1), (b"cascade.dll/u", 1, 4)] {
            assert_eq!(frame(string, w, h, 0), [1, 2, 3, 4]);
            // A quarter of the way the edge is one line in from the far side.
            assert_eq!(frame(string, w, h, 1), [2, 2, 3, 4]);
            assert_eq!(frame(string, w, h, 3), [4, 4, 4, 4]);
        }
        for (string, w, h) in [(&b"cascade.dll/r"[..], 4, 1), (b"cascade.dll/d", 1, 4)] {
            assert_eq!(frame(string, w, h, 0), [1, 2, 3, 4]);
            assert_eq!(frame(string, w, h, 2), [1, 2, 3, 3]);
            assert_eq!(frame(string, w, h, 3), [1, 2, 2, 2]);
        }
    }

    #[test]
    fn incoming() {
        assert_eq!(frame(b"cascade.dll/ri", 4, 1, 0), [5, 5, 5, 5]);
        assert_eq!(frame(b"cascade.dll/ri", 4, 1, 1), [5, 6, 6, 6]);
        assert_eq!(frame(b"cascade.dll/li", 4, 1, 0), [1, 2, 3, 4]);
        assert_eq!(frame(b"cascade.dll/li", 4, 1, 1), [8, 8, 8, 8]);
        assert_eq!(frame(b"cascade.dll/li", 4, 1, 3), [6, 6, 7, 8]);
    }
}
