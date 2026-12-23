// SPDX-License-Identifier: GPL-2.0-or-later

use std::collections::HashMap;
use std::sync::Arc;

use encoding_rs::Encoding;
use swash::scale::{Render, ScaleContext, Source};
use swash::zeno::{Angle, Transform};
use swash::{CacheKey, FontRef, GlyphId};

/// Glyphs kept before the cache is emptied.
const CACHE_LIMIT: usize = 4096;
/// Larger characters are drawn at this size.
const MAX_SIZE: i32 = 1024;

/// A TrueType or OpenType font. Cheap to clone. Of a collection, the first font is used.
#[derive(Clone)]
pub struct Font {
    data: Arc<[u8]>,
    offset: u32,
    key: CacheKey,
    /// Used if the font has no Unicode table.
    legacy_table: Option<LegacyTable>,
}

/// A character table that is indexed by an older encoding. The font that comes with the
/// Chinese *Tsukihime* has nothing else.
#[derive(Clone, Copy)]
struct LegacyTable {
    /// Place of the table in the font file.
    offset: usize,
    encoding: &'static Encoding,
}

impl Font {
    /// `None` if this is not a font.
    pub fn new(data: Vec<u8>) -> Option<Self> {
        let font = FontRef::from_index(&data, 0)?;
        let (offset, key) = (font.offset, font.key);
        if font.metrics(&[]).units_per_em == 0 {
            return None;
        }
        let legacy_table = LegacyTable::find(font);
        let data = data.into();
        Some(Self {
            data,
            offset,
            key,
            legacy_table,
        })
    }

    fn get(&self) -> FontRef<'_> {
        FontRef {
            data: &self.data,
            offset: self.offset,
            key: self.key,
        }
    }

    pub fn has(&self, ch: char) -> bool {
        self.glyph_id(ch) != 0
    }

    /// 0 if the font does not have this character.
    fn glyph_id(&self, ch: char) -> GlyphId {
        match self.legacy_table {
            Some(table) => table.look_up(&self.data, ch).unwrap_or(0),
            None => self.get().charmap().map(ch),
        }
    }
}

fn read_u16(data: &[u8], at: usize) -> Option<usize> {
    let bytes = data.get(at..at.checked_add(2)?)?;
    Some(usize::from(u16::from_be_bytes([bytes[0], bytes[1]])))
}

impl LegacyTable {
    /// `None` if the font has a Unicode table, or none that can be used.
    fn find(font: FontRef) -> Option<Self> {
        let table = font.table(swash::tag_from_bytes(b"cmap"))?;
        let start = table.as_ptr() as usize - font.data.as_ptr() as usize;
        let mut found = None;
        for i in 0..read_u16(table, 2)? {
            let record = 4 + 8 * i;
            let offset = read_u16(table, record + 4)? << 16 | read_u16(table, record + 6)?;
            let encoding = match (read_u16(table, record)?, read_u16(table, record + 2)?) {
                (0, _) | (3, 0 | 1 | 10) => return None,
                (3, 2) => encoding_rs::SHIFT_JIS,
                (3, 3) => encoding_rs::GBK,
                (3, 4) => encoding_rs::BIG5,
                (3, 5) => encoding_rs::EUC_KR,
                _ => continue,
            };
            if read_u16(table, offset) == Some(2) {
                let offset = start + offset;
                found = Some(Self { offset, encoding });
            }
        }
        found
    }

