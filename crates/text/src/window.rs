// SPDX-License-Identifier: GPL-2.0-or-later
// Ported from ONScripter (ONScripter_text.cpp), Copyright (c) 2001-2023 Ogapee, and from its
// Ponscripter version, Copyright (c) 2006-2009 Peter Jolly. All rights reserved.

use nscript_render::{Rect, Surface};
use nscript_script::{Encoding, TextMode};

use crate::font::Fonts;
use crate::grid::OpenRuby;
use crate::links::Links;
use crate::pen::{Extent, Painter, Pen, Style};
use crate::ponscripter::{parse_color, translate_tags};
use crate::rules::{Layout, Rules};

/// The largest image made for a string.
const MAX_IMAGE: i32 = 8192;

// Marks in the saved page. Text never contains these bytes.
const PAGE_HALF_WIDTH: u8 = 0x0e;
const PAGE_NORMAL: u8 = 0x0f;
const PAGE_COLOR: u8 = 0x0b;

/// What the text needs before it can go on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// A character was drawn. `wait` is the time before the next one in milliseconds, or
    /// `None` for the speed that the player chose.
    Drawn { wait: Option<u32> },
    /// `@`, or a `clickstr` character. `at_end` is set if nothing follows on the line.
    Click { at_end: bool },
    /// `\`: a click, then [`TextWindow::clear`].
    NewPage,
    /// `!w` and `!d`. A click ends the second.
    Wait { ms: u32, click_ends: bool },
    /// The line is finished. Call [`TextWindow::end_line`] if the script line ends too.
    Done,
}

/// A choice drawn by [`TextWindow::add_choice`].
#[derive(Debug, Clone)]
pub struct Choice {
    /// Where it is on the screen.
    pub area: Rect,
    /// One cell for each colour, side by side and each as wide as `area`. Colours are
    /// multiplied by alpha.
    pub image: Surface,
}

/// The rest of a line that [`TextWindow::pause_line`] took away.
pub struct PausedLine(Line);

/// The page that [`TextWindow::pause_page`] took away.
pub struct PausedPage {
    pen: Pen,
    surface: Surface,
    page: Vec<u8>,
    page_half_width: bool,
    page_color: Option<u32>,
    line: Line,
    links: Links,
}

/// The message window: where text goes, what it looks like, and the text shown so far.
pub struct TextWindow {
    pub(crate) painter: Painter,
    pen: Pen,
    surface: Surface,
    page: Vec<u8>,
    page_half_width: bool,
    /// Colour of the last character on the page.
    page_color: Option<u32>,
    line: Line,
    /// `!s`: time for each character.
    delay: Option<u32>,
    pub(crate) links: Links,
}

/// The text being shown.
#[derive(Default)]
struct Line {
    text: Vec<u8>,
    at: usize,
    half_width: bool,
    /// Everything but a page's own marks is taken literally.
    replaying: bool,
    /// Replaces the colours of a page.
    fixed_color: Option<u32>,
    ruby: Option<OpenRuby>,
    /// A `/` at the end lets the next script line continue this one.
    continued: bool,
    /// The next character may start a word.
    word_start: bool,
    /// The next character does not wait for a click even if `clickstr` has it.
    ignore_click: bool,
}

impl Line {
    fn rest(&self) -> &[u8] {
        &self.text[self.at..]
    }

    fn number(&mut self) -> u32 {
        let mut value = 0u32;
        while let Some(digit @ b'0'..=b'9') = self.text.get(self.at) {
            value = value
                .saturating_mul(10)
                .saturating_add(u32::from(digit - b'0'));
            self.at += 1;
        }
        value
    }

    fn skip_space(&mut self) {
        while let [b' ' | b'\t', ..] = self.rest() {
            self.at += 1;
        }
    }
}

impl TextWindow {
    /// `width` and `height` are the size of the screen.
    pub fn new(width: u32, height: u32, fonts: Fonts, rules: Rules) -> Self {
        let mut pen = Pen::new(Style::default());
        pen.clear(&rules);
        Self {
            painter: Painter { fonts, rules },
            pen,
            surface: Surface::new(width, height, 0),
            page: Vec::new(),
            page_half_width: false,
            page_color: None,
            line: Line::default(),
            delay: None,
            links: Links::default(),
        }
    }

