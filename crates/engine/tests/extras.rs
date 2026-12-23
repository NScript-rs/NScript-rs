// SPDX-License-Identifier: GPL-2.0-or-later

//! Games that use the smaller commands.

#[path = "../../text/tests/font/mod.rs"]
mod font;

use std::io;

use nscript_engine::{
    Assets, Engine, Input, Key, LocalTime, MemoryStorage, Request, SaveTime, Storage, Waiting,
};
use nscript_script::{Dialect, Encoding, Env};
use nscript_vm::Vm;

struct NoFiles;

impl Assets for NoFiles {
    fn read(&mut self, _: &[u8]) -> Option<Vec<u8>> {
        None
    }
}

/// Keeps nothing, and it is always the same moment.
struct Clock;

impl Storage for Clock {
    fn read(&mut self, _: &[u8]) -> Option<Vec<u8>> {
        None
    }
    fn write(&mut self, _: &[u8], _: &[u8]) -> io::Result<()> {
        Ok(())
    }
    fn saved_at(&mut self, _: &[u8]) -> Option<SaveTime> {
        None
    }
    fn now(&mut self) -> Option<LocalTime> {
        Some(LocalTime {
            year: 2026,
            month: 12,
            day: 23,
            hour: 9,
            minute: 41,
            second: 5,
        })
    }
}

const WINDOW: &str = "setwindow 0,0,10,4,10,10,0,2,0,0,0,#ffffff,0,0,639,479";

struct Game {
    engine: Engine,
}

impl Game {
    fn new(definitions: &str, body: &str) -> Self {
        Self::with_storage(definitions, body, Box::new(Clock))
    }

    fn with_storage(definitions: &str, body: &str, storage: Box<dyn Storage>) -> Self {
        let dialect = Dialect::onscripter(Encoding::Utf8);
        Self::with_dialect(definitions, body, storage, dialect)
    }

    fn with_dialect(
        definitions: &str,
        body: &str,
        storage: Box<dyn Storage>,
        dialect: Dialect,
    ) -> Self {
        let script = format!(
            "*define\neffectblank 0\ndefaultspeed 0,0,0\n{definitions}\ngame\n{body}\nend\n"
        );
        let vm = Vm::new(script.into_bytes(), dialect, 1).unwrap();
        let mut engine = Engine::new(vm, Box::new(NoFiles), font::font());
        engine.set_storage(storage);
        let mut game = Self { engine };
        game.run();
        game
    }

    fn run(&mut self) -> Waiting {
        self.engine.update(1000).unwrap();
        self.engine.waiting()
    }

    fn input(&mut self, input: Input) -> Waiting {
        self.engine.input(input);
        self.run()
    }

    fn pixel(&self, x: u32, y: u32) -> u32 {
        self.engine.screen().pixel(x, y) & 0xff_ffff
    }

    fn int(&self, n: i32) -> i32 {
        self.engine.vm().memory().int(n)
    }

    fn str(&self, n: i32) -> String {
        String::from_utf8_lossy(self.engine.vm().memory().str(n)).into_owned()
    }

    fn ignored(&self) -> Vec<String> {
        let names = self.engine.ignored_commands();
        names
            .map(|name| String::from_utf8_lossy(name).into_owned())
            .collect()
    }
}

#[test]
fn the_log_of_text() {
    let body = "*start\nあ\\\nい\\\nputtext \"う@\"\ngettext $0\ngetlog $1,1\ngetlog $2,2\n\
                getlog $3,3\ncheckpage %0,2\ncheckpage %1,3\nclick";
    let mut game = Game::new("", body);
    for _ in 0..3 {
        game.input(Input::Click);
    }
    assert_eq!(
        [0, 1, 2, 3].map(|n| game.str(n)),
        ["う", "い", "あ", ""].map(String::from)
    );
    assert_eq!((game.int(0), game.int(1)), (1, 0));
}

