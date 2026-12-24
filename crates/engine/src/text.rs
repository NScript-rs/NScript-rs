// SPDX-License-Identifier: GPL-2.0-or-later

//! The text window: how text appears, the waits in it, and the commands that change its look.

use std::collections::HashMap;

use nscript_render::{Animation, Rect, Sprite, Window};
use nscript_text::{Extent, Font, Fonts, Layout, PausedLine, Rules, Step, Style, TextWindow};
use nscript_vm::{Result, Vm};

use crate::{
    Engine,
    args::Args,
    engine::{TextWait, Wait, area_of},
    images,
};

/// Time for each character in milliseconds, before the script changes it.
const DEFAULT_SPEEDS: [i32; 3] = [40, 20, 10];
/// Characters that Ponscripter's word `basic` stands for in these commands.
const BASIC_INDENTS: &str = "(—‘“「『（～｢";
const BASIC_BREAKS: &str = " -–—";

/// A `textgosub` call in the middle of text.
pub(crate) struct TextCall {
    /// Depth of the interpreter when the call is done.
    pub depth: usize,
    line: PausedLine,
}

/// The picture shown while a click is awaited.
#[derive(Clone, Debug, Default)]
struct Cursor {
    /// Empty for the default one.
    name: Vec<u8>,
    /// The outer `None` means that the image is not loaded yet.
    sprite: Option<Option<Sprite>>,
    x: i32,
    y: i32,
    /// On the screen, instead of from the end of the text.
    absolute: bool,
}

/// Everything about text that is not in the text window itself.
pub(crate) struct TextSettings {
    /// `defaultspeed`: slow, normal and fast.
    speeds: [i32; 3],
    /// The one of them that the player chose.
    pub speed: usize,
    /// `h_speedpercent`.
    speed_percent: i32,
    /// `autoclick`: a wait for a click ends by itself after this time.
    autoclick: Option<i32>,
    /// Pages turn by themselves, after `automode_time` in milliseconds. A negative time is for
    /// each character.
    pub automatic: bool,
    automatic_time: i32,
    /// Characters since the last wait for a click.
    characters: i32,
    /// `selectcolor`, for a choice without and with the pointer on it.
    choice_colors: [u32; 2],
    pub shade_distance: [i32; 2],
    /// `spfont`: size, space, whether bold and whether with a shadow, for sprites made of text.
    sprite_font: Option<([i32; 2], [i32; 2], bool, bool)>,
    /// For `@` and for `\`.
    cursors: [Cursor; 2],
    /// `h_defwindow`: the arguments after the name.
    windows: HashMap<Vec<u8>, Vec<nscript_script::ArgValue>>,
    /// When the next character is due.
    next_character: u64,
    /// A click showed the rest of the text up to the next wait.
    rushed: bool,
    /// Part of the screen where text or the cursor changed.
    stale: Option<Rect>,
    /// Where the cursor is on the screen.
    cursor_area: Option<Rect>,
}

impl TextSettings {
    pub fn new(vm: &Vm) -> Self {
        Self {
            speeds: DEFAULT_SPEEDS,
            speed: 1,
            speed_percent: 100,
            autoclick: None,
            automatic: false,
            automatic_time: 1000,
            characters: 0,
            choice_colors: [0xaaaaaa, 0xffffff],
            shade_distance: usual_shadow(vm),
            sprite_font: None,
            cursors: Default::default(),
            windows: HashMap::new(),
            next_character: 0,
            rushed: false,
            stale: None,
            cursor_area: None,
        }
    }

    /// How long a wait for a click lasts if the player does nothing.
    pub fn time_for_page(&self) -> Option<i32> {
        match self.automatic_time {
            _ if !self.automatic => self.autoclick,
            time if time < 0 => Some(time.saturating_neg().saturating_mul(self.characters)),
            time => Some(time),
        }
    }

    pub fn save_cursors(&self) -> [nscript_saves::Cursor; 2] {
        self.cursors.clone().map(|cursor| nscript_saves::Cursor {
            image: cursor.name,
            relative: (!cursor.absolute).into(),
            x: cursor.x,
            y: cursor.y,
        })
    }