    pub fn rules(&self) -> &Rules {
        &self.painter.rules
    }

    pub fn rules_mut(&mut self) -> &mut Rules {
        &mut self.painter.rules
    }

    pub fn fonts_mut(&mut self) -> &mut Fonts {
        &mut self.painter.fonts
    }

    /// The text on a transparent image as large as the screen. Colours are multiplied by
    /// alpha, as [`Sprite::from_premultiplied`](nscript_render::Sprite::from_premultiplied)
    /// expects.
    pub fn surface(&self) -> &Surface {
        &self.surface
    }

    pub fn style(&self) -> &Style {
        &self.pen.style
    }

    /// `setwindow`. The text shown so far stays, and new text starts at the top left. `delay`
    /// is the time for each character in milliseconds, or `None` for the player's speed.
    pub fn set_style(&mut self, style: Style, delay: Option<u32>) {
        self.pen.style = style.bounded();
        self.pen.clear(&self.painter.rules);
        self.delay = delay;
    }

    /// `textcolor`.
    pub fn set_color(&mut self, color: u32) {
        self.pen.style.color = color & 0xff_ffff;
    }

    /// `textspeed`.
    pub fn set_delay(&mut self, delay: Option<u32>) {
        self.delay = delay;
    }

    /// Time for each character, or `None` for the player's speed.
    pub fn delay(&self) -> Option<u32> {
        self.delay
    }

    /// `tateyoko`. Ponscripter's layout stays horizontal.
    pub fn set_vertical(&mut self, vertical: bool) {
        self.pen.vertical = vertical && self.painter.rules.layout == Layout::Grid;
        self.pen.clear(&self.painter.rules);
    }

    /// Starts a new page.
    pub fn clear(&mut self) {
        self.surface.fill(self.surface.rect(), 0);
        self.pen.clear(&self.painter.rules);
        self.page.clear();
        self.page_half_width = false;
        self.page_color = None;
        self.links.clear();
    }

    /// `locate`, in full-width characters. `None` leaves that direction alone.
    pub fn locate(&mut self, x: Option<i32>, y: Option<i32>) {
        let pen = &mut self.pen;
        let limit = |v: i32| v.clamp(0, 10_000);
        let (mut along, mut across) = (x.map(limit), y.map(limit));
        if pen.vertical {
            let lines = pen.style.cells()[0];
            (along, across) = (across, along.map(|x| lines - 1 - x));
        }
        let mut unit = (2, 1);
        if self.painter.is_ponscripter() {
            let look = self.painter.look(pen);
            unit = (look.size + pen.style.space[0], self.painter.line_pitch(pen));
        }
        if let Some(along) = along {
            pen.along = (along * unit.0) as f32;
        }
        if let Some(across) = across {
            pen.across = across * unit.1;
        }
    }

    /// `h_locate`, in pixels from the corner of the window. Only for Ponscripter's layout.
    pub fn locate_pixels(&mut self, x: Option<i32>, y: Option<i32>) {
        if self.painter.is_ponscripter() {
            self.pen.along = x.map_or(self.pen.along, |x| x as f32);
            self.pen.across = y.unwrap_or(self.pen.across);
        }
    }

    /// Top left corner of the next character on the screen, for the click-wait cursor.
    pub fn cursor(&self) -> (i32, i32) {
        self.painter.position(&Pen {
            ruby: false,
            ..self.pen.clone()
        })
    }

    /// Where the next line begins on the screen.
    pub fn next_line(&self) -> (i32, i32) {
        let mut pen = Pen {
            ruby: false,
            ..self.pen.clone()
        };
        self.painter.new_line(&mut pen);
        self.painter.position(&pen)
    }

    /// Top left corner of the character before the next one. Not for Ponscripter's layout.
    pub fn last_character(&self) -> (i32, i32) {
        self.pen.last
    }

