// SPDX-License-Identifier: GPL-2.0-or-later
// Ported from ONScripter (FontInfo.cpp), Copyright (c) 2001-2020 Ogapee, and from its
// Ponscripter version, Copyright (c) 2006-2009 Peter Jolly. All rights reserved.

use nscript_render::{Rect, Surface};
use nscript_script::Encoding;

use crate::draw::draw_glyph;
use crate::font::{Fonts, Look};
use crate::rules::{Layout, Rules};

/// The size of a text window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Extent {
    /// Columns and rows of full-width characters, as in `setwindow`.
    Cells(i32, i32),
    /// Width and height, as in Ponscripter's `h_defwindow`.
    Pixels(i32, i32),
}

/// Position and look of text: the numbers of `setwindow`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Style {
    pub x: i32,
    pub y: i32,
    pub extent: Extent,
    /// Width and height of a full-width character.
    pub size: [i32; 2],
    /// Extra space to the right of and below each character.
    pub space: [i32; 2],
    /// `0xRRGGBB`.
    pub color: u32,
    /// Draw bold. NScripter obeys the flag of `setwindow`, ONScripter ignores it.
    pub bold: bool,
    /// Distance of the black shadow. One pixel each way unless `shadedistance` changes it.
    pub shadow: Option<[i32; 2]>,
}

impl Default for Style {
    /// ONScripter's window before `setwindow`.
    fn default() -> Self {
        Self {
            x: 8,
            y: 16,
            extent: Extent::Cells(23, 16),
            size: [26, 26],
            space: [0, 2],
            color: 0xffffff,
            bold: false,
            shadow: Some([1, 1]),
        }
    }
}

/// Largest value taken from a script for sizes and positions, so that sums cannot overflow.
const LIMIT: i32 = 100_000;

impl Style {
    pub(crate) fn bounded(mut self) -> Self {
        let bound = |v: &mut i32| *v = (*v).clamp(-LIMIT, LIMIT);
        bound(&mut self.x);
        bound(&mut self.y);
        self.size = self.size.map(|v| v.clamp(1, 1024));
        self.space.iter_mut().for_each(bound);
        self.shadow.iter_mut().flatten().for_each(bound);
        let (Extent::Cells(a, b) | Extent::Pixels(a, b)) = &mut self.extent;
        *a = (*a).clamp(1, LIMIT);
        *b = (*b).clamp(1, LIMIT);
        self
    }

    pub(crate) fn pitch(&self) -> [i32; 2] {
        [
            (self.size[0] + self.space[0]).max(1),
            (self.size[1] + self.space[1]).max(1),
        ]
    }

    pub(crate) fn cells(&self) -> [i32; 2] {
        let pitch = self.pitch();
        match self.extent {
            Extent::Cells(columns, rows) => [columns, rows],
            Extent::Pixels(w, h) => [(w / pitch[0]).max(1), (h / pitch[1]).max(1)],
        }
    }

    pub(crate) fn pixels(&self) -> [i32; 2] {
        match self.extent {
            Extent::Cells(columns, rows) => {
                let pitch = self.pitch();
                [
                    columns.saturating_mul(pitch[0]),
                    rows.saturating_mul(pitch[1]),
                ]
            }
            Extent::Pixels(w, h) => [w, h],
        }
    }
}

/// A style together with the place where the next character goes.
#[derive(Debug, Clone)]
pub(crate) struct Pen {
    pub style: Style,
    /// Lines run from top to bottom (`tateyoko`). Only for [`Layout::Grid`].
    pub vertical: bool,
    /// Place along the line: half-width characters in a grid, pixels in Ponscripter.
    pub along: f32,
    /// Lines in a grid, pixels in Ponscripter.
    pub across: i32,
    /// Extra pixels along the line that ruby needed.
    pub offset: i32,
    /// Where the last character was drawn.
    pub last: (i32, i32),
    /// Lines leave room for ruby.
    pub ruby: bool,
    /// 1 is italic, 2 bold, 4 sans serif.
    pub face: u8,
    /// Ponscripter: a size set inside the text, or 0.
    pub inline_size: i32,
    /// Ponscripter: where lines after the first begin.
    pub indent: f32,
}

impl Pen {
    pub fn new(style: Style) -> Self {
        let last = (style.x, style.y);
        Self {
            style: style.bounded(),
            vertical: false,
            along: 0.0,
            across: 0,
            offset: 0,
            last,
            ruby: false,
            face: 0,
            inline_size: 0,
            indent: 0.0,
        }
    }

    pub fn clear(&mut self, rules: &Rules) {
        self.along = 0.0;
        self.across = 0;
        self.offset = 0;
        self.inline_size = 0;
        self.indent = 0.0;
        self.face = rules.default_face & 7;
    }

    pub fn is_line_empty(&self) -> bool {
        self.along <= self.indent
    }

    /// 0 if lines are horizontal, 1 if they are vertical.
    pub fn axis(&self) -> usize {
        usize::from(self.vertical)
    }
}

/// Fonts and rules, which every drawing step needs.
pub(crate) struct Painter {
    pub fonts: Fonts,
    pub rules: Rules,
}

impl Painter {
    pub fn is_ponscripter(&self) -> bool {
        self.rules.layout == Layout::Ponscripter
    }

    pub fn look(&self, pen: &Pen) -> Look {
        let [width, height] = pen.style.size;
        if self.is_ponscripter() {
            let size = match pen.inline_size {
                0 => width.max(height),
                size => size,
            };
            return Look {
                face: pen.face,
                size,
                bold: pen.style.bold,
                italic: false,
            };
        }
        let utf8 = self.rules.encoding == Encoding::Utf8;
        Look {
            face: 0,
            size: if utf8 { height } else { height.min(width) },
            bold: pen.style.bold != (pen.face & 2 != 0),
            italic: pen.face & 1 != 0,
        }
    }