    pub fn load_cursors(&mut self, cursors: [nscript_saves::Cursor; 2]) {
        self.cursors = cursors.map(|cursor| Cursor {
            name: cursor.image,
            sprite: None,
            x: cursor.x,
            y: cursor.y,
            absolute: cursor.relative != 1,
        });
    }
}

/// Where shadows fall unless `shadedistance` moves them. NScripter puts them to the right only,
/// ONScripter also down.
pub(crate) fn usual_shadow(vm: &Vm) -> [i32; 2] {
    [1, vm.dialect().is_ponscripter().into()]
}

pub(crate) fn new_window(vm: &Vm, font: Font) -> TextWindow {
    let layout = match vm.dialect().is_ponscripter() {
        true => Layout::Ponscripter,
        false => Layout::Grid,
    };
    let rules = Rules::new(vm.dialect().encoding, layout);
    let (width, height) = (vm.header().width, vm.header().height);
    let mut window = TextWindow::new(width, height, Fonts::new(font), rules);
    let style = Style {
        x: 21,
        bold: true,
        shadow: Some(usual_shadow(vm)),
        ..Style::default()
    };
    window.set_style(style, None);
    window
}

/// Changes a full-width exclamation mark before a text speed, as in `！sd`, to `!`. The Chinese
/// translation of Ciconia writes it so.
fn half_width_speeds(text: Vec<u8>) -> Vec<u8> {
    let mark = "！s".as_bytes();
    let mut result = Vec::with_capacity(text.len());
    let mut rest = &text[..];
    while let Some((&first, after)) = rest.split_first() {
        match rest.strip_prefix(mark) {
            Some(speed @ [b'd' | b'0'..=b'9', ..]) => {
                result.extend(b"!s");
                rest = speed;
            }
            _ => {
                result.push(first);
                rest = after;
            }
        }
    }
    result
}

