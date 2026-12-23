// SPDX-License-Identifier: GPL-2.0-or-later

//! Newer buttons, keys that end a wait, and commands that few games use.

#[path = "../../text/tests/font/mod.rs"]
mod font;

use nscript_engine::{Assets, Engine, Input, Key, MemoryStorage, Waiting};
use nscript_script::{Dialect, Encoding, Env};
use nscript_vm::Vm;

struct Files;

impl Assets for Files {
    fn read(&mut self, name: &[u8]) -> Option<Vec<u8>> {
        let text: &[u8] = match name {
            b"registry.txt" => b"[Software\\Game]\n\"Path\"=\"C:\\g\"\n",
            b"dll.txt" => b"[a.dll]\nret = 7\nstr = \"yes\"\n",
            _ => return None,
        };
        Some(text.to_vec())
    }
}

struct Game {
    engine: Engine,
    now: u64,
}

impl Game {
    fn new(definitions: &str, body: &str) -> Self {
        let script = format!(
            "*define\neffectblank 0\ndefaultspeed 0,0,0\n{definitions}\ngame\n{body}\nend\n"
        );
        let vm = Vm::new(script.into_bytes(), Dialect::onscripter(Encoding::Utf8), 1);
        let mut engine = Engine::new(vm.unwrap(), Box::new(Files), font::font());
        engine.set_storage(Box::new(MemoryStorage::default()));
        let mut game = Self { engine, now: 1000 };
        game.after(0);
        game
    }

    fn after(&mut self, milliseconds: u64) -> Waiting {
        self.now += milliseconds;
        self.engine.update(self.now).unwrap();
        self.engine.waiting()
    }

    fn input(&mut self, input: Input) {
        self.engine.input(input);
        self.after(0);
        assert_eq!(self.engine.ignored_commands().count(), 0);
    }

    fn pixel(&self, x: u32, y: u32) -> u32 {
        self.engine.screen().pixel(x, y) & 0xff_ffff
    }

    fn int(&self, n: i32) -> i32 {
        self.engine.vm().memory().int(n)
    }

    fn str(&self, n: i32) -> String {
        String::from_utf8(self.engine.vm().memory().str(n).to_vec()).unwrap()
    }
}

/// A sprite of 6 by 20 pixels at (100, 100) that is red, then green, then blue.
const SPRITE: &str = "lsp 5,\":c/3,0,3;>20,20,#ff0000#00ff00#0000ff\",100,100\nprint 1";

#[test]
fn a_new_button_reports_its_name() {
    let body = format!("*start\n{SPRITE}\nbclear\nbsp 5\nbexec $1,%1\ninc %9\nclick");
    let mut game = Game::new("", &body);
    assert_eq!(game.pixel(105, 105), 0xff0000);
    game.input(Input::Move { x: 105, y: 105 });
    assert_eq!((game.pixel(105, 105), game.int(9)), (0x00ff00, 0));
    game.input(Input::Click);
    assert_eq!(game.pixel(105, 105), 0x0000ff);
    assert_eq!((game.str(1).as_str(), game.int(1)), ("S5", 5));
}

#[test]
fn every_key_ends_a_new_wait() {
    let keys = [
        (Input::Click, "LCLICK"),
        (Input::RightClick, "RCLICK"),
        (Input::MiddleClick, "MCLICK"),
        (Input::WheelUp, "WHEELUP"),
        (Input::WheelDown, "WHEELDOWN"),
        (Input::Press(Key::Enter), "RETURN"),
        (Input::Press(Key::Space), "SPACE"),
        (Input::Press(Key::Escape), "RCLICK"),
        (Input::Press(Key::PageUp), "PAGEUP"),
        (Input::Press(Key::PageDown), "PAGEDOWN"),
        (Input::Press(Key::F(5)), "F5"),
        (Input::Press(Key::S), "S"),
        (Input::Press(Key::Letter(b'Q')), "Q"),
        (Input::Press(Key::Digit(3)), "3"),
        (Input::Press(Key::Shift), "SHIFT"),
        (Input::Skip(true), "CTRL"),
    ];
    for (input, name) in keys {
        let mut game = Game::new("", "*start\nbclear\nbexec $1,%1\ncheckkey %2,\"F5\"\nclick");
        game.input(input);
        assert_eq!((game.str(1).as_str(), game.int(1)), (name, -1));
        assert_eq!(game.int(2), i32::from(name == "F5"));
    }
    let mut game = Game::new("", "*start\nbclear\nbtime 100\nbexec $1,%1\nclick");
    game.after(100);
    assert_eq!((game.str(1).as_str(), game.int(1)), ("TIMEOUT", -1));
}

#[test]
fn control_strings_of_new_buttons() {
    let body = format!(
        "*start\n{SPRITE}\nlsph 6,\">9,9,#ffffff\",0,0\nbclear\n\
         bsp 5,\"C6\",\"P6\",\"M6,50,50\"\nbexec %1\nclick"
    );
    let mut game = Game::new("", &body);
    assert_eq!(game.pixel(5, 5), 0);
    game.input(Input::Move { x: 105, y: 105 });
    assert_eq!(
        (game.pixel(5, 5), game.pixel(105, 105)),
        (0xffffff, 0xff0000)
    );
    game.input(Input::Move { x: 5, y: 105 });
    assert_eq!(game.pixel(5, 5), 0);
    game.input(Input::Move { x: 105, y: 105 });
    game.input(Input::Click);
    assert_eq!((game.pixel(5, 5), game.pixel(55, 55)), (0, 0xffffff));
}