#[test]
fn two_languages() {
    let body = "*start\nlangjpああ@\nlangen^A^@\ngetreadlang %0\ngettext $0\nshowlangjp\n\
                langjpいい@\nlangenB@\ngettext $1\nlangall\ngetreadlang %1\nclick";
    let dialect = Dialect::ponscripter(Encoding::Utf8);
    let mut game = Game::with_dialect(WINDOW, body, Box::new(Clock), dialect);
    // English is shown at first.
    assert_eq!((game.int(0), game.str(0)), (0, String::new()));
    game.input(Input::Click);
    assert_eq!((game.int(0), game.str(0)), (0, "A".into()));
    game.input(Input::Click);
    assert_eq!((game.int(1), game.str(1)), (-1, "Aいい".into()));
}

#[test]
fn a_full_width_mark_before_a_text_speed() {
    let body = "*start\nあ！s0い！sdう！sえ@\ngettext $0\nclick";
    let dialect = Dialect::ponscripter(Encoding::Utf8);
    let mut game = Game::with_dialect(WINDOW, body, Box::new(Clock), dialect);
    game.input(Input::Click);
    assert_eq!(game.str(0), "あいう！sえ");
}

#[test]
fn short_forms_of_commands() {
    // Without an image the window has no picture and no plain area.
    let body = "*start\nsetwindow 5,5,10,4,10,10,0,2,1,0,1\nlsp2 1,\">10,10,#ffffff\",9,9\n\
                setwindow 5,5,10,4,10,10,0,2,1,0,1,0,0,0\nlsp 1,\">10,10,#ff0000\",0,0\nprint 1\n\
                exbtn 1,3:btnwait %0\ncl a\nmov %1,1\nclick";
    let mut game = Game::new(WINDOW, body);
    assert_eq!(game.pixel(3, 3), 0xff0000);
    game.engine.input(Input::Move { x: 5, y: 5 });
    game.input(Input::Click);
    assert_eq!((game.int(0), game.int(1)), (3, 1));
    assert_eq!(game.engine.waiting(), Waiting::Click);
}

#[test]
fn tags() {
    let body = "*tag\ngettag %0,$0\ngettaglog $1,0\nreturn\n\
                *start\n[12/Ann]あ\\\n[7/Bob]い\ngettaglog $2,1\nclick";
    let mut game = Game::new("pretextgosub *tag", body);
    assert_eq!((game.int(0), game.str(0)), (12, "Ann".into()));
    game.input(Input::Click);
    assert_eq!((game.int(0), game.str(0)), (7, "Bob".into()));
    assert_eq!(
        (game.str(1), game.str(2)),
        ("7/Bob".into(), "12/Ann".into())
    );
}

#[test]
fn extra_keys_end_one_wait() {
    let body = "*start\ngetfunction:getenter:gettab:getpage\nbtnwait %0\n\
                getfunction\nbtnwait %1\ngettab\nbtnwait %2\ngetpage:btnwait %3\n\
                getenter:btnwait %4\nbtnwait %5\nclick";
    let mut game = Game::new("", body);
    game.input(Input::Press(Key::F(3)));
    game.input(Input::Press(Key::F(12)));
    game.input(Input::Press(Key::Tab));
    game.input(Input::Press(Key::PageDown));
    game.input(Input::Press(Key::Enter));
    // Without `getenter` it is a click again.
    game.input(Input::Press(Key::Enter));
    assert_eq!(
        [0, 1, 2, 3, 4, 5].map(|n| game.int(n)),
        [-23, -32, -20, -13, -19, 0]
    );
}

#[test]
fn a_button_can_answer_to_the_press_and_the_drag() {
    let body = "*start\nbtn 1,0,0,10,10,0,0\nbtndown 1:btnwait2 %0\nbtndown 1:btnwait2 %1\n\
                btnwait2 %2\nclick";
    let mut game = Game::new("", body);
    game.engine.input(Input::Move { x: 5, y: 5 });
    game.input(Input::MouseDown);
    assert_eq!(game.int(0), 1);
    game.input(Input::Move { x: 50, y: 5 });
    assert_eq!(game.int(1), 0);
    game.engine.input(Input::Move { x: 5, y: 5 });
    game.input(Input::MouseDown);
    assert!(matches!(game.run(), Waiting::Button(_)));
    game.input(Input::Click);
    assert_eq!(game.int(2), 1);
}