impl Engine {
    /// Carries out a command that is about text. Returns whether it is one.
    pub(crate) fn text_command(&mut self, name: &str, a: Args<'_>) -> Result<bool> {
        match name {
            "setwindow" | "setwindow3" => {
                let extent = Extent::Cells(a.int(2), a.int(3));
                let place = Args(a.0.get(12..).unwrap_or_default());
                self.set_window(a, extent, [a.int(4), a.int(5)], 6, place);
            }
            "setwindow2" => {
                match a.color(0) {
                    Some(color) => {
                        let area = match &self.window {
                            Some(Window::Shade { area, .. }) => *area,
                            Some(Window::Image(sprite)) => area_of(sprite),
                            None => self.screen.rect(),
                        };
                        self.window = Some(Window::Shade { area, color });
                    }
                    None => self.set_window_image(a.bytes(0), None),
                }
                self.redraw_all();
            }
            "h_defwindow" => {
                let window = a.0.get(1..).unwrap_or_default();
                self.text_settings
                    .windows
                    .insert(a.bytes(0).to_vec(), window.to_vec());
            }
            "h_usewindow" | "h_usewindow3" => {
                if let Some(window) = self.text_settings.windows.get(a.bytes(0)).cloned() {
                    let a = Args(&window);
                    let extent = Extent::Pixels(a.int(2), a.int(3));
                    let place = Args(a.0.get(11..).unwrap_or_default());
                    self.set_window(a, extent, [a.int(4); 2], 5, place);
                }
            }
            "erasetextwindow" => self.window_hiding = a.int(0),
            "texton" | "textoff" => {
                let shown = name == "texton";
                let chip = self.extras.window_sprite;
                if let Some(sprite) = chip.and_then(|n| self.scene.sprites.get_mut(&n)) {
                    sprite.visible = shown;
                }
                if shown != self.text_shown {
                    self.show_window(shown);
                } else if chip.is_some() {
                    self.redraw_all();
                }
            }
            "textclear" => self.new_page(),

            "br" => self.text.br(),
            "locate" => self.text.locate(Some(a.int(0)), Some(a.int(1))),
            "h_locate" => {
                let place = |i| Some(a.int(i)).filter(|&v| v >= 0);
                self.text.locate_pixels(place(0), place(1));
            }
            "h_centreline" => {
                let width = self.text.text_width(a.bytes(0), &self.text.style().clone());
                let x = (self.screen.width() as i32 - width) / 2 - self.text.style().x;
                self.text.locate_pixels(Some(x), None);
            }
            "getcursorpos" => {
                let (x, y) = self.text.cursor();
                self.store(a.target(0), x)?;
                self.store(a.target(1), y)?;
            }
            "getnextline" => {
                let (x, y) = self.text.next_line();
                self.store(a.target(0), x)?;
                self.store(a.target(1), y)?;
            }
            // The name of the font is not used. With only a name, the look is that of the text
            // window, as with `clear`.
            "spfont" => {
                self.text_settings.sprite_font = (a.len() > 1).then(|| {
                    let size = [a.int(1), a.int(2)];
                    (size, [a.int(3), a.int(4)], a.int(5) != 0, a.int(6) != 0)
                });
            }
            "h_textextent" => {
                let mut style = self.text.style().clone();
                if a.len() > 4 {
                    style.size = [a.int(2), a.int(3)];
                    style.space[0] = a.int(4);
                }
                let width = self.text.text_width(a.bytes(1), &style);
                self.store(a.target(0), width)?;
            }
            "h_textheight" => {
                let lines: Vec<_> = (1..a.len()).map(|i| a.bytes(i)).collect();
                let height = self.text.text_height(&lines);
                self.store(a.target(0), height)?;
            }
            "texec" => match self.text_wait {
                TextWait::NewPage => self.new_page(),
                TextWait::ClickAtLineEnd => self.text.end_line(),
                TextWait::Click | TextWait::None => {}
            },

            "textcolor" => {
                if let Some(color) = a.color(0) {
                    self.text.set_color(hex(color));
                }
            }
            "textspeed" => self.text.set_delay(u32::try_from(a.int(0)).ok()),
            "textspeeddefault" => self.text.set_delay(None),
            "defaultspeed" => self.text_settings.speeds = [a.int(0), a.int(1), a.int(2)],
            "h_speedpercent" => self.text_settings.speed_percent = a.int(0).max(1),
            "autoclick" => self.text_settings.autoclick = Some(a.int(0)).filter(|&t| t > 0),
            "automode_time" => self.text_settings.automatic_time = a.int(0),
            "shadedistance" => {
                self.text_settings.shade_distance = [a.int(0), a.int(1)].map(|d| match d {
                    0 => 1,
                    d => d,
                });
            }
            "tateyoko" => self.text.set_vertical(a.int(0) != 0),
            "indent" => self.text.rules_mut().indent = a.int(0),
            "clickstr" => {
                let chars = self.characters(a.bytes(0));
                let rules = self.text.rules_mut();
                rules.click_chars = chars;
                rules.click_page_lines = a.int(1);
            }
            "kinsoku" => self.text.rules_mut().kinsoku = a.is_word(0, b"on"),
            "addkinsoku" => {
                let (start, end) = (self.characters(a.bytes(0)), self.characters(a.bytes(1)));
                let rules = self.text.rules_mut();
                rules.no_line_start.extend(start);
                rules.no_line_end.extend(end);
            }
            "rubyon" => {
                let size = (a.len() >= 2).then(|| [a.int(0), a.int(1)]);
                self.text.rules_mut().ruby = Some(size);
                self.saving.ruby_font = a.bytes(2).to_vec();
            }
            "lookbackflush" => self.saving.pages.clear(),
            "rubyoff" => self.text.rules_mut().ruby = None,
            "h_mapfont" => {
                let font = crate::Assets::read(&mut self.files, a.bytes(1)).and_then(Font::new);
                if let (Some(font), Ok(number)) = (font, usize::try_from(a.int(0))) {
                    self.text.fonts_mut().map(number, font);
                }
            }
            "h_fontstyle" => {
                let face = self.text.rules().default_face;
                self.text.rules_mut().default_face = font_style(a.bytes(0), face);
            }
            "h_indentstr" | "pindentstr" => {
                let basic = a
                    .is_word(0, b"basic")
                    .then(|| BASIC_INDENTS.chars().collect());
                let chars = basic.unwrap_or_else(|| self.characters(a.bytes(0)));
                self.text.rules_mut().indent_chars = chars;
            }
            "h_breakstr" | "pbreakstr" => {
                let basic = a
                    .is_word(0, b"basic")
                    .then(|| BASIC_BREAKS.chars().collect());
                let chars = basic.unwrap_or_else(|| self.characters(a.bytes(0)));
                self.text.rules_mut().break_chars = chars;
            }
            "h_ligate" => self.set_ligature(a),

            "selectcolor" => {
                if let (Some(on), Some(off)) = (a.color(0), a.color(1)) {
                    self.text_settings.choice_colors = [hex(off), hex(on)];
                }
            }
            "setcursor" | "abssetcursor" => {
                let number = usize::from(a.int(0) != 0);
                self.text_settings.cursors[number] = Cursor {
                    name: a.bytes(1).to_vec(),
                    sprite: None,
                    x: a.int(2),
                    y: a.int(3),
                    absolute: name == "abssetcursor",
                };
            }
            "strsp" | "strsph" => self.load_text_sprite(a, name == "strsp"),
            _ => return Ok(false),
        }
        Ok(true)
    }

