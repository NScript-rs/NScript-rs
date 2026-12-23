// SPDX-License-Identifier: GPL-2.0-or-later
// Ported from ONScripter (ONScripter_file2.cpp), Copyright (c) 2001-2020 Ogapee. All rights reserved.

//! What a slot save holds. Coordinates are in script units. Flags are 1 for on.

use crate::Format;

/// A numbered variable's number and string.
pub type Variable = (i32, Vec<u8>);

/// What the layout of a slot save takes from the engine and the game.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// The first global variable. A slot holds the variables below it.
    pub global_border: usize,
    /// Sprites: 1000 in every engine here.
    pub sprites: usize,
    /// Extended sprites: 256 in every engine here.
    pub sprites_ex: usize,
    /// Bars, and as many numbers: 100 in every engine here.
    pub params: usize,
    /// Elements of all the arrays the script declares, each dimension counted as declared plus one.
    ///
    /// The file does not say how many there are.
    pub array_elements: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            global_border: 200,
            sprites: 1000,
            sprites_ex: 256,
            params: 100,
            array_elements: 0,
        }
    }
}

/// A slot save.
///
/// The lists whose length [`Limits`] gives are written as long as they are.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Slot {
    pub bold: i32,
    pub shadow: i32,
    /// Right click leaves the game menu enabled.
    pub rmode: i32,
    /// Red, green, blue.
    pub text_color: [i32; 3],
    /// The click-wait cursor and the page-wait cursor.
    pub cursors: [Cursor; 2],
    pub window_effect: i32,
    pub window_effect_duration: i32,
    /// The mask or library of the window effect.
    pub window_effect_image: Vec<u8>,

    pub text_x: i32,
    pub text_y: i32,
    /// Columns and rows of the text window. In Ponscripter, the width and height in pixels.
    pub text_area: [i32; 2],
    /// Width and height. In Ponscripter, the base size and the ruby-less "mod" size.
    pub font_size: [i32; 2],
    pub pitch: [i32; 2],
    /// Red, green, blue.
    pub window_color: [u8; 3],
    /// 0 for a plain colour, 0xff when the window is a picture.
    pub window_alpha: u8,
    pub text_speed_wait: i32,
    /// Left, top, right and bottom of the window, the last two inclusive.
    pub window_rect: [i32; 4],
    pub window_image: Vec<u8>,

    pub background: Vec<u8>,
    /// Left, centre, right.
    pub portraits: [Portrait; 3],
    pub sprites: Vec<Sprite>,
    /// The variables from 0 up to the global border.
    pub variables: Vec<Variable>,
    /// The `gosub` and `for` frames, outermost first.
    pub call_stack: Vec<Frame>,

    pub monochrome: i32,
    /// Red, green, blue.
    pub monochrome_color: [i32; 3],
    pub negative: i32,

    pub midi: Vec<u8>,
    /// The sound of `wave` and `waveloop`.
    pub wave: Vec<u8>,
    /// -1 when no CD track plays.
    pub cd_track: i32,
    pub midi_loop: i32,
    pub wave_loop: i32,
    pub cd_loop: i32,
    pub music_loop: i32,
    pub mp3_save: i32,
    /// The music of `bgm` and `mp3`. The engines leave it empty unless `mp3_save` is on.
    pub music: Vec<u8>,
    /// The `loopbgm` intro and loop.
    pub loop_bgm: [Vec<u8>; 2],

    pub erase_window: i32,
    /// `erase_window` is in mode 2.
    pub erase_window_hide: u8,
    pub bars: Vec<Bar>,
    pub numbers: Vec<Number>,
    /// The picture of `btndef`.
    pub button_image: Vec<u8>,
    /// Every element of every array, in the order the engine holds the arrays.
    pub arrays: Vec<i32>,

    /// Ruby. Not in Ponscripter saves.
    pub ruby_on: i32,
    pub ruby_size: [i32; 2],
    pub ruby_font: Vec<u8>,

    pub sprites_ex: Vec<SpriteEx>,
    /// The x of the three portraits. Read and applied by ONScripter-EN and 07th's Ponscripter.
    pub human_pos: [i32; 3],
    pub underline: i32,

    /// The text of the pages kept for the backlog, oldest first.
    pub text_pages: Vec<Vec<u8>>,
    /// A tag for each page. ONScripter 2.05 and later; not in Ponscripter.
    pub page_tags: Vec<Vec<u8>>,
    /// Ponscripter's second text buffer.
    pub second_text_pages: Vec<Vec<u8>>,

    /// The line of the script, counted from its start.
    pub line: u32,
    /// How many `:` to pass on that line.
    pub command: u32,

    /// Ponscripter's default text encoding number.
    pub ponscripter_encoding: i32,

    /// Fields with no known use, kept so that a file is written back as it was.
    pub unknown: Unknown,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cursor {
    pub image: Vec<u8>,
    /// 1 when the position is relative to the text.
    pub relative: i32,
    pub x: i32,
    pub y: i32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Portrait {
    pub image: Vec<u8>,
    pub x: i32,
    pub y: i32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sprite {
    pub image: Vec<u8>,
    pub x: i32,
    pub y: i32,
    /// 1 when shown. Ponscripter: bit 0 shown, bit 1 enabled, the rest the enable mode.
    pub visible: i32,
    pub cell: i32,
    /// Opacity, 0 to 256. -1 means fully opaque.
    pub alpha: i32,
}

impl Default for Sprite {
    fn default() -> Self {
        Self {
            image: Vec::new(),
            x: 0,
            y: 0,
            visible: 0,
            cell: 0,
            alpha: -1,
        }
    }
}

/// A sprite of `lsp2`, placed by its centre.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpriteEx {
    pub image: Vec<u8>,
    pub x: i32,
    pub y: i32,
    /// Percent.
    pub scale: [i32; 2],
    /// Degrees.
    pub rotation: i32,
    /// As [`Sprite::visible`].
    pub visible: i32,
    /// As [`Sprite::alpha`].
    pub alpha: i32,
    pub blend: i32,
}

impl Default for SpriteEx {
    fn default() -> Self {
        Self {
            image: Vec::new(),
            x: 0,
            y: 0,
            scale: [0, 0],
            rotation: 0,
            visible: 0,
            alpha: -1,
            blend: 0,
        }
    }
}

/// A frame of the call stack. Offsets are bytes from the start of the script.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Frame {
    /// Where `return` goes.
    Call { offset: i32 },
    /// A running `for` loop. `offset` is the start of its body.
    For {
        variable: i32,
        limit: i32,
        step: i32,
        offset: i32,
    },
    /// Ponscripter's `textgosub`. The other engines' saves get a plain call.
    TextGosub { offset: i32, to: i32 },
}