    /// Reads the table, which has format 2: one list for each lead byte.
    fn look_up(self, data: &[u8], ch: char) -> Option<GlyphId> {
        let mut buffer = [0; 4];
        let (code, _, failed) = self.encoding.encode(ch.encode_utf8(&mut buffer));
        if failed {
            return None;
        }
        let lead = usize::from(code[0]);
        let list = read_u16(data, self.offset + 6 + 2 * lead)? / 8;
        let last = match (&*code, list) {
            (&[byte], 0) => byte,
            (&[_, byte], 1..) => byte,
            _ => return None,
        };
        let header = self.offset + 518 + 8 * list;
        let position = usize::from(last).checked_sub(read_u16(data, header)?)?;
        if position >= read_u16(data, header + 2)? {
            return None;
        }
        let ids = header + 6 + read_u16(data, header + 6)?;
        let glyph = read_u16(data, ids + 2 * position)?;
        let delta = read_u16(data, header + 4)?;
        Some(if glyph == 0 {
            0
        } else {
            (glyph + delta) as u16
        })
    }
}

/// Heights of a line of text in pixels.
#[derive(Debug, Clone, Copy)]
pub(crate) struct LineHeights {
    pub ascent: i32,
    /// From the highest to the lowest point of the font.
    pub height: i32,
    /// From one line to the next.
    pub skip: i32,
}

/// The shape of a character. 255 is fully covered.
#[derive(Debug)]
pub(crate) struct Glyph {
    /// From the pen position to the left edge.
    pub left: i32,
    /// From the base line up to the top edge.
    pub top: i32,
    pub width: i32,
    pub height: i32,
    pub coverage: Vec<u8>,
}

/// How to draw a character.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct Look {
    /// Number of a mapped font.
    pub face: u8,
    pub size: i32,
    pub bold: bool,
    pub italic: bool,
}

/// The fonts of a game. Ponscripter has up to eight, one for each combination of styles.
/// ONScripter has one.
pub struct Fonts {
    default: Font,
    faces: [Option<Font>; 8],
    fallbacks: Vec<Font>,
    scaler: ScaleContext,
    cache: HashMap<(char, Look), Arc<Glyph>>,
}

impl Fonts {
    pub fn new(default: Font) -> Self {
        Self {
            default,
            faces: [const { None }; 8],
            fallbacks: Vec::new(),
            scaler: ScaleContext::new(),
            cache: HashMap::new(),
        }
    }

    /// Sets the font for a style number (`h_mapfont`). Numbers from 8 are ignored.
    pub fn map(&mut self, number: usize, font: Font) {
        if let Some(face) = self.faces.get_mut(number) {
            *face = Some(font);
            self.cache.clear();
        }
    }

    /// Adds a font for characters that the font in use and those added before do not have.
    pub fn add_fallback(&mut self, font: Font) {
        self.fallbacks.push(font);
        self.cache.clear();
    }

    /// The font that draws a character, and its glyph there.
    fn find(&self, number: u8, ch: char) -> (&Font, GlyphId) {
        let face = self.face(number);
        std::iter::once(face)
            .chain(&self.fallbacks)
            .map(|font| (font, font.glyph_id(ch)))
            .find(|(_, glyph)| *glyph != 0)
            .unwrap_or((face, 0))
    }

    fn face(&self, number: u8) -> &Font {
        let face = self.faces.get(usize::from(number));
        face.and_then(Option::as_ref).unwrap_or(&self.default)
    }

    pub(crate) fn has(&self, face: u8, ch: char) -> bool {
        self.face(face).has(ch)
    }

    /// Distance to the next character, before rounding.
    pub(crate) fn advance(&self, look: Look, ch: char) -> f32 {
        let (font, glyph) = self.find(look.face, ch);
        let font = font.get();
        let size = look.size.clamp(1, MAX_SIZE) as f32;
        font.glyph_metrics(&[]).scale(size).advance_width(glyph)
    }

    pub(crate) fn heights(&self, look: Look) -> LineHeights {
        let size = look.size.clamp(1, MAX_SIZE) as f32;
        let m = self.face(look.face).get().metrics(&[]).scale(size);
        let up = |v: f32| (v - 0.001).ceil() as i32;
        LineHeights {
            ascent: up(m.ascent),
            height: up(m.ascent + m.descent),
            skip: up(m.ascent + m.descent + m.leading),
        }
    }

