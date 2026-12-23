// SPDX-License-Identifier: GPL-2.0-or-later

//! Layout with a font built here, in which every character is a full block. ASCII is half as
//! wide as everything else.

use nscript_script::{Encoding, TextMode};
use nscript_text::{Extent, Font, Fonts, Layout, Rules, Step, Style, TextWindow};

fn be16(values: &[u16]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_be_bytes()).collect()
}

fn be32(values: &[u32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_be_bytes()).collect()
}

fn font() -> Font {
    let ranges = [
        (0x20, 0x7e),
        (0x2010, 0x2030),
        (0x3000, 0x30ff),
        (0xff01, 0xffef),
    ];
    let count = 1 + ranges.iter().map(|(a, b)| b - a + 1).sum::<u32>();
    let half = |glyph: u32| (1..=0x5f).contains(&glyph);

    let mut groups = Vec::new();
    let mut glyph = 1;
    for (first, last) in ranges {
        groups.extend([first, last, glyph]);
        glyph += last - first + 1;
    }
    let mut cmap = be16(&[0, 1, 3, 10, 0, 12, 12, 0]);
    let length = 16 + 4 * groups.len() as u32;
    cmap.extend(be32(&[length, 0, ranges.len() as u32]));
    cmap.extend(be32(&groups));

    let (mut glyf, mut loca, mut hmtx) = (Vec::new(), Vec::new(), Vec::new());
    for glyph in 0..count {
        let width = if half(glyph) { 500u16 } else { 1000 };
        loca.push(glyf.len() as u32);
        glyf.extend(be16(&[1, 0, 0, width, 1000, 3, 0]));
        glyf.extend([1; 4]);
        glyf.extend(be16(&[0, 0, width, 0]));
        glyf.extend(be16(&[0, 1000, 0, 1000u16.wrapping_neg()]));
        hmtx.extend(be16(&[width, 0]));
    }
    loca.push(glyf.len() as u32);

    let mut head = be32(&[0x10000, 0, 0, 0x5f0f3cf5]);
    head.extend(be16(&[0, 1000]));
    head.extend([0; 16]);
    head.extend(be16(&[0, 0, 1000, 1000, 0, 8, 2, 1, 0]));
    let mut hhea = be32(&[0x10000]);
    hhea.extend(be16(&[1000, 0, 0, 1000]));
    hhea.extend([0; 22]);
    hhea.extend(be16(&[count as u16]));
    let mut maxp = be32(&[0x10000]);
    maxp.extend(be16(&[count as u16, 4, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0]));

    let tables = [
        (b"cmap", cmap),
        (b"glyf", glyf),
        (b"head", head),
        (b"hhea", hhea),
        (b"hmtx", hmtx),
        (b"loca", be32(&loca)),
        (b"maxp", maxp),
    ];
    let mut file = be32(&[0x10000]);
    file.extend(be16(&[tables.len() as u16, 64, 2, 48]));
    let mut offset = 12 + 16 * tables.len();
    for (tag, data) in &tables {
        file.extend(*tag);
        file.extend(be32(&[0, offset as u32, data.len() as u32]));
        offset += data.len();
    }
    for (_, data) in tables {
        file.extend(data);
    }
    Font::new(file).unwrap()
}

/// Ten columns and four rows of 10x10 characters at the top left, with 2 pixels of space
/// below each line.
fn style() -> Style {
    Style {
        x: 0,
        y: 0,
        extent: Extent::Cells(10, 4),
        size: [10, 10],
        space: [0, 2],
        shadow: None,
        ..Style::default()
    }
}

fn window(encoding: Encoding, layout: Layout) -> TextWindow {
    let rules = Rules::new(encoding, layout);
    let mut window = TextWindow::new(120, 60, Fonts::new(font()), rules);
    window.set_style(style(), Some(20));
    window
}

fn sjis() -> TextWindow {
    window(Encoding::ShiftJis, Layout::Grid)
}

fn ponscripter() -> TextWindow {
    window(Encoding::Utf8, Layout::Ponscripter)
}

/// Shows a line and returns its waits, each with the number of `Drawn` steps before it.
fn show(window: &mut TextWindow, text: &str, mode: TextMode) -> Vec<(usize, Step)> {
    let bytes = match window.rules().encoding {
        Encoding::Utf8 => text.as_bytes().to_vec(),
        _ => encoding_rs::SHIFT_JIS.encode(text).0.into_owned(),
    };
    window.feed(bytes, mode);
    let mut waits = Vec::new();
    let mut drawn = 0;
    loop {
        match window.step() {
            Step::Done => return waits,
            Step::Drawn { .. } => drawn += 1,
            step => waits.push((drawn, step)),
        }
    }
}