    /// Whether `lines` or fewer lines are left on the page, counting the present one.
    pub fn is_page_ending(&self, lines: i32) -> bool {
        self.painter.is_page_ending(&self.pen, lines)
    }

    /// Place of the next character as `locate` counts it.
    pub fn place(&self) -> (i32, i32) {
        let pen = &self.pen;
        let (x, y) = self.cursor();
        let [width, height] = pen.style.pitch();
        if self.painter.is_ponscripter() {
            return ((x - pen.style.x) / width, (y - pen.style.y) / height);
        }
        let along = (pen.along / 2.0) as i32;
        if pen.vertical {
            (pen.style.cells()[0] - 1 - pen.across, along)
        } else {
            (along, pen.across)
        }
    }

    pub fn is_line_empty(&self) -> bool {
        self.pen.is_line_empty()
    }

    /// Gives the window a line of text, in place of what is left of the previous one.
    pub fn feed(&mut self, text: Vec<u8>, mode: TextMode) {
        self.pen.ruby = self.painter.rules.ruby.is_some();
        let text = if self.painter.is_ponscripter() {
            let text = translate_tags(&text);
            if self.pen.along == 0.0 && self.pen.across == 0 {
                self.painter.set_indent(&mut self.pen, &text);
            }
            text
        } else {
            text
        };
        self.line = Line {
            text,
            half_width: mode != TextMode::Plain,
            word_start: true,
            ..Line::default()
        };
    }

    /// Takes away what is left of the line, so that a subroutine can show text of its own.
    pub fn pause_line(&mut self) -> PausedLine {
        PausedLine(std::mem::take(&mut self.line))
    }

    /// Goes on with a line at the present position.
    pub fn resume_line(&mut self, line: PausedLine) {
        self.line = line.0;
    }

    /// Takes away the whole page with its picture, so that the window can show other text.
    pub fn pause_page(&mut self) -> PausedPage {
        let empty = Surface::new(self.surface.width(), self.surface.height(), 0);
        let paused = PausedPage {
            pen: self.pen.clone(),
            surface: std::mem::replace(&mut self.surface, empty),
            page: std::mem::take(&mut self.page),
            page_half_width: self.page_half_width,
            page_color: self.page_color,
            line: std::mem::take(&mut self.line),
            links: self.links.clone(),
        };
        self.clear();
        paused
    }

    /// Brings a page back in place of the present one.
    pub fn resume_page(&mut self, paused: PausedPage) {
        self.pen = paused.pen;
        self.surface = paused.surface;
        self.page = paused.page;
        self.page_half_width = paused.page_half_width;
        self.page_color = paused.page_color;
        self.line = paused.line;
        // The commands about links could not run in the meantime.
        self.links = paused.links;
    }

    /// Draws the next character, or finds the next wait.
    pub fn step(&mut self) -> Step {
        if self.painter.is_ponscripter() {
            self.step_pons()
        } else {
            self.step_grid()
        }
    }

    /// The end of a script line of text. An empty line does not count, and neither does one
    /// that ends in `/`.
    pub fn end_line(&mut self) {
        if !self.line.continued {
            // A link must end on its line of the script.
            self.links.open = None;
            if !self.pen.is_line_empty() {
                self.br();
            }
        }
    }

    /// `br`: a new line even if this one is empty.
    pub fn br(&mut self) {
        self.page.push(b'\n');
        self.painter.new_line(&mut self.pen);
    }

    /// Ponscripter's `br2`: a new line whose height is this percentage of the usual one.
    pub fn br_percent(&mut self, percent: i32) {
        let size = self.pen.style.size[0].max(self.pen.style.size[1]);
        let old = self.pen.inline_size;
        self.pen.inline_size = size
            .saturating_mul(percent)
            .saturating_div(100)
            .clamp(1, 1024);
        self.br();
        self.pen.inline_size = old;
    }

    /// The text of this page, to save it or to show it again with
    /// [`show_page`](Self::show_page). Its bytes are the game's text with marks of our own.
    pub fn page(&self) -> &[u8] {
        &self.page
    }

