// SPDX-License-Identifier: GPL-2.0-or-later
// Ported from ONScripter-EN (ONScripterLabel_effect_breakup.cpp), Copyright (c) 2008-2011
// "Uncle" Mion Sonozaki. Emulation of Takashi Toyama's "breakup.dll".

//! The part of the picture that changes breaks into dots, which fly away.

use crate::{Surface, SurfaceKey, plugin::Time};

/// The side of a cell.
const CELL: i32 = 24;
/// Dots of growing size, from a radius of 1 to one that covers a cell.
const FORMS: i32 = 16;
/// How many frames a dot moves for.
const MOVE_FRAMES: i32 = 40;
/// How many frames a dot takes to grow into a whole cell.
const GROW_FRAMES: i32 = FORMS - CELL / 2;
const DIRECTIONS: usize = 8;
const STEP_X: [i32; DIRECTIONS] = [-7, -7, -5, -4, -2, 1, 3, 5];
const STEP_Y: [i32; DIRECTIONS] = [0, 2, 4, 6, 7, 7, 6, 5];

#[derive(Debug, Clone)]
pub(crate) struct Breakup {
    /// `l` first: starts from the bottom.
    lower: bool,
    /// `l` second: starts from the left.
    left: bool,
    /// A capital third letter: dots fly the other way.
    jumble: bool,
    /// `p` or `P` third: the second picture piles up instead of the first breaking up.
    pileup: bool,
    pieces: Option<Pieces>,
}

/// What is worked out once from the two pictures.
#[derive(Debug, Clone)]
struct Pieces {
    pictures: (SurfaceKey, SurfaceKey),
    /// The pixels that differ. Only these move.
    changed: Vec<bool>,
    cells: Vec<Cell>,
    frames: u64,
    /// The columns of each row of each dot, as first and one after the last.
    forms: Vec<[(i32, i32); CELL as usize]>,
}

#[derive(Debug, Clone, Copy)]
struct Cell {
    x: i32,
    y: i32,
    direction: usize,
    /// Its age at the first frame. Age runs down as the effect goes on, or up when piling.
    age: i32,
}

impl Breakup {
    pub fn new(params: &[u8]) -> Self {
        let letter = |at: usize| params.get(at).copied().unwrap_or(0);
        Self {
            lower: letter(0) == b'l',
            left: letter(1) == b'l',
            jumble: letter(2).is_ascii_uppercase(),
            pileup: matches!(letter(2), b'p' | b'P'),
            pieces: None,
        }
    }

    pub fn draw(&mut self, screen: &mut Surface, from: &Surface, to: &Surface, time: Time) {
        let pictures = (from.key(), to.key());
        if self.pieces.as_ref().is_none_or(|p| p.pictures != pictures) {
            self.pieces = None;
        }
        let (lower, left, pileup) = (self.lower, self.left, self.pileup);
        let pieces = self
            .pieces
            .get_or_insert_with(|| Pieces::new(from, to, lower, left, pileup));

        let frame = time.at(pieces.frames) as i32;
        if frame == 0 {
            screen.copy_from(from, from.rect(), 0, 0, from.rect());
            return;
        }
        let (behind, moving, frame) = if pileup {
            (from, to, frame)
        } else {
            (to, from, -frame)
        };
        screen.copy_from(behind, behind.rect(), 0, 0, behind.rect());

        let mut sign_x = if pileup { 1 } else { -1 };
        let mut sign_y = sign_x;
        if self.jumble {
            (sign_x, sign_y) = (-sign_x, -sign_y);
        }
        if !left {
            sign_x = -sign_x;
        }
        if lower {
            sign_y = -sign_y;
        }

        for cell in &pieces.cells {
            let age = cell.age + frame;
            let (shift, form) = if age >= MOVE_FRAMES + GROW_FRAMES {
                ([0, 0], None)
            } else if age >= MOVE_FRAMES {
                ([0, 0], Some(age - MOVE_FRAMES * 3 / 4 + 1))
            } else if age >= 0 {
                let way = MOVE_FRAMES - age;
                let x = sign_x * STEP_X[cell.direction] * -way;
                let y = sign_y * STEP_Y[cell.direction] * way;
                let grown = age >= MOVE_FRAMES / 2;
                let radius = if grown {
                    age / 2 - MOVE_FRAMES / 4 + 1
                } else {
                    0
                };
                ([x, y], Some(radius))
            } else {
                continue;
            };
            let form = form.map(|radius| &pieces.forms[radius as usize]);
            put_cell(
                screen,
                moving,
                &pieces.changed,
                [cell.x, cell.y],
                shift,
                form,
            );
        }
    }
}