fn plain(window: &mut TextWindow, text: &str) -> Vec<(usize, Step)> {
    show(window, text, TextMode::Plain)
}

/// Rows of the window: `#` where a half-width cell has text.
fn rows(window: &TextWindow, line: u32) -> Vec<String> {
    let surface = window.surface();
    let mut rows: Vec<String> = (0..60 / line)
        .map(|row| {
            let cells = (0..24).map(|x| surface.pixel(x * 5 + 2, row * line + 5) != 0);
            let text: String = cells.map(|lit| if lit { '#' } else { '.' }).collect();
            text.trim_end_matches('.').to_owned()
        })
        .collect();
    while rows.last().is_some_and(String::is_empty) {
        rows.pop();
    }
    rows
}

const CLICK: Step = Step::Click { at_end: false };
const CLICK_AT_END: Step = Step::Click { at_end: true };

#[test]
fn places_characters_in_a_grid() {
    let mut w = sjis();
    assert_eq!(plain(&mut w, "あい う"), []);
    assert_eq!(w.cursor(), (30, 0));
    assert_eq!(w.place(), (3, 0));
    w.end_line();
    w.end_line();
    plain(&mut w, "ABCか");
    assert_eq!(rows(&w, 12), ["######", "#####"]);
    w.br();
    w.br();
    w.locate(Some(2), None);
    plain(&mut w, "あ");
    assert_eq!(rows(&w, 12), ["######", "#####", "", "....##"]);
    w.clear();
    assert!(rows(&w, 12).is_empty());
    assert_eq!(w.cursor(), (0, 0));
}

#[test]
fn waits() {
    let mut w = sjis();
    let waits = plain(&mut w, "あ@い@ ");
    assert_eq!(waits, [(1, CLICK), (2, CLICK_AT_END)]);
    let timed = |ms, click_ends| Step::Wait { ms, click_ends };
    let waits = plain(&mut w, "!w100あ!d5い\\");
    let want = [
        (0, timed(100, false)),
        (1, timed(5, true)),
        (2, Step::NewPage),
    ];
    assert_eq!(waits, want);

    // `!s` sets the time for each character.
    let text = encoding_rs::SHIFT_JIS.encode("あ!s7い!sdう").0.into_owned();
    w.feed(text, TextMode::Plain);
    let steps: Vec<_> = std::iter::from_fn(|| Some(w.step())).take(4).collect();
    let drawn = |wait| Step::Drawn { wait };
    let want = [drawn(Some(20)), drawn(Some(7)), drawn(None), Step::Done];
    assert_eq!(steps, want);
}

#[test]
fn click_characters() {
    let mut w = sjis();
    w.rules_mut().click_chars = vec!['。', '」'];
    w.rules_mut().click_page_lines = 1;
    // The last of several counts, and `_` turns the wait off.
    assert_eq!(plain(&mut w, "あ。」い_。う"), [(2, CLICK)]);
    w.clear();
    assert_eq!(plain(&mut w, "あ。@"), [(2, CLICK_AT_END)]);
    // On the last line they start a new page.
    w.locate(Some(0), Some(3));
    assert_eq!(plain(&mut w, "あ。"), [(1, Step::NewPage)]);
}

#[test]
fn breaks_lines() {
    let mut w = sjis();
    plain(&mut w, "あああああああああああ");
    assert_eq!(rows(&w, 12), ["#".repeat(20), "##".into()]);
    // A full stop may not begin a line, so the character before it moves too.
    w.clear();
    plain(&mut w, "ああああああああああ。い");
    assert_eq!(rows(&w, 12), ["#".repeat(18), "######".into()]);
    // An opening bracket may not end one.
    w.clear();
    plain(&mut w, "あああああああああ「い");
    assert_eq!(rows(&w, 12), ["#".repeat(18), "####".into()]);
    w.clear();
    w.rules_mut().kinsoku = false;
    w.rules_mut().indent = 1;
    plain(&mut w, "ああああああああああ。い");
    assert_eq!(rows(&w, 12), ["#".repeat(20), "..####".into()]);
}

