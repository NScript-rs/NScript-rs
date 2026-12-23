// SPDX-License-Identifier: GPL-2.0-or-later

//! A font for tests, in which every character is a full block. ASCII is half as wide as
//! everything else.

use nscript_text::Font;

fn be16(values: &[u16]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_be_bytes()).collect()
}

fn be32(values: &[u32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_be_bytes()).collect()
}

pub fn font() -> Font {
    font_with(&[
        (0x20, 0x7e),
        (0x2010, 0x2030),
        (0x3000, 0x30ff),
        (0xff01, 0xffef),
    ])
}

/// A font with these characters. The first 95 are half as wide as the others.
pub fn font_with(ranges: &[(u32, u32)]) -> Font {
    let count = 1 + ranges.iter().map(|(a, b)| b - a + 1).sum::<u32>();
    let half = |glyph: u32| (1..=0x5f).contains(&glyph);

    let mut groups = Vec::new();
    let mut glyph = 1;
    for &(first, last) in ranges {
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