    /// `setwindow` and similar commands. `rest` is the index of the spaces between characters,
    /// after which all of them have the same arguments. `place` is where the window is.
    fn set_window(
        &mut self,
        a: Args<'_>,
        extent: Extent,
        size: [i32; 2],
        rest: usize,
        place: Args<'_>,
    ) {
        let style = Style {
            x: a.int(0),
            y: a.int(1),
            extent,
            size,
            space: [a.int(rest), a.int(rest + 1)],
            bold: a.int(rest + 3) != 0,
            shadow: (a.int(rest + 4) != 0).then_some(self.text_settings.shade_distance),
            ..Style::default()
        };
        self.text
            .set_style(style, u32::try_from(a.int(rest + 2)).ok());
        self.text.clear();
        self.forget_links();
        self.saving.pages.clear();
        let (x, y) = (place.int(0), place.int(1));
        match a.color(rest + 5) {
            // Without an image the old one stays, but not a plain window.
            None if a.bytes(rest + 5).is_empty() => match &mut self.window {
                Some(Window::Image(sprite)) => (sprite.x, sprite.y) = (x, y),
                window => *window = None,
            },
            Some(color) => {
                let width = place.int(2).saturating_sub(x).saturating_add(1);
                let height = place.int(3).saturating_sub(y).saturating_add(1);
                let area = Rect::new(x, y, width, height);
                self.window = Some(Window::Shade { area, color });
            }
            None => self.set_window_image(a.bytes(rest + 5), Some((x, y))),
        }
        self.text_shown = false;
        self.redraw_all();
    }

    /// Without a place the new image takes that of the old one.
    pub(crate) fn set_window_image(&mut self, name: &[u8], place: Option<(i32, i32)>) {
        self.saving.names.window = name.to_vec();
        let old = match &self.window {
            Some(Window::Image(sprite)) => (sprite.x, sprite.y),
            Some(Window::Shade { area, .. }) => (area.x, area.y),
            None => (0, 0),
        };
        let sprite = self.load_image_string(name);
        self.window = sprite.map(|mut sprite| {
            (sprite.x, sprite.y) = place.unwrap_or(old);
            Window::Image(sprite)
        });
    }

    fn set_ligature(&mut self, a: Args<'_>) {
        let sequence = a.bytes(0);
        let ch = match (a.find_int(1), a.bytes(1)) {
            (Some(code), _) => char::from_u32(code as u32),
            (None, text) => self.characters(text).first().copied(),
        };
        let is_removal = a.is_word(1, b"remove");
        let ligatures = &mut self.text.rules_mut().ligatures;
        match ch {
            _ if a.len() < 2 => {
                ligatures.add_set(&String::from_utf8_lossy(sequence));
            }
            _ if is_removal => ligatures.remove(sequence),
            Some(ch) => ligatures.add(sequence, ch),
            None => {}
        }
    }