/// Copies the changed pixels of one cell, or of the dot in it, to `shift` from its place.
fn put_cell(
    screen: &mut Surface,
    picture: &Surface,
    changed: &[bool],
    [x, y]: [i32; 2],
    [dx, dy]: [i32; 2],
    form: Option<&[(i32, i32); CELL as usize]>,
) {
    let (w, h) = (screen.width() as i32, screen.height() as i32);
    for row in 0..CELL {
        let source_y = y + row;
        let target_y = source_y + dy;
        if source_y >= h || !(0..h).contains(&target_y) {
            continue;
        }
        let (first, end) = form.map_or((0, CELL), |f| f[row as usize]);
        let first = first.max(-(x + dx));
        let end = end.min(w - x).min(w - (x + dx));
        if first >= end {
            continue;
        }
        let source = picture.span(x + first, source_y, end - first);
        let moves = &changed[(source_y * w + x + first) as usize..][..source.len()];
        let target = screen.span_mut(x + dx + first, target_y, end - first);
        for ((target, &source), &moves) in target.iter_mut().zip(source).zip(moves) {
            if moves {
                *target = source;
            }
        }
    }
}

impl Pieces {
    fn new(from: &Surface, to: &Surface, lower: bool, left: bool, pileup: bool) -> Self {
        let (w, h) = (from.width() as i32, from.height() as i32);
        let changed: Vec<bool> = from
            .pixels()
            .iter()
            .zip(to.pixels())
            .map(|(a, b)| {
                let (a, b) = (a.to_le_bytes(), b.to_le_bytes());
                a.iter().zip(b).any(|(&a, b)| a.abs_diff(b) > 8)
            })
            .collect();

        // The box around the changes, then stretched to the two sides where the dots end up.
        // Without changes these are ONScripter's starting values.
        let cells_x = (w + CELL - 1) / CELL;
        let (mut x1, mut y1, mut x2, mut y2) = (cells_x * CELL, -1, 0, 0);
        for (y, row) in (0..h).zip(changed.chunks_exact(w as usize)) {
            let Some(first) = row.iter().position(|&c| c) else {
                continue;
            };
            let last = row.iter().rposition(|&c| c).unwrap_or(first);
            x1 = x1.min(first as i32);
            x2 = x2.max(last as i32);
            if y1 < 0 {
                y1 = y;
            }
            y2 = y;
        }
        if left {
            x1 = 0;
        } else {
            x2 = w - 1;
        }
        if lower {
            y2 = h - 1;
        } else {
            y1 = 0;
        }
        let (x0, y0) = (x1 / CELL, y1 / CELL);
        let (nx, ny) = (x2 / CELL - x0 + 1, y2 / CELL - y0 + 1);

        // Cells are taken along diagonals, starting in one corner.
        let mut cells = Vec::new();
        let starts = (0..nx).map(|i| (i, 0)).chain((1..ny).map(|i| (nx - 1, i)));
        for (diagonal, (mut j, mut k)) in (0..).zip(starts) {
            let age = if pileup {
                -diagonal
            } else {
                MOVE_FRAMES + GROW_FRAMES + diagonal
            };
            while j >= 0 && k < ny {
                cells.push(Cell {
                    x: (x0 + if left { j } else { nx - j - 1 }) * CELL,
                    y: (y0 + if lower { ny - k - 1 } else { k }) * CELL,
                    direction: (cells.len() + 1) % DIRECTIONS,
                    age,
                });
                (j, k) = (j - 1, k + 1);
            }
        }

        Self {
            pictures: (from.key(), to.key()),
            changed,
            cells,
            frames: (MOVE_FRAMES + nx + ny + GROW_FRAMES + 1) as u64,
            forms: (1..=FORMS).map(form).collect(),
        }
    }
}

