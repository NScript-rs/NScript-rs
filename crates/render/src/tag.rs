// SPDX-License-Identifier: GPL-2.0-or-later
// Ported from ONScripter (ONScripter_animation.cpp), Copyright (c) 2001-2020 Ogapee. All
// rights reserved.

//! Image strings such as `:a/3,200,0;bmp\cursor.bmp`.

use crate::rgb;

/// More cells than this are never useful, and a hostile count would waste memory.
const MAX_CELLS: u32 = 10_000;

/// Where the transparency of an image comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Transparency {
    /// `:a` The right half of each cell is a mask, unless the file has its own alpha.
    Alpha,
    /// `:l` The colour of the top left pixel is transparent.
    TopLeft,
    /// `:r` The colour of the top right pixel is transparent.
    TopRight,
    /// `:c` Nothing is transparent.
    Copy,
    /// `:#RRGGBB` This colour is transparent.
    Color(u32),
    /// `:!n` This palette entry is transparent.
    Palette(u32),
    /// `:m<file>` A separate mask image. `None` if the name was not closed with `;`.
    Mask(Option<Vec<u8>>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoopMode {
    Restart,
    StopAtEnd,
    PingPong,
    /// Cells are only changed by script commands.
    Manual,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Animation {
    /// Milliseconds for each cell. Never empty.
    pub durations: Vec<u32>,
    pub loop_mode: LoopMode,
}

impl Animation {
    pub fn cells(&self) -> u32 {
        self.durations.len() as u32
    }
}

/// `:s/width,height,pitch;#RRGGBB…text`: a sprite made of text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextTag {
    /// Character width, character height and extra space. `None` means the current font.
    pub font: Option<[i32; 3]>,
    /// One cell per colour. May be empty.
    pub colors: Vec<u32>,
}

/// A parsed image string.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageTag {
    /// `b`, an ONScripter extension: the image is drawn at half size.
    pub half_size: bool,
    /// `f`, an ONScripter extension: the image is mirrored.
    pub mirrored: bool,
    pub transparency: Transparency,
    pub animation: Animation,
    /// Present for `:s`. `name` is then the text to draw, or a `$` variable for the
    /// caller to look up.
    pub text: Option<TextTag>,
    /// File name, or `>width,height,#RRGGBB…` for a plain rectangle.
    pub name: Vec<u8>,
}

/// Reads one integer argument and returns it with the number of bytes used.
///
/// `:s` sizes are ordinary script expressions, so the interpreter supplies this.
pub type ReadInt<'a> = &'a mut dyn FnMut(&[u8]) -> (i32, usize);

/// Splits an image string into its tag and file name. `default` is what the `transmode`
/// command selected. Malformed tags are read as far as they make sense, as in ONScripter.
pub fn parse_tag(input: &[u8], default: Transparency, read_int: ReadInt<'_>) -> ImageTag {
    let mut tag = ImageTag {
        half_size: false,
        mirrored: false,
        transparency: default,
        animation: Animation {
            durations: vec![0],
            loop_mode: LoopMode::Manual,
        },
        text: None,
        name: Vec::new(),
    };
    let mut c = Cursor(input);

    if c.eat(b':') {
        while c.eat(b' ') {}
        tag.half_size = c.eat(b'b');
        tag.mirrored = c.eat(b'f');
        match c.peek() {
            Some(b's') => {
                c.skip(1);
                let text = parse_text(&mut c, read_int);
                tag.animation.durations = vec![0; text.colors.len().max(1)];
                tag.text = Some(text);
                tag.name = c.0.to_vec();
                return tag;
            }
            Some(b'm') => {
                c.skip(1);
                let name = c.take_until(|b| b == b';' || b == b'\n');
                let closed = c.peek() == Some(b';');
                tag.transparency = Transparency::Mask(closed.then(|| name.to_vec()));
            }
            Some(b'#') => tag.transparency = Transparency::Color(c.color()),
            Some(b'!') => {
                c.skip(1);
                tag.transparency = Transparency::Palette(c.number());
            }
            Some(kind) => {
                let transparency = match kind {
                    b'a' => Some(Transparency::Alpha),
                    b'l' => Some(Transparency::TopLeft),
                    b'r' => Some(Transparency::TopRight),
                    b'c' => Some(Transparency::Copy),
                    _ => None,
                };
                if let Some(transparency) = transparency {
                    tag.transparency = transparency;
                    c.skip(1);
                }
            }
            None => {}
        }
        c.take_until(|b| b == b'/' || b == b';');
    }

    if c.eat(b'/') {
        let cells = c.number();
        if cells == 0 {
            // ONScripter stops here and leaves the sprite without a file name.
            return tag;
        }
        tag.animation = parse_animation(&mut c, cells.min(MAX_CELLS) as usize);
        c.take_until(|b| b == b';');
    }
    c.eat(b';');
    tag.name = c.0.to_vec();
    tag
}