    /// The characters of a string argument. One mark for half-width text at the start does not
    /// count.
    pub(crate) fn characters(&self, text: &[u8]) -> Vec<char> {
        let text = text.strip_prefix(b"^").unwrap_or(text);
        self.decode(text).chars().collect()
    }

    fn load_text_sprite(&mut self, a: Args<'_>, visible: bool) {
        let style = Style {
            x: 0,
            y: 0,
            extent: Extent::Cells(a.int(4), a.int(5)),
            size: [a.int(6), a.int(7)],
            space: [a.int(8), a.int(9)],
            color: 0xffffff,
            bold: a.int(10) != 0,
            shadow: (a.int(11) != 0).then_some(self.text_settings.shade_distance),
        };
        let mut colors: Vec<_> = (12..a.len()).filter_map(|i| a.color(i)).map(hex).collect();
        if colors.is_empty() {
            colors.push(0xffffff);
        }
        let image = self.text.draw_sprite(a.bytes(1), &style, &colors, false);
        let mut sprite = Sprite::from_premultiplied(image, still(colors.len()), self.now);
        (sprite.x, sprite.y, sprite.visible) = (a.int(2), a.int(3), visible);
        let number = a.int(0) as u32;
        // As in ONScripter, a save does not keep it.
        self.saving.names.sprites.remove(&number);
        self.scene.sprites.insert(number, sprite);
    }

    /// The picture of the present wait for a click, at its place.
    pub(crate) fn click_cursor(&mut self) -> Option<Sprite> {
        let number = self.cursor_number()?;
        if self.text_settings.cursors[number].sprite.is_none() {
            let mut name = self.text_settings.cursors[number].name.clone();
            if name.is_empty() {
                name = format!(":l/3,160,2;cursor{number}.bmp").into_bytes();
            }
            let sprite = self.load_image_string(&name);
            self.text_settings.cursors[number].sprite = Some(sprite);
        }
        let end = self.text.cursor();
        let cursor = &self.text_settings.cursors[number];
        let start = if cursor.absolute { (0, 0) } else { end };
        let mut sprite = cursor.sprite.clone()??;
        sprite.x = start.0.saturating_add(cursor.x);
        sprite.y = start.1.saturating_add(cursor.y);
        self.text_settings.cursor_area = Some(area_of(&sprite));
        Some(sprite)
    }

    /// Which of the two cursors is on the screen.
    fn cursor_number(&self) -> Option<usize> {
        match self.wait {
            Wait::TextClick { new_page, .. } => Some(usize::from(new_page)),
            _ => None,
        }
    }

    pub(crate) fn advance_cursor(&mut self) {
        let now = self.now;
        let Some(number) = self.cursor_number() else {
            return;
        };
        if let Some(Some(sprite)) = &mut self.text_settings.cursors[number].sprite
            && sprite.advance(now)
            && let Some(area) = self.text_settings.cursor_area
        {
            self.redraw(area);
        }
    }

    pub(crate) fn text_sprite(&self) -> Sprite {
        Sprite::from_premultiplied(self.text.surface().clone(), still(1), self.now)
    }

    /// Marks the characters between the end of the text before and now as changed.
    fn mark_text(&mut self, before: (i32, i32)) {
        let after = self.text.cursor();
        let style = self.text.style();
        // Room for ruby above, a shadow and slanted or wide letters.
        let margin = style.size[0].max(style.size[1]).saturating_mul(2);
        let left = before.0.min(after.0).saturating_sub(margin);
        let top = before.1.min(after.1).saturating_sub(margin);
        let right = before.0.max(after.0).saturating_add(margin);
        let bottom = before.1.max(after.1).saturating_add(margin);
        self.mark(Rect::new(
            left,
            top,
            right.saturating_sub(left),
            bottom.saturating_sub(top),
        ));
    }