#[test]
fn keys_that_must_be_asked_for() {
    let keys = [
        ("getinsert", Input::Press(Key::Insert), -50),
        ("getzxc", Input::Press(Key::Letter(b'Z')), -51),
        ("getzxc", Input::Press(Key::Letter(b'C')), -53),
        ("getmclick", Input::MiddleClick, -70),
        ("getpageup", Input::Press(Key::PageUp), -12),
        ("bcursor", Input::Press(Key::Left), -43),
        ("spclclk", Input::Press(Key::Space), 5),
        ("getmouseover 5,6", Input::Move { x: 101, y: 101 }, 5),
    ];
    for (command, input, number) in keys {
        for (command, number) in [(command, number), ("inc %8", -9)] {
            let body = format!(
                "*start\n{SPRITE}\nbtndef clear\nspbtn 5,5\n{command}\nmov %1,-9\n\
                 movemousecursor 103,110\nbtnwait %1\nclick"
            );
            let mut game = Game::new("", &body);
            if matches!(input, Input::Move { .. }) {
                game.input(Input::Move { x: 0, y: 0 });
            }
            game.input(input);
            let number = match input {
                // Without `spclclk` space does not press the button.
                Input::Press(Key::Space) if number == -9 => 0,
                _ => number,
            };
            assert_eq!(game.int(1), number, "{command} {input:?}");
        }
    }
}

#[test]
fn replies_from_files() {
    let body = "*start\ngetreg $1,\"Software\\Game\",\"Path\"\nexec_dll \"x\\a.dll/1\"\n\
                getret %1\ngetret $2\nclick";
    let game = Game::new("nsadir \"dat\"\narc \"x.sar|y.dll\"", body);
    assert_eq!((game.str(1).as_str(), game.int(1)), ("C:\\g", 7));
    assert_eq!(game.str(2), "yes");
    assert_eq!(game.engine.ignored_commands().count(), 0);
}

#[test]
fn a_gradation_until_the_sprite_is_read_again() {
    let body = "*start\nlsp 1,\">10,11,#010203\",0,0\n\
                sp_rgb_gradation 1,0,0,200,100,0,0,1,2,3,255\nprint 1\nclick\n\
                spreload 1\nprint 1\nclick";
    let mut game = Game::new("", body);
    let column = [0, 5, 10].map(|y| game.pixel(5, y));
    assert_eq!(column, [0x0000c8, 0x320064, 0x640000]);
    game.input(Input::Click);
    game.after(16);
    assert_eq!(game.pixel(5, 5), 0x010203);
}

#[test]
fn a_portrait_becomes_transparent() {
    let body = "*start\nld c,\">40,40,#ff0000\",1\ntal c,128,1\nclick";
    let mut game = Game::new("underline 479", body);
    while game.engine.waiting() == Waiting::Time {
        game.after(16);
    }
    assert_eq!(game.pixel(320, 460), 0x800000);
}

const WINDOW: &str = "setwindow 0,0,10,3,10,10,0,2,0,0,0,#ffffff,0,0,639,479";

#[test]
fn tags_only_at_the_start_of_a_page() {
    let tagged = "*start\n{WINDOW}\n[a]い\n[b]う\n[c]え@\n[d]お\\\n[e]か\nclick\n\
                  *tag\ngettag $1\nadd $2,$1\nreturn";
    let body = tagged.replace("{WINDOW}", WINDOW);
    for (page, all) in [("pagetag", "ade"), ("dec %1", "abcde")] {
        let mut game = Game::new(&format!("{page}\npretextgosub *tag"), &body);
        game.input(Input::Click);
        game.input(Input::Click);
        assert_eq!(game.str(2), all, "{page}");
    }
}

#[test]
fn a_page_ends_near_its_last_line() {
    // Three lines fit. The second and third text find at most two of them left.
    let body = format!("*start\n{WINDOW}\nあ\nい\nう\nclick");
    let mut game = Game::new("linepage2 2", &body);
    let lit = |game: &Game, y| (0..10).any(|x| game.pixel(x, y) != 0);
    assert!(lit(&game, 5));
    game.input(Input::Click);
    assert!(lit(&game, 5) && lit(&game, 17));
    game.input(Input::Click);
    assert!(lit(&game, 5) && !lit(&game, 17));
}

#[test]
fn small_questions() {
    let body = format!(
        "*start\n{WINDOW}\nいう\ngetcursorpos %1,%2\ngetcursorpos2 %3,%4\n\
         splitstring \"4,b\",\",\",%5,$5\ngosub *sub\ncsel \"a\",*x\n\
         *sub\nnextcsel %6\ngosub *deep\nreturn\n*deep\nnextcsel %7\nreturn\n\
         *customsel\ngetlogtext $1,0\nclick\n*x"
    );
    let game = Game::new("mov %7,9", &body);
    assert_eq!([1, 2].map(|n| game.int(n)), [0, 12]);
    assert_eq!([3, 4].map(|n| game.int(n)), [10, 0]);
    assert_eq!((game.int(5), game.str(5).as_str()), (4, "b"));
    assert_eq!((game.int(6), game.int(7)), (1, 0));
    assert_eq!(game.str(1), "いう");
}

#[test]
fn a_sprite_that_belongs_to_the_window() {
    let body = "*start\nlsp 3,\">9,9,#ff0000\",600,5\nprint 1\ntextoff\nclick\ntexton\nclick";
    let mut game = Game::new("windowchip 3", body);
    assert_eq!(game.pixel(603, 8), 0);
    game.input(Input::Click);
    game.after(16);
    assert!(game.pixel(603, 8) > 0);
}
