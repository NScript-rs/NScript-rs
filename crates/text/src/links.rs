// SPDX-License-Identifier: GPL-2.0-or-later

//! Text buttons: `<3text>` in the message window is a link that the player can click.

use nscript_render::{Rect, Surface};

use crate::pen::Pen;

/// Part of the text that works as a button.
#[derive(Debug, Clone)]
pub struct Link {
    pub number: i32,
    /// The characters between the marks, in the encoding of the script.
    pub text: Vec<u8>,
    /// Where it is on the screen: one area for each line that it is on.
    pub areas: Vec<Rect>,
    /// What was drawn, to draw it again in another colour.
    glyphs: Vec<(char, Pen, (i32, i32))>,
}

impl Link {
    pub(crate) fn new(number: i32) -> Self {
        Self {
            number,
            text: Vec::new(),
            areas: Vec::new(),
            glyphs: Vec::new(),
        }
    }

    /// Notes a character that `pen` drew at `at`.
    pub(crate) fn add_glyph(&mut self, ch: char, pen: &Pen, at: (i32, i32)) {
        self.glyphs.push((ch, pen.clone(), at));
    }

    /// Makes room for a character of the main text.
    pub(crate) fn add_area(&mut self, area: Rect, vertical: bool) {
        if let Some(last) = self.areas.last_mut() {
            if !vertical && last.y == area.y {
                last.w = area.x.saturating_add(area.w).saturating_sub(last.x);
                return;
            }
            if vertical && last.x == area.x {
                last.h = area.y.saturating_add(area.h).saturating_sub(last.y);
                return;
            }
        }
        self.areas.push(area);
    }
}

/// The links of a page, and the commands about them.
#[derive(Debug, Clone)]
pub(crate) struct Links {
    pub done: Vec<Link>,
    /// The one that has begun but not ended.
    pub open: Option<Link>,
    /// `linkcolor`, for a link without the pointer on it.
    pub color: u32,
    /// `textbtnstart`: number of the first link of a page that has none of its own.
    pub start: i32,
    next: i32,
}

impl Default for Links {
    fn default() -> Self {
        Self {
            done: Vec::new(),
            open: None,
            color: 0xffff22,
            start: 1,
            next: 1,
        }
    }
}

impl Links {
    pub fn clear(&mut self) {
        self.done.clear();
        self.open = None;
        self.next = self.start;
    }

    /// `<`, with the number after it or 0.
    pub fn begin(&mut self, number: u32) {
        if self.open.is_some() {
            return;
        }
        let number = i32::try_from(number).unwrap_or(i32::MAX);
        let number = if number > 0 { number } else { self.next };
        self.next = number.saturating_add(1);
        self.open = Some(Link::new(number));
    }

    /// `>`.
    pub fn end(&mut self) {
        self.done.extend(self.open.take());
    }
}

impl crate::TextWindow {
    /// The links of this page that are complete.
    pub fn links(&self) -> &[Link] {
        &self.links.done
    }

    /// `linkcolor`, for new links.
    pub fn set_link_color(&mut self, color: u32) {
        self.links.color = color & 0xff_ffff;
    }

    /// `textbtnstart`: counts links without a number from here.
    pub fn set_first_link(&mut self, number: i32) {
        self.links.start = number;
        if self.links.done.is_empty() && self.links.open.is_none() {
            self.links.next = number;
        }
    }

    /// Draws a link in another colour. Returns its place and the picture, with colours
    /// multiplied by alpha. `None` if it has no visible text.
    pub fn draw_link(&mut self, index: usize, color: u32) -> Option<(Rect, Surface)> {
        let link = self.links.done.get(index)?.clone();
        // Room for shadows and for letters that are larger than their cell.
        let margin = |pen: &Pen| {
            let [dx, dy] = pen.style.shadow.unwrap_or_default();
            let size = pen.style.size[0].max(pen.style.size[1]);
            size.saturating_add(dx.saturating_abs().max(dy.saturating_abs()))
        };
        let screen = self.surface().rect();
        let (mut left, mut top) = (screen.w, screen.h);
        let (mut right, mut bottom) = (0, 0);
        for (_, pen, (x, y)) in &link.glyphs {
            let margin = margin(pen);
            left = left.min(x.saturating_sub(margin));
            top = top.min(y.saturating_sub(margin));
            right = right.max(x.saturating_add(margin.saturating_mul(2)));
            bottom = bottom.max(y.saturating_add(margin.saturating_mul(2)));
        }
        let size = (right.saturating_sub(left), bottom.saturating_sub(top));
        let area = Rect::new(left, top, size.0, size.1).intersect(screen)?;
        let mut image = Surface::new(area.w as u32, area.h as u32, 0);
        for (ch, mut pen, (x, y)) in link.glyphs {
            pen.style.color = color & 0xff_ffff;
            self.painter
                .draw(&mut image, &pen, ch, x - area.x, y - area.y);
        }
        Some((area, image))
    }
}