    /// Replaces the page, without any waits. With `color` all of it has that colour, as for
    /// the text history.
    pub fn show_page(&mut self, page: &[u8], color: Option<u32>) {
        self.clear();
        let own_color = self.pen.style.color;
        self.feed(Vec::new(), TextMode::Plain);
        self.line.replaying = true;
        self.line.fixed_color = color.map(|c| c & 0xff_ffff);
        self.line.text = page.to_vec();
        if self.painter.is_ponscripter() {
            self.painter.set_indent(&mut self.pen, page);
        }
        while self.step() != Step::Done {}
        self.line = Line::default();
        self.pen.style.color = own_color;
    }

    /// Adds a character of the text to the page.
    fn log(&mut self, bytes: std::ops::Range<usize>) {
        if self.page_half_width != self.line.half_width {
            self.page_half_width = self.line.half_width;
            self.page.push(if self.page_half_width {
                PAGE_HALF_WIDTH
            } else {
                PAGE_NORMAL
            });
        }
        let color = self.pen.style.color;
        if self.page_color != Some(color) {
            self.page_color = Some(color);
            self.page.push(PAGE_COLOR);
            self.page.extend(format!("#{color:06x}").bytes());
        }
        self.page.extend_from_slice(&self.line.text[bytes]);
    }

    fn drawn(&self) -> Step {
        Step::Drawn { wait: self.delay }
    }

    fn click(&self) -> Step {
        let at_end = self.line.rest().iter().all(|b| matches!(b, b' ' | b'\t'));
        Step::Click { at_end }
    }

    /// The step after a `clickstr` character.
    fn click_or_page(&self) -> Step {
        let lines = self.painter.rules.click_page_lines;
        if self.painter.is_page_ending(&self.pen, lines) {
            Step::NewPage
        } else {
            self.click()
        }
    }

    /// Reads a mark of a saved page. Returns whether there was one.
    fn replay_mark(&mut self) -> bool {
        match self.line.rest() {
            [PAGE_HALF_WIDTH, ..] => self.line.half_width = true,
            [PAGE_NORMAL, ..] => self.line.half_width = false,
            [PAGE_COLOR, digits @ ..] => {
                if let Some(color) = parse_color(digits) {
                    self.line.at += 7;
                    self.pen.style.color = self.line.fixed_color.unwrap_or(color);
                }
            }
            [b'\n', ..] => {
                self.br();
                self.line.word_start = true;
            }
            _ => return false,
        }
        self.line.at += 1;
        true
    }

    /// Reads `!s`, `!w` or `!d` after the `!`. `Some(None)` means that it needs no wait.
    fn inline_wait(&mut self) -> Option<Option<Step>> {
        let kind = *self.line.rest().first()?;
        if !matches!(kind, b's' | b'w' | b'd') {
            return None;
        }
        self.line.at += 1;
        if kind == b's' && self.line.rest().first() == Some(&b'd') {
            self.line.at += 1;
            self.delay = None;
            return Some(None);
        }
        let ms = self.line.number();
        self.line.skip_space();
        if kind == b's' {
            self.delay = Some(ms);
            return Some(None);
        }
        let click_ends = kind == b'd';
        Some(Some(Step::Wait { ms, click_ends }))
    }