    /// Distance between lines in pixels.
    pub fn line_pitch(&self, pen: &Pen) -> i32 {
        let pitch = pen.style.pitch();
        if self.is_ponscripter() {
            self.fonts.heights(self.look(pen)).skip + pen.style.space[1]
        } else if pen.vertical {
            pitch[0]
        } else if self.rules.encoding == Encoding::Utf8 {
            pitch[1] + self.fonts.heights(self.look(pen)).skip - pen.style.size[1]
        } else {
            pitch[1]
        }
    }

    /// Top left corner of the next character.
    pub fn position(&self, pen: &Pen) -> (i32, i32) {
        let Style { x, y, size, .. } = pen.style;
        if self.is_ponscripter() {
            let x = x as f32 + pen.along;
            return (x.floor() as i32, y.saturating_add(pen.across));
        }
        let pitch = pen.style.pitch();
        let along = (pen.along * pitch[pen.axis()] as f32 / 2.0) as i32 + pen.offset;
        let across = pen.across.saturating_mul(self.line_pitch(pen));
        if pen.vertical {
            let lines = pen.style.cells()[0];
            let gap = if pen.ruby { size[0] - pitch[0] } else { 0 };
            let right = (lines - 1).saturating_mul(pitch[0]);
            let x = x.saturating_add(right).saturating_sub(across);
            (x.saturating_add(gap), y.saturating_add(along))
        } else {
            let legacy = self.rules.encoding != Encoding::Utf8;
            let gap = if pen.ruby && legacy {
                pitch[1] - size[1]
            } else {
                0
            };
            let y = y.saturating_add(across).saturating_add(gap);
            (x.saturating_add(along), y)
        }
    }

    pub fn new_line(&self, pen: &mut Pen) {
        let step = if self.is_ponscripter() {
            self.line_pitch(pen)
        } else {
            1
        };
        pen.across = pen.across.saturating_add(step);
        pen.along = pen.indent;
        pen.offset = 0;
    }

    /// Whether `lines` or fewer lines are left, counting the present one.
    pub fn is_page_ending(&self, pen: &Pen, lines: i32) -> bool {
        if self.is_ponscripter() {
            let needed = self.line_pitch(pen).saturating_mul(lines);
            pen.across.saturating_add(needed) > pen.style.pixels()[1]
        } else {
            pen.style.cells()[1 - pen.axis()].saturating_sub(pen.across) <= lines
        }
    }

    /// Draws `ch` for a pen at `(x, y)`, with its shadow.
    pub fn draw(&mut self, target: &mut Surface, pen: &Pen, ch: char, x: i32, y: i32) {
        let look = self.look(pen);
        let glyph = self.fonts.glyph(look, ch);
        let heights = self.fonts.heights(look);
        let turned = pen.vertical && is_turned(ch);
        let mut left = glyph.left;
        let mut top = heights.ascent - glyph.top;
        if !self.is_ponscripter() && self.rules.encoding != Encoding::Utf8 {
            // Centres the font in its cell.
            top -= (heights.height - pen.style.size[1]) / 2;
        }
        if turned {
            (left, top) = (pen.style.size[1] - top - glyph.height, left);
        } else if pen.vertical && matches!(ch, '、' | '。' | '，' | '．') {
            left += pen.style.size[0] / 2;
            top -= pen.style.size[0] / 2;
        }
        let (x, y) = (x.saturating_add(left), y.saturating_add(top));
        if let Some([dx, dy]) = pen.style.shadow {
            let (x, y) = (x.saturating_add(dx), y.saturating_add(dy));
            draw_glyph(target, &glyph, x, y, 0, turned);
        }
        draw_glyph(target, &glyph, x, y, pen.style.color, turned);
    }

    /// The area used by text that began at `start` and ended at `end`, on the screen.
    pub fn used_area(&self, start: &Pen, end: &Pen, widest: f32) -> Rect {
        let (left, top) = self.position(start);
        let pitch = start.style.pitch();
        let lines = end.across.saturating_sub(start.across);
        let mut area = if self.is_ponscripter() {
            let height = lines.saturating_add(self.line_pitch(end));
            let width = (widest - start.along).ceil() as i32;
            Rect::new(left, top, width, height)
        } else {
            let axis = start.axis();
            let cells = start.style.cells()[axis];
            let length = if lines == 0 {
                (pitch[axis] as f32 * (end.along - start.along) / 2.0) as i32 + 1
            } else {
                pitch[axis].saturating_mul(cells)
            };
            let depth = (lines + 1).saturating_mul(self.line_pitch(start));
            if start.vertical {
                let y = if lines == 0 { top } else { start.style.y };
                let left = left.saturating_sub(lines.saturating_mul(pitch[0]));
                Rect::new(left, y, depth, length)
            } else {
                let x = if lines == 0 { left } else { start.style.x };
                Rect::new(x, top, length, depth)
            }
        };
        if let Some([dx, dy]) = start.style.shadow {
            area.w = area.w.saturating_add(dx.max(0));
            area.h = area.h.saturating_add(dy.max(0));
        }
        area
    }
}

/// Characters that lie on their side in vertical text.
fn is_turned(ch: char) -> bool {
    ch.is_ascii()
        || ('\u{ff61}'..='\u{ff9f}').contains(&ch)
        || "￣＿ー―‐～〜∥‖｜…‥（）〔〕［］｛｝〈〉《》「」『』【】÷".contains(ch)
}
