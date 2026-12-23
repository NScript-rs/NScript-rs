// SPDX-License-Identifier: GPL-2.0-or-later

//! Runs random mixtures of script lines in every dialect. Nothing may panic or hang.

use nscript_script::{Dialect, Encoding};
use nscript_vm::{Event, Vm};

#[rustfmt::skip]
const PIECES: &[&[u8]] = &[
    b"\n", b"\n", b"\n", b":", b":", b",", b" ", b";", b"~", b"*start", b"\n*f\n", b"*b", b"%0", b"%1",
    b"$0", b"$1", b"?0[1]", b"?0[2][%0]", b"0", b"1", b"-3", b"2147483647", b"\"ab\"", b"\"*b\"", b"`",
    b"^", b"{", b"}", b"[", b"]", b"=", b">", b"&", b"+", b"*", b"/", b"goto ", b"gosub ", b"return",
    b"f ", b"g ", b"if ", b"notif ", b"for %0=", b" to ", b" step ", b"next", b"break", b"skip ",
    b"tablegoto ", b"jumpf", b"jumpb", b"getparam ", b"getparam2 ", b"i%0", b"s%1", b"mov ", b"movl ",
    b"add ", b"div ", b"mod ", b"dim ", b"mid ", b"split ", b"rnd ", b"rnd2 ", b"itoa2 ", b"tan ",
    b"intlimit ", b"numalias ", b"stralias ", b"defsub ", b"reset", b"game", b"end", b"select ", b"lsp ",
    b"pretextgosub ", b"zenkakko", b"english", b"\x82\xa0", b"\x81\x79", b"\xe3\x81\x82", b"\xff", b"\0",
];

#[test]
fn random_scripts_never_panic() {
    let mut state = 0x9e37_79b9_7f4a_7c15u64;
    let mut random = |limit: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        usize::try_from(state % limit as u64).unwrap()
    };
    let makers = [
        Dialect::onscripter,
        Dialect::onscripter_en,
        Dialect::ponscripter,
    ];
    for round in 0..20_000 {
        let mut script = b"*define\ndefsub f\nluasub g\ndim ?0[3][3]\n".to_vec();
        if round % 8 != 0 {
            script.extend(b"game\n*start\n");
        }
        for _ in 0..random(40) {
            script.extend(PIECES[random(PIECES.len())]);
        }
        let encoding = [Encoding::ShiftJis, Encoding::Utf8][round % 2];
        let mut vm = Vm::new(script, makers[round % 3](encoding), 1).unwrap();
        for _ in 0..50 {
            match vm.run() {
                Ok(Event::End | Event::Busy) => break,
                // As a host does for `select` and text waits.
                Ok(Event::Text { .. }) if random(4) == 0 => drop(vm.gosub(b"f")),
                _ => {}
            }
        }
    }
}