    pub(crate) fn glyph(&mut self, look: Look, ch: char) -> Arc<Glyph> {
        if let Some(glyph) = self.cache.get(&(ch, look)) {
            return glyph.clone();
        }
        let glyph = Arc::new(self.draw(look, ch));
        if self.cache.len() >= CACHE_LIMIT {
            self.cache.clear();
        }
        self.cache.insert((ch, look), glyph.clone());
        glyph
    }

    fn draw(&mut self, look: Look, ch: char) -> Glyph {
        let (font, glyph_id) = self.find(look.face, ch);
        let font = font.clone();
        let font = font.get();
        let size = look.size.clamp(1, MAX_SIZE) as f32;
        let mut scaler = self.scaler.builder(font).size(size).build();
        let slant = Transform::skew(Angle::from_degrees(14.0), Angle::ZERO);
        let image = Render::new(&[Source::Outline])
            .transform(look.italic.then_some(slant))
            .render(&mut scaler, glyph_id);
        let mut glyph = match image {
            Some(image) => Glyph {
                left: image.placement.left,
                top: image.placement.top,
                width: image.placement.width as i32,
                height: image.placement.height as i32,
                coverage: image.data,
            },
            None => Glyph {
                left: 0,
                top: 0,
                width: 0,
                height: 0,
                coverage: Vec::new(),
            },
        };
        if look.bold && glyph.width > 0 {
            embolden(&mut glyph);
        }
        glyph
    }
}

/// Makes a glyph one pixel wider, as Windows does for fonts without a bold version.
fn embolden(glyph: &mut Glyph) {
    let width = glyph.width as usize;
    let mut wide = Vec::with_capacity((width + 1) * glyph.height as usize);
    for row in glyph.coverage.chunks_exact(width) {
        let mut previous = 0;
        for &value in row {
            wide.push(value.max(previous));
            previous = value;
        }
        wide.push(previous);
    }
    glyph.width += 1;
    glyph.coverage = wide;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_tables() {
        // Lead byte 0xB0 has two characters from 0xA1 on, and single bytes start at 0x41.
        let mut words = vec![2, 0, 0];
        words.extend((0..256).map(|lead| if lead == 0xb0 { 8 } else { 0 }));
        words.extend([0x41, 1, 0, 10, 0xa1, 2, 100, 4, 7, 1, 0]);
        let mut data = vec![0xee; 3];
        data.extend(words.iter().flat_map(|w: &u16| w.to_be_bytes()));
        let encoding = encoding_rs::GBK;
        let table = LegacyTable {
            offset: 3,
            encoding,
        };
        assert_eq!(table.look_up(&data, 'A'), Some(7));
        assert_eq!(table.look_up(&data, 'B'), None);
        // 0xB0A1 is in the table, 0xB0A2 is empty, 0xB0A3 and other lead bytes are missing.
        assert_eq!(table.look_up(&data, '啊'), Some(101));
        assert_eq!(table.look_up(&data, '阿'), Some(0));
        assert_eq!(table.look_up(&data, '埃'), None);
        assert_eq!(table.look_up(&data, '中'), None);
        assert_eq!(table.look_up(&data, '😀'), None);
        for length in 0..data.len() {
            table.look_up(&data[..length], '啊');
        }
    }

    #[test]
    fn junk_is_not_a_font() {
        assert!(Font::new(Vec::new()).is_none());
        assert!(Font::new(vec![0; 100]).is_none());
    }

    #[test]
    fn bold_is_one_pixel_wider() {
        let mut glyph = Glyph {
            left: 0,
            top: 0,
            width: 3,
            height: 2,
            coverage: vec![9, 0, 0, 0, 5, 7],
        };
        embolden(&mut glyph);
        assert_eq!(glyph.width, 4);
        assert_eq!(glyph.coverage, [9, 9, 0, 0, 0, 5, 7, 7]);
    }
}