/// A disc of the given radius in the middle of a cell.
fn form(radius: i32) -> [(i32, i32); CELL as usize] {
    std::array::from_fn(|row| {
        let y = row as i32 - CELL / 2;
        let inside = |column: &i32| {
            let x = column - CELL / 2;
            (x * x + x + y * y + y) * 2 + 1 < 2 * radius * radius
        };
        let first = (0..CELL).find(inside).unwrap_or(0);
        let count = (0..CELL).filter(inside).count() as i32;
        (first, first + count)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::PluginEffect;

    const OLD: u32 = 0xff00_0000;
    const NEW: u32 = 0xffff_ffff;

    fn frame(string: &[u8], to: &Surface, elapsed: u32, duration: u32) -> Surface {
        let (w, h) = (to.width(), to.height());
        let from = Surface::new(w, h, OLD);
        let mut screen = Surface::new(w, h, 7);
        let mut effect = PluginEffect::parse(string, w, h).unwrap();
        effect.draw(&mut screen, &from, to, elapsed, duration);
        screen
    }

    #[test]
    fn dots() {
        assert_eq!(form(1)[12], (11, 13));
        assert_eq!(form(1)[10], (0, 0));
        assert_eq!(form(FORMS)[0], (1, 23));
        assert_eq!(form(FORMS)[12], (0, 24));
    }

    #[test]
    fn one_cell() {
        // 47 frames for one cell by one, starting from age 44. Dots shrink before they are
        // far enough away to have left a screen of one cell.
        let to = Surface::new(24, 24, NEW);
        let old = |string: &[u8], elapsed| {
            let screen = frame(string, &to, elapsed, 47);
            screen.pixels().iter().filter(|&&p| p == OLD).count() as i32
        };
        let dot = |radius| form(radius).iter().map(|(a, b)| b - a).sum::<i32>();
        assert_eq!(old(b"breakup.dll/ll", 0), 576);
        // Ages 43 and 40 are the still dots of radius 15 and 12.
        assert_eq!(old(b"breakup.dll/ll", 1), dot(15));
        assert_eq!(old(b"breakup.dll/ll", 4), dot(12));
        assert_eq!(old(b"breakup.dll/ll", 46), 0);
        // Piling up starts from the first picture alone.
        assert_eq!(old(b"breakup.dll/llp", 0), 576);
    }

    #[test]
    fn only_changes_move() {
        let mut to = Surface::new(48, 48, OLD);
        to.pixels_mut()[0] = 0xff00_0008;
        // 46 frames, so the first one is still the first picture.
        for elapsed in 2..50 {
            let screen = frame(b"breakup.dll/urb", &to, elapsed, 50);
            assert_eq!(screen, to, "{elapsed}");
        }
    }

    #[test]
    fn new_pictures_get_new_pieces() {
        let from = Surface::new(48, 48, OLD);
        let to = Surface::new(48, 48, NEW);
        let mut effect = PluginEffect::parse(b"breakup.dll/urb", 48, 48).unwrap();
        let mut screen = from.clone();
        effect.draw(&mut screen, &from, &from, 5, 50);
        effect.draw(&mut screen, &from, &to, 5, 50);
        assert_eq!(screen, frame(b"breakup.dll/urb", &to, 5, 50));
    }
}