#[test]
fn breaks_half_width_text_between_words() {
    let mut w = sjis();
    show(&mut w, "aaaa bbbb cccc dddddd eee", TextMode::HalfWidth);
    // Spaces are blocks too in this font.
    assert_eq!(rows(&w, 12), ["#".repeat(15), "#".repeat(10)]);
    // A space that would begin a line is left out.
    let mut w = sjis();
    show(&mut w, "aaaa bbbb cccc ddddd eee", TextMode::HalfWidth);
    assert_eq!(rows(&w, 12), ["#".repeat(20), "###".into()]);
    let mut w = sjis();
    let long = "x".repeat(25);
    show(&mut w, &long, TextMode::HalfWidth);
    assert_eq!(rows(&w, 12), ["#".repeat(20), "#####".into()]);
}

#[test]
fn slash_continues_the_line() {
    let mut w = sjis();
    plain(&mut w, "あ/");
    w.end_line();
    plain(&mut w, "い");
    w.end_line();
    assert_eq!(rows(&w, 12), ["####"]);
    assert_eq!(w.place(), (0, 1));
}

#[test]
fn ruby() {
    let mut w = sjis();
    w.set_style(
        Style {
            space: [0, 6],
            ..style()
        },
        None,
    );
    w.rules_mut().ruby = Some(None);
    plain(&mut w, "(あい/うえ)か");
    let lit = |w: &TextWindow, x, y| w.surface().pixel(x, y) != 0;
    // The text moves down by the space between lines, with 5-pixel ruby right above it.
    assert!(!lit(&w, 2, 0) && lit(&w, 2, 6) && lit(&w, 25, 15) && !lit(&w, 25, 5));
    let ruby: Vec<_> = (0..24).filter(|&x| lit(&w, x, 3)).collect();
    assert_eq!(ruby, [3, 4, 5, 6, 7, 14, 15, 16, 17, 18]);
    assert_eq!(w.place(), (3, 0));

    // Ruby that is wider than its text pushes the text apart.
    w.clear();
    plain(&mut w, "(あ/いいいい)か");
    assert_eq!(w.cursor().0, 30);
    // Without `rubyon` it is left out.
    w.clear();
    w.rules_mut().ruby = None;
    plain(&mut w, "(あ/いいいい)か");
    assert_eq!(rows(&w, 16), ["####"]);
}

#[test]
fn vertical_text() {
    let mut w = sjis();
    w.set_vertical(true);
    plain(&mut w, "ああああ");
    // Lines run down from the top right: column 10 of 10, four characters long.
    assert_eq!(w.surface().pixel(95, 5) >> 24, 255);
    assert_eq!(w.surface().pixel(85, 5), 0);
    plain(&mut w, "あ");
    assert_eq!(w.surface().pixel(85, 5) >> 24, 255);
    assert_eq!(w.place(), (8, 1));
    w.locate(Some(0), Some(2));
    assert_eq!(w.cursor(), (0, 24));
}

#[test]
fn saved_pages_look_the_same() {
    for (mut w, text) in [
        (
            sjis(),
            "あ#ff0000い(う/え)`o_@ `お。ああああああああああ。@か",
        ),
        (
            ponscripter(),
            "``Hello'' ~i~ab~i~#00ff00 many words to wrap ~+4~here~=0~.@ x",
        ),
    ] {
        w.rules_mut().ruby = Some(None);
        plain(&mut w, text);
        w.end_line();
        show(&mut w, "(x) y!!", TextMode::HalfWidth);
        let (surface, page) = (w.surface().clone(), w.page().to_vec());
        w.show_page(&page, None);
        assert_eq!(*w.surface(), surface);
        assert_eq!(w.page(), page);
        w.show_page(&page, Some(0x0000ff));
        let pixels = w.surface().pixels();
        assert!(pixels.iter().all(|p| p & 0xffff00 == 0 || p >> 24 == 0));
    }
}

#[test]
fn choices_and_sprites() {
    let mut w = sjis();
    plain(&mut w, "あ");
    let choice = w.add_choice("AB".as_bytes(), &[0xff0000, 0x00ff00]);
    let area = choice.area;
    assert_eq!((area.x, area.y, area.w, area.h), (10, 0, 11, 12));
    assert_eq!((choice.image.width(), choice.image.height()), (22, 12));
    assert_eq!(choice.image.pixel(1, 1), 0xffff_0000);
    assert_eq!(choice.image.pixel(12, 1), 0xff00_ff00);
    assert_eq!(w.place(), (1, 1));

    let sprite = w.draw_sprite(b"AAAA", &style(), &[0xffffff], true);
    assert_eq!((sprite.width(), sprite.height()), (21, 12));
    let sprite = w.draw_sprite(b"AAAA\\AA", &style(), &[0xffffff], false);
    assert_eq!((sprite.width(), sprite.height()), (100, 24));
    assert_eq!(w.text_width(b"AAAA", &style()), 20);
}