    fn mark(&mut self, area: Rect) {
        let stale = &mut self.text_settings.stale;
        *stale = Some(stale.map_or(area, |stale| {
            let (left, top) = (stale.x.min(area.x), stale.y.min(area.y));
            let end = |start: i32, size| start.saturating_add(size);
            let right = end(stale.x, stale.w).max(end(area.x, area.w));
            let bottom = end(stale.y, stale.h).max(end(area.y, area.h));
            Rect::new(
                left,
                top,
                right.saturating_sub(left),
                bottom.saturating_sub(top),
            )
        }));
    }

    /// Brings new text to the screen.
    pub(crate) fn show_new_text(&mut self) {
        if let Some(area) = self.text_settings.stale.take() {
            self.redraw(area);
            // The first redraw finds out where the cursor is.
            if let Some(cursor) = self
                .text_settings
                .cursor_area
                .filter(|_| self.cursor_number().is_some())
            {
                self.redraw(cursor);
            }
        }
    }

    pub(crate) fn feed_text(&mut self, text: Vec<u8>, mode: nscript_script::TextMode) {
        let text = match self.vm.dialect().is_ponscripter() {
            true => half_width_speeds(text),
            false => text,
        };
        self.text.feed(text, mode);
        self.in_text = true;
        self.text_settings.next_character = self.now.max(self.text_settings.next_character);
    }

    /// Shows the rest of the text up to the next wait at once.
    pub(crate) fn rush_text(&mut self) {
        self.text_settings.rushed = true;
        self.wait = Wait::Nothing;
    }

    /// Goes on with the text until something has to wait.
    pub(crate) fn advance_text(&mut self) -> Result<()> {
        let before = self.text.cursor();
        let step = self.text.step();
        let kind = match step {
            Step::Drawn { wait } => {
                self.mark_text(before);
                self.text_settings.characters += 1;
                self.skips.passed_wait = None;
                if !self.is_skipping() && !self.text_settings.rushed && !self.skips.to_page_end {
                    self.wait_for_character(wait);
                }
                return Ok(());
            }
            Step::Done => {
                self.in_text = false;
                return Ok(());
            }
            Step::Wait { ms, click_ends } => {
                if !self.is_skipping() {
                    self.pause(Some(ms.min(i32::MAX as u32) as i32), click_ends);
                }
                return Ok(());
            }
            Step::Click { at_end: false } => TextWait::Click,
            Step::Click { at_end: true } => TextWait::ClickAtLineEnd,
            Step::NewPage => TextWait::NewPage,
        };
        self.text_settings.rushed = false;
        if let Some(label) = self.text_routine.clone() {
            self.text_wait = kind;
            self.in_text = false;
            let depth = self.vm.depth();
            self.vm.gosub(&label)?;
            let line = self.text.pause_line();
            self.text_calls.push(TextCall { depth, line });
            return Ok(());
        }
        let new_page = kind == TextWait::NewPage;
        if self.is_skipping() || self.skips.to_page_end && !new_page {
            self.end_text_click(new_page);
        } else {
            let time = self.text_settings.time_for_page();
            let until = time.map(|t| self.now + t as u64);
            self.wait = Wait::TextClick { new_page, until };
            self.mark_text(before);
        }
        Ok(())
    }

    fn wait_for_character(&mut self, wait: Option<u32>) {
        let settings = &mut self.text_settings;
        let wait = match wait {
            Some(wait) => wait,
            None => {
                let speed = i64::from(settings.speeds[settings.speed].max(0));
                (speed * 100 / i64::from(settings.speed_percent)) as u32
            }
        };
        // Pictures are shown less often than characters may come, so count from when this one
        // was due, unless the text fell far behind.
        let due = settings.next_character.max(self.now.saturating_sub(100));
        settings.next_character = due + u64::from(wait);
        if settings.next_character > self.now {
            let until = settings.next_character;
            self.wait = Wait::Character { until };
        }
    }

    /// Goes on with text after its `textgosub` routine has returned.
    pub(crate) fn end_text_call(&mut self, call: TextCall) {
        self.text.resume_line(call.line);
        self.text_settings.characters = 0;
        self.in_text = true;
        self.text_wait = TextWait::None;
    }