    fn step_grid(&mut self) -> Step {
        let utf8 = self.painter.rules.encoding == Encoding::Utf8;
        loop {
            if self.line.replaying && self.replay_mark() {
                continue;
            }
            let replaying = self.line.replaying;
            let half_width = self.line.half_width;
            let at = self.line.at;
            let rest = &self.line.text[at..];
            let Some((ch, length)) = self.painter.rules.decode(rest) else {
                return Step::Done;
            };
            let next = rest.get(length).copied();
            let mut click = 0;
            match ch {
                '\t' => {
                    self.line.at += 1;
                    continue;
                }
                ' ' if !half_width => {
                    self.line.at += 1;
                    continue;
                }
                '@' if !replaying => {
                    self.line.at += 1;
                    return self.click();
                }
                '\\' if !replaying => {
                    self.line.at += 1;
                    return Step::NewPage;
                }
                '_' if !replaying && !self.line.ignore_click => {
                    // The next character is an ordinary one.
                    self.line.at += 1;
                    if self.painter.rules.click_len(&rest[1..], true) > 0 {
                        self.line.ignore_click = !matches!(next, Some(b'@' | b'\\'));
                        self.line.at += usize::from(!self.line.ignore_click);
                    }
                    continue;
                }
                '!' if !replaying && !half_width => {
                    self.line.at += 1;
                    if let Some(Some(wait)) = self.inline_wait() {
                        return wait;
                    }
                    continue;
                }
                '#' if !replaying => {
                    if let Some(color) = parse_color(rest) {
                        self.line.at += 7;
                        self.pen.style.color = color;
                        continue;
                    }
                }
                '(' if !half_width || is_ruby(rest) => {
                    let ruby = self.painter.open_ruby(&mut self.pen, &self.line.text, at);
                    self.line.ruby = Some(ruby);
                    self.log(at..at + 1);
                    self.line.at += 1;
                    continue;
                }
                '/' if self.line.ruby.is_some() => {
                    self.finish_ruby();
                    continue;
                }
                ')' if self.line.ruby.is_some() => {
                    self.line.ruby = None;
                    self.log(at..at + 1);
                    self.line.at += 1;
                    continue;
                }
                '/' if !replaying && !half_width => {
                    self.line.continued = true;
                    self.line.at += 1;
                    continue;
                }
                // `<number` and `>` mark text buttons.
                '<' if !half_width => {
                    self.line.at += 1;
                    let number = self.line.number();
                    self.log(at..self.line.at);
                    self.links.begin(number);
                    continue;
                }
                '>' if !half_width => {
                    self.links.end();
                    self.log(at..at + 1);
                    self.line.at += 1;
                    continue;
                }
                '^' if utf8 => {
                    self.line.half_width = !half_width;
                    self.line.at += 1;
                    continue;
                }
                '~' if utf8 => {
                    let length = self.painter.toggle_style(&mut self.pen, rest);
                    self.log(at..at + length);
                    self.line.at += length;
                    continue;
                }
                _ => {}
            }

            if !replaying && !self.line.ignore_click {
                click = self.painter.rules.click_len(rest, false);
            }
            let single = length == 1;
            let wraps = if !single {
                self.painter.must_wrap_kinsoku(&self.pen, rest)
            } else {
                let words = half_width || utf8;
                words && self.line.word_start && self.painter.must_wrap_word(&self.pen, rest)
            };
            if wraps {
                self.painter.wrap_grid(&mut self.pen);
            }
            self.log(at..at + length);
            self.line.at += length;
            self.line.ignore_click = false;
            self.line.word_start = !single || ch == ' ';
            if ch == ' ' && self.painter.is_line_full(&self.pen, 0.0) {
                // The space between two words disappears where the line breaks.
                self.painter.wrap_grid(&mut self.pen);
                continue;
            }
            self.put_char(ch, length);

            // Outside half-width text, two single-byte characters appear together.
            let pair = single && !half_width && !utf8 && click == 0;
            if let Some(b) = next.filter(|b| pair && b.is_ascii_alphanumeric()) {
                self.log(at + 1..at + 2);
                self.line.at += 1;
                self.put_char(b.into(), 1);
            }
            return if click > 0 {
                self.click_or_page()
            } else {
                self.drawn()
            };
        }
    }

    /// The colour of new text. Links have one of their own, but not among old pages.
    fn text_color(&self) -> u32 {
        match self.line.fixed_color {
            None if self.links.open.is_some() => self.links.color,
            _ => self.pen.style.color,
        }
    }

