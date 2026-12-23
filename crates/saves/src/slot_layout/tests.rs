// SPDX-License-Identifier: GPL-2.0-or-later

use super::*;
use crate::{Bar, Number};

fn small() -> Limits {
    Limits {
        global_border: 3,
        sprites: 4,
        sprites_ex: 2,
        params: 2,
        array_elements: 3,
    }
}

fn all_formats() -> Vec<Format> {
    let mut formats = Vec::new();
    for version in 200..=208 {
        formats.push(Format::OnScripter { version });
        formats.push(Format::Original { version });
        if version <= 207 {
            formats.push(Format::Ponscripter { version });
        }
    }
    formats
}

/// A slot with something in every field that `format` stores.
fn filled(format: Format) -> Slot {
    let version = format.version();
    let ponscripter = matches!(format, Format::Ponscripter { .. });
    let mut s = Slot::new(&small(), format);
    s.bold = 1;
    s.text_color = [1, 2, 3];
    s.cursors[1].image = b":l/3,100,0;cursor.bmp".to_vec();
    s.cursors[0].x = -4;
    s.window_color = [4, 5, 6];
    s.portraits[2].image = b"c.png".to_vec();
    s.portraits[1].y = 7;
    s.sprites[3].image = b"\x82\xa0.bmp".to_vec();
    s.sprites[3].visible = 1;
    s.variables[1] = (-9, b"name".to_vec());
    s.call_stack = vec![
        Frame::Call { offset: 100 },
        Frame::For {
            variable: 5,
            limit: 10,
            step: -1,
            offset: 200,
        },
        Frame::Call { offset: 300 },
    ];
    if ponscripter {
        s.call_stack.push(Frame::TextGosub { offset: 4, to: 8 });
        s.ponscripter_encoding = 1;
        s.second_text_pages = vec![b"second".to_vec()];
    }
    s.monochrome_color = [10, 20, 30];
    s.music = b"bgm\\a.ogg".to_vec();
    s.loop_bgm[1] = b"loop".to_vec();
    s.bars[1] = Bar {
        value: 5,
        x: 1,
        y: 2,
        width: 100,
        height: 4,
        max: 10,
        color: [9, 8, 7],
        unknown: 0,
    };
    s.numbers[0] = Number {
        value: 12,
        x: 1,
        y: 2,
        font_size: [20, 20],
        color: [1, 1, 1],
        unknown: 0,
    };
    s.button_image = b"btn.bmp".to_vec();
    s.text_pages = vec![b"one\x0a".to_vec(), Vec::new(), b"three".to_vec()];
    s.line = 42;
    s.command = 2;
    if version >= 202 {
        s.arrays = vec![1, -2, 3];
    }
    if !ponscripter && version >= 201 {
        s.ruby_on = 1;
        s.ruby_font = b"font".to_vec();
    }
    if version >= 204 {
        s.sprites_ex[1].image = b"x.png".to_vec();
        s.sprites_ex[1].scale = [100, 50];
    }
    if (!ponscripter && version >= 206) || version >= 207 {
        s.human_pos = [1, 2, 3];
        s.underline = 4;
    }
    if !ponscripter && version >= 205 {
        s.page_tags = vec![b"tag".to_vec(), Vec::new(), Vec::new()];
    } else {
        s.page_tags = vec![Vec::new(); 3];
    }
    if version == 203 {
        let pages = s.text_pages.len() + s.second_text_pages.len();
        s.unknown.page_bytes = vec![0; pages];
    }
    s
}

#[test]
fn every_version_round_trips() {
    for format in all_formats() {
        for text in [None, Some(&b"chapter \"1\""[..])] {
            let slot = filled(format);
            let data = slot.write(format, text);
            let (read, found, read_text) = Slot::read(&data, &small()).unwrap();
            assert_eq!(read_text.as_deref(), text, "{format:?}");
            assert_eq!(read.write(found, text), data, "{format:?}");
            if let Format::Original { version } = format {
                // Versions 2.06 to 2.08 look alike without the magic.
                let layout = if version >= 206 { 208 } else { version };
                assert_eq!(found, Format::Original { version: layout });
            } else {
                assert_eq!(found, format);
                assert_eq!(read, slot, "{format:?}");
            }
        }
    }
}