fn parse_animation(c: &mut Cursor<'_>, cells: usize) -> Animation {
    if !c.eat(b',') {
        return Animation {
            durations: vec![0; cells],
            loop_mode: LoopMode::Manual,
        };
    }
    let durations = if c.eat(b'<') {
        // Each number is followed by one separator, and the last by `>`.
        let list = (0..cells).map(|_| {
            let duration = c.number();
            c.skip(1);
            duration
        });
        list.collect()
    } else {
        vec![c.number(); cells]
    };
    c.skip(1);
    let loop_mode = match c.peek() {
        Some(b'0') => LoopMode::Restart,
        Some(b'1') => LoopMode::StopAtEnd,
        Some(b'3') | None => LoopMode::Manual,
        // ONScripter treats every other value like 2.
        Some(_) => LoopMode::PingPong,
    };
    Animation {
        durations,
        loop_mode,
    }
}

fn parse_text(c: &mut Cursor<'_>, read_int: ReadInt<'_>) -> TextTag {
    let mut font = None;
    if c.eat(b'/') {
        let mut values = [0; 3];
        for (i, value) in values.iter_mut().enumerate() {
            if i > 0 {
                while c.eat(b' ') {}
                if !c.eat(b',') {
                    break;
                }
            }
            let (number, used) = read_int(c.0);
            *value = number;
            c.skip(used);
        }
        font = Some(values);
    }
    c.take_until(|b| b == b'#');
    let mut colors = Vec::new();
    while c.peek() == Some(b'#') && colors.len() < MAX_CELLS as usize {
        colors.push(c.color());
    }
    TextTag { font, colors }
}

struct Cursor<'a>(&'a [u8]);

impl<'a> Cursor<'a> {
    fn peek(&self) -> Option<u8> {
        self.0.first().copied()
    }

    fn skip(&mut self, n: usize) {
        self.0 = &self.0[n.min(self.0.len())..];
    }

    fn eat(&mut self, byte: u8) -> bool {
        let found = self.peek() == Some(byte);
        if found {
            self.skip(1);
        }
        found
    }

    fn take_until(&mut self, stop: impl Fn(u8) -> bool) -> &'a [u8] {
        let end = self.0.iter().position(|&b| stop(b));
        let (taken, rest) = self.0.split_at(end.unwrap_or(self.0.len()));
        self.0 = rest;
        taken
    }

    fn number(&mut self) -> u32 {
        let digits = self.take_until(|b| !b.is_ascii_digit());
        digits.iter().fold(0, |n: u32, b| {
            n.saturating_mul(10).saturating_add(u32::from(b - b'0'))
        })
    }

    /// `#RRGGBB`. Digits that are missing or invalid count as 0.
    fn color(&mut self) -> u32 {
        let digit = |i: usize| {
            let c = self.0.get(i).map(|&b| char::from(b));
            c.and_then(|c| c.to_digit(16)).unwrap_or(0) as u8
        };
        let [r, g, b] = [1, 3, 5].map(|i| digit(i) << 4 | digit(i + 1));
        self.skip(7);
        rgb(r, g, b)
    }
}