/// A bar of `bar`. An unused one is all zero but for `x`, which is -1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bar {
    pub value: i32,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub max: i32,
    /// Red, green, blue.
    pub color: [u8; 3],
    /// Written as 0.
    pub unknown: u8,
}

impl Default for Bar {
    fn default() -> Self {
        Self {
            value: 0,
            x: -1,
            y: 0,
            width: 0,
            height: 0,
            max: 0,
            color: [0; 3],
            unknown: 0,
        }
    }
}

/// A number of `prnum`. An unused one is all zero but for `x`, which is -1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Number {
    pub value: i32,
    pub x: i32,
    pub y: i32,
    pub font_size: [i32; 2],
    /// Red, green, blue.
    pub color: [u8; 3],
    /// Written as 0.
    pub unknown: u8,
}

impl Default for Number {
    fn default() -> Self {
        Self {
            value: 0,
            x: -1,
            y: 0,
            font_size: [0; 2],
            color: [0; 3],
            unknown: 0,
        }
    }
}

/// Fields with no known use. The defaults are what the engines write.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unknown {
    /// The first integer. `None` writes the usual one: 2 for ONScripter 2.08 and the magic-less
    /// layout, else 1.
    pub revision: Option<i32>,
    /// Before `rmode`: 0. NScripter writes the length of the present page's text in bytes.
    pub after_font_style: i32,
    /// After the portraits: 0, 0, 0.
    pub after_portraits: [i32; 3],
    /// Then, from 2.03: -1, -1, -1.
    pub before_sprites: [i32; 3],
    /// After `erase_window`: 1.
    pub after_erase_window: i32,
    /// Before `button_image`: 1, 0, 1. NScripter 3.07 starts with 0.
    pub before_button_image: [i32; 3],
    /// After the arrays: 0.
    pub after_arrays: i32,
    /// After `erase_window_hide`: 0, 0, 0.
    pub after_erase_window_hide: [u8; 3],
    /// Before the extended sprites: 0.
    pub before_sprites_ex: i32,
    /// After the extended sprites in ONScripter: 0, 0, (from 2.05: 1,) 0, 0, 0, 0.
    /// The third is 0 or 1, probably 1 after `\\` has ended a page.
    pub after_sprites_ex: [i32; 7],
    /// Then, from 2.05: 0.
    pub after_sprites_ex_byte: u8,
    /// Before `human_pos`, from ONScripter 2.06: 0.
    pub before_human_pos: i32,
    /// After the pages in ONScripter 2.04: two integers.
    pub after_pages: [i32; 2],
    /// The byte after each page in 2.03 files.
    pub page_bytes: Vec<u8>,
    /// After Ponscripter's extended sprites: six zeroes.
    pub ponscripter_after_sprites_ex: [i32; 6],
    /// After Ponscripter's pages: 0, 0.
    pub ponscripter_after_pages: [i32; 2],
    /// More of Ponscripter's own block, after the encoding. No version writes any.
    pub ponscripter_extra: Vec<i32>,
    /// The call stack is in ONScripter's form although the file is Ponscripter's.
    pub ponscripter_old_stack: bool,
}