#[test]
fn clear_parts_of_a_button_can_let_clicks_through() {
    // The sprite of a string is clear between its two characters.
    let body = "*start\nbtndef \"\"\nlsp 1,\":s/20,20,20;#ffffffああ\",0,0\nspbtn 1,1\n\
                transbtn\nbtnwait %0\nclick";
    let mut game = Game::new("", body);
    game.engine.input(Input::Move { x: 30, y: 5 });
    game.input(Input::Click);
    assert_eq!(game.int(0), 0);
}

#[test]
fn time_volumes_and_the_screen() {
    let body = "*start\ndate %0,%1,%2\ntime %3,%4,%5\ngetsevol %6\nsevol 30:getsevol %7\n\
                getbgmvol %8\nisfull %9\nmenu_full\nisfull %10\ninput $0,\"Name?\",\"Ann\",8,0\n\
                movemousecursor 3,4\nclick";
    let mut game = Game::new("defbgm 0\ndefmp3vol 40", body);
    assert_eq!(
        [0, 1, 2, 3, 4, 5].map(|n| game.int(n)),
        [26, 12, 23, 9, 41, 5]
    );
    assert_eq!([6, 7, 8, 9, 10].map(|n| game.int(n)), [100, 30, 40, 0, 1]);
    assert_eq!(game.str(0), "Ann");
    let requests = game.engine.take_requests();
    assert!(requests.contains(&Request::Fullscreen(true)));
    assert!(requests.contains(&Request::MoveCursor { x: 3, y: 4 }));
    let volumes: Vec<_> = requests
        .iter()
        .filter_map(|request| match request {
            Request::Sound { command, .. } => Some(*command),
            _ => None,
        })
        .collect();
    assert_eq!(volumes, ["bgmvol", "sevol"]);
}

#[test]
fn going_back_to_the_definitions() {
    let body = "*start\nif %200==1 goto *done\nmov %200,1\nmov %0,5\ndefinereset\n\
                *done\nclick";
    let storage = Box::new(MemoryStorage::default());
    // %200 is global, so the file keeps it.
    let game = Game::with_storage("numalias seven,7\nglobalon", body, storage);
    assert_eq!((game.int(0), game.int(200)), (0, 1));
}

#[test]
fn some_commands_do_nothing_on_purpose() {
    let body = "*start\nshell \"calc.exe\":texec2:mode_ext\nclick";
    let mut game = Game::new("nsa\nversionstr \"a\",\"b\"", body);
    assert_eq!(game.ignored(), Vec::<String>::new());
    assert!(
        game.engine
            .take_requests()
            .iter()
            .all(|request| !matches!(request, Request::Warning(_)))
    );
}

#[test]
fn a_log_sprite_has_line_breaks() {
    let body = "*start\nlogsp2 1,\"a\\b\",0,0,20,20,0,0,#ff0000\nprint 1\nclick";
    let game = Game::new("", body);
    assert_eq!((game.pixel(3, 3), game.pixel(3, 23)), (0xff0000, 0xff0000));
}

#[test]
fn a_line_without_a_tag_clears_the_name() {
    let body = "*start\n[Rena]あ\\\nい\\\nclick\n*tag\ngettag $1\nadd $2,$1+\",\"\nreturn";
    let mut game = Game::new("pretextgosub *tag", body);
    assert_eq!(game.str(1), "Rena");
    game.input(Input::Click);
    assert_eq!((game.str(1).as_str(), game.str(2).as_str()), ("", "Rena,,"));
}

#[test]
fn a_text_sprite_shows_a_variable() {
    let picture = |text: &str| {
        let body = format!(
            "*start\nmov $5,\"あい\"\nlsp 1,\":s/20,20,0;#ffffff{text}\",0,0\nprint 1\nclick"
        );
        let game = Game::new("numalias who,5", &body);
        game.engine.screen().pixels().to_vec()
    };
    let words = picture("あい");
    assert_eq!(picture("$5"), words);
    assert_eq!(picture("$who"), words);
    assert_eq!(picture("$5+$5"), words);
    assert_ne!(picture("う$5"), words);
}