/// Reads `>width,height,#RRGGBB…`, a rectangle with one or more vertical bands.
pub(crate) fn parse_rectangle(name: &[u8]) -> Option<(u32, u32, Vec<u32>)> {
    let mut c = Cursor(name);
    if !c.eat(b'>') {
        return None;
    }
    let [w, h] = [(); 2].map(|()| {
        // Calculated sizes can hold decimals, which are cut off.
        let field = c.take_until(|b| b == b',' || b == b'\n');
        c.eat(b',');
        let digits = field.iter().take_while(|&&b| b != b'.');
        digits.filter(|b| b.is_ascii_digit()).fold(0, |n: u32, b| {
            n.saturating_mul(10).saturating_add(u32::from(b - b'0'))
        })
    });
    let mut colors = Vec::new();
    loop {
        while c.eat(b' ') || c.eat(b'\t') {}
        if c.peek() != Some(b'#') {
            return Some((w, h, colors));
        }
        colors.push(c.color());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(input: &str) -> ImageTag {
        let mut literal = |bytes: &[u8]| {
            let negative = bytes.first() == Some(&b'-');
            let digits = bytes[usize::from(negative)..]
                .iter()
                .take_while(|b| b.is_ascii_digit())
                .count();
            let used = digits + usize::from(negative);
            let text = std::str::from_utf8(&bytes[..used]).unwrap();
            (text.parse().unwrap_or(0), used)
        };
        parse_tag(input.as_bytes(), Transparency::TopLeft, &mut literal)
    }

    fn name(tag: &ImageTag) -> &str {
        std::str::from_utf8(&tag.name).unwrap()
    }

    #[test]
    fn plain_names_use_the_default() {
        let tag = parse("bmp\\a.bmp");
        assert_eq!(tag.transparency, Transparency::TopLeft);
        assert_eq!(tag.animation.cells(), 1);
        assert_eq!(tag.animation.loop_mode, LoopMode::Manual);
        assert_eq!(name(&tag), "bmp\\a.bmp");
    }

    #[test]
    fn transparency_kinds() {
        for (text, want) in [
            (":a;x", Transparency::Alpha),
            (":l;x", Transparency::TopLeft),
            (":r;x", Transparency::TopRight),
            (":c;x", Transparency::Copy),
            (": c;x", Transparency::Copy),
            (":#1a2B3c;x", Transparency::Color(0xff1a_2b3c)),
            (":!12;x", Transparency::Palette(12)),
            (
                ":mmask.bmp;x",
                Transparency::Mask(Some(b"mask.bmp".to_vec())),
            ),
            (":;x", Transparency::TopLeft),
        ] {
            let tag = parse(text);
            assert_eq!(tag.transparency, want, "{text}");
            assert_eq!(name(&tag), "x", "{text}");
        }
        assert_eq!(parse(":mmask").transparency, Transparency::Mask(None));
        let tag = parse(":bfa;x");
        assert!(tag.half_size && tag.mirrored);
        assert_eq!(tag.transparency, Transparency::Alpha);
    }

    #[test]
    fn animations() {
        let tag = parse(":l/3,160,2;cursor0.bmp");
        assert_eq!(tag.animation.durations, [160; 3]);
        assert_eq!(tag.animation.loop_mode, LoopMode::PingPong);
        assert_eq!(name(&tag), "cursor0.bmp");

        let tag = parse(":a/3,<100,200,300>,0;x");
        assert_eq!(tag.animation.durations, [100, 200, 300]);
        assert_eq!(tag.animation.loop_mode, LoopMode::Restart);
        assert_eq!(name(&tag), "x");

        let tag = parse(":a/2;x");
        assert_eq!(tag.animation.durations, [0, 0]);
        assert_eq!(tag.animation.loop_mode, LoopMode::Manual);

        let tag = parse("/2,50,1;x");
        assert_eq!(tag.animation.loop_mode, LoopMode::StopAtEnd);
        assert_eq!(name(&tag), "x");

        assert_eq!(parse(":a/4000000000,1,0;x").animation.cells(), MAX_CELLS);
        assert_eq!(name(&parse(":a/0,1,0;x")), "");
    }

    #[test]
    fn text_sprites() {
        let tag = parse(":s/26,24,-2;#FFFFFF#ffff00Start; here");
        assert_eq!(name(&tag), "Start; here");
        assert_eq!(tag.animation.cells(), 2);
        let text = tag.text.unwrap();
        assert_eq!(text.font, Some([26, 24, -2]));
        assert_eq!(text.colors, [0xffff_ffff, 0xffff_ff00]);

        let tag = parse(":s;#FFFFFF$5");
        assert_eq!(tag.text.as_ref().unwrap().font, None);
        assert_eq!(name(&tag), "$5");
        assert!(parse(":s;abc").text.unwrap().colors.is_empty());
    }

    #[test]
    fn rectangles() {
        let (white, red) = (0xffff_ffff, 0xffff_0000);
        assert_eq!(
            parse_rectangle(b">100,20.5,#FFFFFF #ff0000"),
            Some((100, 20, vec![white, red]))
        );
        assert_eq!(parse_rectangle(b"a.bmp"), None);
        assert_eq!(parse_rectangle(b">"), Some((0, 0, vec![])));
    }

    #[test]
    fn no_prefix_panics() {
        for text in [
            ":bfa/3,<100,200,300>,0;x",
            ":s/26,24,0;#FFFFFF#FFFF00text",
            ":m;x",
            ":#12;",
        ] {
            for end in 0..text.len() {
                parse(&text[..end]);
            }
        }
    }
}
