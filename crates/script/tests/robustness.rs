// SPDX-License-Identifier: GPL-2.0-or-later

//! Reads random mixtures of script fragments with every reader and dialect. Nothing may panic
//! or stop moving forward.

use nscript_script::{
    Dialect, Encoding, Env, Header, HeaderStyle, Labels, Reader, Token, commands,
};

#[rustfmt::skip]
const PIECES: &[&[u8]] = &[
    b"\n", b" ", b",", b":", b";", b"~", b"*", b"*lab", b"%", b"%1", b"$", b"$2", b"?1", b"[", b"]",
    b"(", b")", b"+", b"-", b"/", b" mod ", b"0", b"12", b"99999999999", b"\"", b"\"a\"", b"`", b"^",
    b"#ff00aa", b"#", b"@", b"\\", b"<", b">", b"{", b"}", b"&", b"|", b"=", b"!", b"mov", b"if ",
    b"select ", b"bg ", b"langen", b";$", b"mode800", b"G9", b"S1,", b"\x81\x79", b"\x81", b"\xff",
    b"\xe3\x81\x82", b"\0",
];

struct Nothing;

impl Env for Nothing {
    fn int(&self, n: i32) -> i32 {
        n
    }
    fn str(&self, _: i32) -> &[u8] {
        b"*x"
    }
    fn array(&self, n: i32, _: &[i32]) -> Option<i32> {
        (n == 1).then_some(3)
    }
    fn num_alias(&self, _: &[u8]) -> Option<i32> {
        None
    }
    fn str_alias(&self, _: &[u8]) -> Option<&[u8]> {
        None
    }
    fn file_viewed(&self, _: &[u8]) -> bool {
        false
    }
    fn label_visited(&self, _: &[u8]) -> bool {
        true
    }
}

fn dialects() -> Vec<Dialect> {
    let mut all = Vec::new();
    for encoding in [Encoding::ShiftJis, Encoding::Utf8] {
        for make in [
            Dialect::onscripter,
            Dialect::onscripter_en,
            Dialect::ponscripter,
        ] {
            let plain = make(encoding);
            all.push(plain);
            all.push(Dialect {
                english: true,
                pretext_token: true,
                zenkakko: true,
                ..plain
            });
        }
    }
    all
}

#[test]
fn random_scripts_never_panic() {
    let mut state = 0x2545_f491_4f6c_dd1du64;
    let mut random = |limit: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        usize::try_from(state % limit as u64).unwrap()
    };
    let shapes: Vec<_> = commands::all().iter().map(|c| &c.shape).collect();
    let dialects = dialects();
    for round in 0..20_000 {
        let mut text = Vec::new();
        for _ in 0..random(16) {
            text.extend(PIECES[random(PIECES.len())]);
        }
        let dialect = dialects[round % dialects.len()];
        for style in [HeaderStyle::FirstComment, HeaderStyle::LeadingLines] {
            Header::parse(&text, dialect.encoding, style);
        }
        Labels::index(&text, dialect.first_label_wins);

        let mut reader = Reader::new(&text, dialect, 0);
        for _ in 0..=text.len() {
            let before = reader.pos();
            let token = reader.next_token();
            if token == Token::End {
                break;
            }
            assert!(reader.pos() > before, "stuck at {before} in {text:?}");
            if let Token::Command { .. } = token {
                let mut args = reader.clone();
                let _ = args.read_args(shapes[random(shapes.len())], &Nothing);
                let mut args = reader.clone();
                let _ = args.read_condition(&Nothing, false);
                let mut args = reader.clone();
                let _ = (args.read_param(&Nothing), args.read_name(&Nothing));
                let _ = (args.read_int(&Nothing), args.read_str(&Nothing));
                reader.skip_command();
            }
        }
        assert_eq!(reader.next_token(), Token::End, "{text:?}");
    }
}