impl Default for Unknown {
    fn default() -> Self {
        Self {
            revision: None,
            after_font_style: 0,
            after_portraits: [0; 3],
            before_sprites: [-1; 3],
            after_erase_window: 1,
            before_button_image: [1, 0, 1],
            after_arrays: 0,
            after_erase_window_hide: [0; 3],
            before_sprites_ex: 0,
            after_sprites_ex: [0, 0, 1, 0, 0, 0, 0],
            after_sprites_ex_byte: 0,
            before_human_pos: 0,
            after_pages: [0; 2],
            page_bytes: Vec::new(),
            ponscripter_after_sprites_ex: [0; 6],
            ponscripter_after_pages: [0; 2],
            ponscripter_extra: Vec::new(),
            ponscripter_old_stack: false,
        }
    }
}

impl Slot {
    /// An empty slot for a 640x480 game, with the lists as long as `limits` says.
    ///
    /// A list is cut off at about a million entries, the arrays at sixteen times that.
    ///
    /// Ponscripter's sprites start enabled; this is the only thing `format` changes.
    pub fn new(limits: &Limits, format: Format) -> Self {
        let visible = match format {
            Format::Ponscripter { .. } => 2,
            _ => 0,
        };
        let sprite = Sprite {
            visible,
            ..Sprite::default()
        };
        let sprite_ex = SpriteEx {
            visible,
            ..SpriteEx::default()
        };
        let cut = |len: usize| len.min(1 << 20);
        Self {
            sprites: vec![sprite; cut(limits.sprites)],
            variables: vec![Variable::default(); cut(limits.global_border)],
            bars: vec![Bar::default(); cut(limits.params)],
            numbers: vec![Number::default(); cut(limits.params)],
            arrays: vec![0; limits.array_elements.min(1 << 24)],
            sprites_ex: vec![sprite_ex; cut(limits.sprites_ex)],
            ..Self::empty()
        }
    }

    pub(crate) fn empty() -> Self {
        Self {
            bold: 0,
            shadow: 1,
            rmode: 1,
            text_color: [255; 3],
            cursors: Default::default(),
            window_effect: 1,
            window_effect_duration: 0,
            window_effect_image: Vec::new(),
            text_x: 8,
            text_y: 16,
            text_area: [23, 16],
            font_size: [26, 26],
            pitch: [26, 28],
            window_color: [0x99; 3],
            window_alpha: 0,
            text_speed_wait: -1,
            window_rect: [0, 0, 640, 480],
            window_image: Vec::new(),
            background: b"black".to_vec(),
            portraits: Default::default(),
            sprites: Vec::new(),
            variables: Vec::new(),
            call_stack: Vec::new(),
            monochrome: 0,
            monochrome_color: [0; 3],
            negative: 0,
            midi: Vec::new(),
            wave: Vec::new(),
            cd_track: -1,
            midi_loop: 0,
            wave_loop: 0,
            cd_loop: 0,
            music_loop: 0,
            mp3_save: 0,
            music: Vec::new(),
            loop_bgm: Default::default(),
            erase_window: 1,
            erase_window_hide: 0,
            bars: Vec::new(),
            numbers: Vec::new(),
            button_image: Vec::new(),
            arrays: Vec::new(),
            ruby_on: 0,
            ruby_size: [0; 2],
            ruby_font: Vec::new(),
            sprites_ex: Vec::new(),
            human_pos: [160, 320, 480],
            underline: 480,
            text_pages: Vec::new(),
            page_tags: Vec::new(),
            second_text_pages: Vec::new(),
            line: 0,
            command: 0,
            ponscripter_encoding: 0,
            unknown: Unknown::default(),
        }
    }
}
