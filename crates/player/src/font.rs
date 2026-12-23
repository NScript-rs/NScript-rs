// SPDX-License-Identifier: GPL-2.0-or-later

//! Finds a font on the computer for games that bring none.

use fontdb::{Database, Family, Query, Source};
use nscript_script::Encoding;
use nscript_text::Font;

/// Fonts in the order in which they are tried. Japanese games were made for MS Gothic.
const JAPANESE: [&str; 10] = [
    "MS Gothic",
    "ＭＳ ゴシック",
    "IPAGothic",
    "IPAexGothic",
    "TakaoGothic",
    "VL Gothic",
    "Noto Sans CJK JP",
    "Noto Sans JP",
    "Hiragino Sans",
    "Yu Gothic",
];
const CHINESE: [&str; 10] = [
    "SimHei",
    "Microsoft YaHei",
    "SimSun",
    "Noto Sans CJK SC",
    "Noto Sans SC",
    "Source Han Sans SC",
    "WenQuanYi Zen Hei",
    "WenQuanYi Micro Hei",
    "PingFang SC",
    "Heiti SC",
];

/// A font for the script's language, or another one that at least has its characters.
pub fn find(encoding: Encoding) -> Option<Font> {
    let mut fonts = Database::new();
    fonts.load_system_fonts();
    let (names, sample) = match encoding {
        Encoding::Gbk => (CHINESE.iter().chain(&JAPANESE), '这'),
        _ => (JAPANESE.iter().chain(&CHINESE), 'あ'),
    };
    let named = names.filter_map(|name| {
        fonts.query(&Query {
            families: &[Family::Name(name)],
            ..Query::default()
        })
    });
    let others = fonts.faces().map(|face| face.id);
    named.chain(others).find_map(|id| {
        let path = match fonts.face_source(id)?.0 {
            Source::File(path) | Source::SharedFile(path, _) => path,
            Source::Binary(_) => return None,
        };
        let font = Font::new(std::fs::read(path).ok()?)?;
        font.has(sample).then_some(font)
    })
}