    /// Draws a character of the main text and moves on.
    fn put_char(&mut self, ch: char, length: usize) {
        let color = self.pen.style.color;
        self.pen.style.color = self.text_color();
        let target = Some(&mut self.surface);
        self.painter.put_grid(target, &mut self.pen, ch, length);
        self.pen.style.color = color;
        let Some(link) = &mut self.links.open else {
            return;
        };
        let (x, y) = self.pen.last;
        let (right, bottom) = self.painter.position(&self.pen);
        let [width, height] = self.pen.style.size;
        let vertical = self.pen.vertical;
        let area = match vertical {
            false => Rect::new(x, y, right.saturating_sub(x), height),
            true => Rect::new(x, y, width, bottom.saturating_sub(y)),
        };
        link.add_area(area, vertical);
        link.add_glyph(ch, &self.pen, (x, y));
        // The page also has marks and spaces that are not part of the text.
        let text = self
            .line
            .text
            .get(self.line.at.saturating_sub(length)..self.line.at);
        link.text.extend_from_slice(text.unwrap_or_default());
    }

    /// Draws the ruby text above what has just been written.
    fn finish_ruby(&mut self) {
        let Some(mut ruby) = self.line.ruby.take() else {
            return;
        };
        self.pen.offset += ruby.margin;
        self.log(self.line.at..ruby.next);
        self.line.at = ruby.next;
        if self.painter.rules.ruby.is_none() {
            return;
        }
        ruby.pen.style.color = self.text_color();
        let mut text = &self.line.text[ruby.text];
        while let Some((ch, length)) = self.painter.rules.decode(text) {
            let target = Some(&mut self.surface);
            self.painter.put_grid(target, &mut ruby.pen, ch, length);
            if let Some(link) = &mut self.links.open {
                link.add_glyph(ch, &ruby.pen, ruby.pen.last);
            }
            text = &text[length..];
        }
    }

    fn step_pons(&mut self) -> Step {
        loop {
            if self.line.replaying && self.replay_mark() {
                continue;
            }
            let replaying = self.line.replaying;
            let at = self.line.at;
            let rest = &self.line.text[at..];
            if let Some(length) = self.painter.apply_code(&mut self.pen, rest) {
                self.log(at..at + length);
                self.line.at += length;
                continue;
            }
            let Some((ch, length)) = self.painter.decode_ligature(&self.pen, rest) else {
                return Step::Done;
            };
            match rest[0] {
                b'@' if !replaying => {
                    self.line.at += 1;
                    return self.click();
                }
                b'\\' if !replaying => {
                    self.line.at += 1;
                    return Step::NewPage;
                }
                b'_' if !replaying && !self.line.ignore_click => {
                    self.line.at += 1;
                    self.line.ignore_click = true;
                    continue;
                }
                b'!' if !replaying => {
                    self.line.at += 1;
                    match self.inline_wait() {
                        Some(Some(wait)) => return wait,
                        Some(None) => continue,
                        None => self.line.at -= 1,
                    }
                }
                b'#' if !replaying => {
                    if let Some(color) = parse_color(rest) {
                        self.line.at += 7;
                        self.pen.style.color = color;
                        continue;
                    }
                }
                b'/' if !replaying && rest.len() == 1 => {
                    self.line.continued = true;
                    self.line.at += 1;
                    continue;
                }
                _ => {}
            }
            // A saved page has a mark at every line break between words.
            if at > 0 && !replaying && self.painter.must_wrap_pons(&self.pen, &self.line.text, at) {
                self.br();
            }
            let rest = &self.line.text[at..];
            let click = !replaying
                && !self.line.ignore_click
                && self.painter.rules.click_len(rest, false) > 0;
            self.line.ignore_click = false;
            self.log(at..at + length);
            self.line.at += length;
            let target = Some(&mut self.surface);
            self.painter.put_pons(target, &mut self.pen, ch);
            return if click {
                self.click_or_page()
            } else {
                self.drawn()
            };
        }
    }

    /// Draws a string into an image of its own, with one cell for each colour.
    fn draw_string(
        &mut self,
        pen: &Pen,
        text: &[u8],
        colors: &[u32],
        backslash_breaks: bool,
    ) -> (Choice, Pen) {
        let mut end = pen.clone();
        let widest = self.put_string(None, &mut end, text, backslash_breaks);
        let mut area = self.painter.used_area(pen, &end, widest);
        let cells = colors.len().max(1) as i32;
        area.w = area.w.clamp(1, (MAX_IMAGE / cells).max(1));
        area.h = area.h.clamp(1, MAX_IMAGE);
        let mut image = Surface::new((area.w * cells) as u32, area.h as u32, 0);
        for (cell, &color) in (0..).zip(colors) {
            let mut pen = pen.clone();
            pen.style.color = color & 0xff_ffff;
            pen.style.x += cell * area.w - area.x;
            pen.style.y -= area.y;
            self.put_string(Some(&mut image), &mut pen, text, backslash_breaks);
        }
        (Choice { area, image }, end)
    }