#[test]
fn truncations_fail_or_are_complete() {
    for format in all_formats() {
        let data = filled(format).write(format, Some(b"text"));
        for end in 0..data.len() {
            if let Ok((read, found, text)) = Slot::read(&data[..end], &small()) {
                let again = read.write(found, text.as_deref());
                assert_eq!(again, data[..end], "{format:?} cut at {end}");
            }
        }
    }
}

#[test]
fn random_and_damaged_bytes_do_not_panic() {
    let mut state = 0x2545_f491_4f6c_dd1d_u64;
    let mut random = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    let huge = Limits {
        global_border: usize::MAX,
        sprites: usize::MAX,
        sprites_ex: usize::MAX,
        params: usize::MAX,
        array_elements: usize::MAX,
    };
    for round in 0..3000 {
        let mut data: Vec<u8> = (0..random() % 600).map(|_| random() as u8).collect();
        let magic: &[u8] = [
            b"ONS\x02\x08".as_slice(),
            b"PNS\x02\x06",
            b"ONS\x02\x00",
            b"",
        ][round % 4];
        data.splice(0..0, magic.iter().copied());
        let _ = Slot::read(&data, &small());
        // Old versions fill their missing lists from the limits, so huge ones are not tried there.
        if round % 4 < 2 {
            let _ = Slot::read(&data, &huge);
        }
        let _ = crate::read_globals(&data);
        let _ = crate::read_log(&data);
        let _ = crate::Envdata::read(&data);
    }
    let formats = all_formats();
    for round in 0..3000 {
        let format = formats[round % formats.len()];
        let mut data = filled(format).write(format, None);
        for _ in 0..1 + random() % 4 {
            let at = random() as usize % (data.len() - 3);
            let value = [-1, i32::MIN, i32::MAX, random() as i32][random() as usize % 4];
            data[at..at + 4].copy_from_slice(&value.to_le_bytes());
        }
        if let Ok((read, found, text)) = Slot::read(&data, &small()) {
            let _ = read.write(found, text.as_deref());
        }
    }
}

#[test]
fn negative_counts_and_versions_are_errors() {
    let slot = Slot::new(&small(), Format::ONSCRIPTER);
    let mut data = slot.write(Format::ONSCRIPTER, None);
    let end = data.len();
    data[end - 4..].copy_from_slice(&(-1i32).to_le_bytes());
    assert_eq!(Slot::read(&data, &small()), Err(Error::Negative));
    assert_eq!(
        Slot::read(b"ONS\x02\x09", &small()),
        Err(Error::Version(209))
    );
    assert_eq!(
        Slot::read(b"ONS\x01\x00", &small()),
        Err(Error::Version(100))
    );
}

#[test]
fn a_new_slot_has_what_onscripter_writes() {
    let data = Slot::new(&Limits::default(), Format::ONSCRIPTER).write(Format::ORIGINAL, None);
    assert_eq!(data[..4], 2i32.to_le_bytes());
    let export = Slot::new(&Limits::default(), Format::ONSCRIPTER).write(Format::ONSCRIPTER, None);
    assert_eq!(export[5..], data);
}

#[test]
fn text_color_order_depends_on_the_engine() {
    let limits = Limits::default();
    for (first, stored) in [(0, [1, 3, 2]), (1, [1, 2, 3])] {
        let mut slot = Slot::new(&limits, Format::ORIGINAL);
        slot.unknown.before_button_image[0] = first;
        slot.text_color = [1, 2, 3];
        let data = slot.write(Format::ORIGINAL, None);
        // After revision, bold, shadow, an unknown one and `rmode`.
        let ints = data[20..32].chunks_exact(4).map(|b| b[0]);
        assert!(ints.eq(stored), "{first}");
        assert_eq!(Slot::read(&data, &limits).unwrap().0, slot);
    }
}