#[test]
fn ponscripter_breaks_before_words() {
    let mut w = ponscripter();
    show(&mut w, "aaaa bbbb cccc dddddd", TextMode::Marked);
    // Like Ponscripter, the space stays at the start of the new line.
    assert_eq!(rows(&w, 10), ["#".repeat(14), "#".repeat(7)]);
    assert_eq!(w.text_height(&[b"aaaa bbbb cccc dddddd", b"e"]), 34);
    assert_eq!(w.cursor(), (35, 12));
}

#[test]
fn ponscripter_tags() {
    let mut w = ponscripter();
    show(&mut w, "a~x30~b~x+10~c~x-5y+12~d~~~x0y0~", TextMode::Marked);
    assert_eq!(rows(&w, 12), ["#.....#..#", ".........##"]);
    assert_eq!(w.cursor(), (0, 0));
    // Text sizes, and an indent for the lines that follow.
    w.clear();
    show(&mut w, "aa~n%200~b~=0~", TextMode::Marked);
    assert_eq!(w.cursor(), (20, 0));
    w.end_line();
    assert_eq!(w.cursor(), (10, 12));
    // Ligatures: two marks become one if the font has it. `#` and `|` prevent that.
    w.clear();
    show(&mut w, "``a#!w9#@|`|`", TextMode::Marked);
    assert_eq!(w.cursor().0, 10 + 5 * 5 + 2 * 10);
}

#[test]
fn hostile_text_ends() {
    let mut seed = 1u32;
    let mut next = |n: u32| {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
        (seed >> 16) % n
    };
    let pieces: Vec<&[u8]> = vec![
        b"(",
        b"/",
        b")",
        b"~",
        b"~x-9~",
        b"~y99999~",
        b"~%0~",
        b"~=9999~",
        b"~x-9999y-9999~",
        b"!s",
        b"!w99999999999",
        b"#12",
        b"#ffffff",
        b"<9",
        b">",
        b"_",
        b"@",
        b"\\",
        b"`",
        b"^",
        b"|",
        b"\x81",
        b"\xff",
        b"\x82\xa0",
        b"\xe3\x81\x82",
        b"\xe3\x80\x82",
        b"ab ",
        b"\n",
        b"\x0b",
        b"\x0e",
        b"\x17",
        b"\0",
        b"\x81\x75",
        b"\xe2\x80\x8c",
    ];
    for case in 0..200 {
        let (encoding, layout) = match case % 4 {
            0 => (Encoding::ShiftJis, Layout::Grid),
            1 => (Encoding::Gbk, Layout::Grid),
            2 => (Encoding::Utf8, Layout::Grid),
            _ => (Encoding::Utf8, Layout::Ponscripter),
        };
        let mut w = window(encoding, layout);
        w.rules_mut().ruby = Some((case % 3 == 0).then_some([next(30) as i32, -1]));
        w.rules_mut().click_chars = vec!['あ', '。'];
        w.set_vertical(case % 5 == 0);
        if case % 7 == 0 {
            let odd = Style {
                x: i32::MIN,
                y: i32::MAX,
                extent: Extent::Cells(-1, i32::MAX),
                size: [0, 30],
                space: [-50, i32::MIN],
                shadow: Some([i32::MAX, i32::MIN]),
                ..Style::default()
            };
            w.set_style(odd, None);
        }
        let mut text = Vec::new();
        for _ in 0..next(12) {
            text.extend(pieces[next(pieces.len() as u32) as usize]);
        }
        let mode = [TextMode::Plain, TextMode::HalfWidth, TextMode::Marked][next(3) as usize];
        w.feed(text.clone(), mode);
        for i in 0.. {
            assert!(i < 200, "{text:02x?} does not end");
            if w.step() == Step::Done {
                break;
            }
        }
        w.end_line();
        w.show_page(&text, None);
        w.add_choice(&text, &[1, 2]);
        w.text_height(&[&text]);
        w.locate(Some(i32::MAX), Some(i32::MIN));
        w.locate_pixels(Some(i32::MIN), Some(i32::MAX));
        w.cursor();
        w.br();
    }
}