    fn put_string(
        &mut self,
        target: Option<&mut Surface>,
        pen: &mut Pen,
        text: &[u8],
        backslash_breaks: bool,
    ) -> f32 {
        if self.painter.is_ponscripter() {
            self.painter
                .put_string_pons(target, pen, text, backslash_breaks)
        } else {
            self.painter
                .put_string_grid(target, pen, text, backslash_breaks);
            pen.along
        }
    }

    /// Draws a choice at the present position and moves to the line below it.
    pub fn add_choice(&mut self, text: &[u8], colors: &[u32]) -> Choice {
        let pen = self.pen.clone();
        let (choice, mut end) = self.draw_string(&pen, text, colors, false);
        self.painter.new_line(&mut end);
        end.along = pen.along;
        self.pen = end;
        choice
    }

    /// Draws text for a sprite (`:s` and `strsp`): one cell for each colour, with colours
    /// multiplied by alpha. The position in `style` is not used. If `single_line` is set, the
    /// window is as wide as the text. Otherwise `\` starts a new line.
    pub fn draw_sprite(
        &mut self,
        text: &[u8],
        style: &Style,
        colors: &[u32],
        single_line: bool,
    ) -> Surface {
        let mut style = Style {
            x: 0,
            y: 0,
            ..style.clone()
        };
        if single_line {
            let rows = style.cells()[1];
            style.extent = Extent::Cells(MAX_IMAGE, rows);
        }
        let pen = Pen::new(style);
        self.draw_string(&pen, text, colors, !single_line).0.image
    }

    /// Width of a string in pixels (`h_textextent`).
    pub fn text_width(&mut self, text: &[u8], style: &Style) -> i32 {
        let mut style = style.clone().bounded();
        style.extent = Extent::Cells(MAX_IMAGE, 1);
        style.shadow = None;
        let pen = Pen::new(style);
        let mut end = pen.clone();
        let widest = self.put_string(None, &mut end, text, false);
        if self.painter.is_ponscripter() {
            widest.ceil() as i32
        } else {
            (end.along * pen.style.pitch()[0] as f32 / 2.0).ceil() as i32
        }
    }

    /// Height in pixels that these lines would take in this window (`h_textheight`).
    pub fn text_height(&mut self, lines: &[&[u8]]) -> i32 {
        let kept = (
            std::mem::replace(&mut self.surface, Surface::new(0, 0, 0)),
            std::mem::take(&mut self.page),
            std::mem::take(&mut self.line),
            self.pen.clone(),
            (self.page_half_width, self.page_color),
            self.delay,
            std::mem::take(&mut self.links),
        );
        self.pen.along = 0.0;
        self.pen.across = 0;
        for (i, line) in lines.iter().enumerate() {
            if i > 0 {
                self.br();
            }
            let line = line.strip_prefix(b"^").unwrap_or(line);
            self.feed(line.to_vec(), TextMode::HalfWidth);
            while self.step() != Step::Done {}
        }
        let lines = if self.painter.is_ponscripter() {
            self.pen.across + self.painter.line_pitch(&self.pen) - self.pen.style.space[1]
        } else {
            (self.pen.across + 1) * self.painter.line_pitch(&self.pen)
        };
        (
            self.surface,
            self.page,
            self.line,
            self.pen,
            (self.page_half_width, self.page_color),
            self.delay,
            self.links,
        ) = kept;
        lines
    }
}

/// Whether half-width text at a `(` has the form `(text/ruby)`.
fn is_ruby(text: &[u8]) -> bool {
    let end = text.iter().position(|&b| b == b')');
    end.is_some_and(|end| text[..end].contains(&b'/'))
}