    pub(crate) fn end_text_click(&mut self, new_page: bool) {
        self.text_settings.next_character = self.now;
        self.text_settings.characters = 0;
        self.extras.page_has_text = false;
        if self.extras.tag_for_page && !new_page {
            self.text.end_line();
        }
        if new_page {
            self.new_page();
        } else if let Some(area) = self.text_settings.cursor_area.take() {
            self.mark(area);
        }
    }

    /// Clears the text and redraws the window.
    pub(crate) fn new_page(&mut self) {
        self.keep_page();
        self.text.clear();
        self.forget_links();
        self.redraw_all();
    }

    /// Forgets text that is only partly shown, for a jump out of it.
    pub(crate) fn reset_text(&mut self) {
        self.in_text = false;
        self.text_calls.clear();
        self.text_wait = TextWait::None;
        self.text_settings.rushed = false;
        self.text.pause_line();
        self.text.clear();
    }

    /// An image of a choice with a cell for each state, and its place. Without `place` it goes
    /// to the present position of the text, which moves below it.
    pub(crate) fn draw_choice(&mut self, text: &[u8], place: Option<(i32, i32)>) -> (Rect, Sprite) {
        let colors = self.text_settings.choice_colors;
        let (area, image) = match place {
            None => {
                let choice = self.text.add_choice(text, &colors);
                (choice.area, choice.image)
            }
            Some((x, y)) => {
                let style = self.text.style().clone();
                let image = self.text.draw_sprite(text, &style, &colors, true);
                let (width, height) = (image.width() as i32 / 2, image.height() as i32);
                (Rect::new(x, y, width, height), image)
            }
        };
        let mut sprite = Sprite::from_premultiplied(image, still(2), self.now);
        (sprite.x, sprite.y) = (area.x, area.y);
        (area, sprite)
    }

    pub(crate) fn load_image_string(&mut self, name: &[u8]) -> Option<Sprite> {
        let mut style = self.text.style().clone();
        if let Some((size, space, bold, shadow)) = self.text_settings.sprite_font {
            (style.size, style.space, style.bold) = (size, space, bold);
            style.shadow = shadow.then_some(self.text_settings.shade_distance);
        }
        images::load_sprite(
            name,
            style,
            &self.transparency,
            &mut self.vm,
            &mut self.files,
            &mut self.text,
            self.now,
        )
    }
}

/// Cells that change only by command.
pub(crate) fn still(cells: usize) -> Animation {
    Animation {
        durations: vec![0; cells],
        loop_mode: nscript_render::LoopMode::Manual,
    }
}

pub(crate) fn rgb_of(color: u32) -> [u8; 3] {
    let [_, r, g, b] = color.to_be_bytes();
    [r, g, b]
}

pub(crate) fn hex([r, g, b]: [u8; 3]) -> u32 {
    u32::from_be_bytes([0, r, g, b])
}

/// `h_fontstyle`: the style number after these letters.
fn font_style(text: &[u8], mut style: u8) -> u8 {
    const ITALIC: u8 = 1;
    const BOLD: u8 = 2;
    const SANS: u8 = 4;
    let text = text.strip_prefix(b"^").unwrap_or(text);
    let mut letters = text.iter();
    style = if text.is_empty() { style } else { 0 };
    while let Some(letter) = letters.next() {
        match letter {
            b'c' => {
                if let Some(digit @ b'0'..=b'7') = letters.next() {
                    style = digit - b'0';
                }
            }
            b'd' => style = 0,
            b'r' => style &= !ITALIC,
            b'i' => style ^= ITALIC,
            b't' => style &= !BOLD,
            b'b' => style ^= BOLD,
            b'f' => style &= !SANS,
            b's' => style ^= SANS,
            _ => {}
        }
    }
    style
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn font_styles() {
        assert_eq!(font_style(b"^ib", 4), 3);
        assert_eq!(font_style(b"c6t", 0), 4);
        assert_eq!(font_style(b"sd", 1), 0);
    }
}
