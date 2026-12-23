// SPDX-License-Identifier: GPL-2.0-or-later

//! Direct drawing, movies, layers, plug-in effects, click traps and skipping.

#[path = "../../text/tests/font/mod.rs"]
mod font;

use nscript_engine::{Assets, Engine, Input, Key, MemoryStorage, Request, Waiting};
use nscript_script::{Dialect, Encoding, Env};
use nscript_vm::Vm;

const MOVIE: &[u8] = include_bytes!("../../video/tests/data/clip.mpg");
const MP4: &[u8] = include_bytes!("../../video/tests/data/clip.mp4");

struct Files;

impl Assets for Files {
    fn read(&mut self, name: &[u8]) -> Option<Vec<u8>> {
        match name {
            b"clip.mpg" => Some(MOVIE.to_vec()),
            b"CD/clip.mp4" => Some(MP4.to_vec()),
            b"broken.mpg" => Some(b"no movie".to_vec()),
            // Two pixels, red and blue, in a 24 bit BMP.
            b"two.bmp" => {
                let mut data = b"BM".to_vec();
                for number in [62u32, 0, 54, 40, 2, 1, 1 | 24 << 16, 0, 8, 0, 0, 0, 0] {
                    data.extend(number.to_le_bytes());
                }
                data.extend([0, 0, 255, 255, 0, 0, 0, 0]);
                Some(data)
            }
            _ => None,
        }
    }

    fn find_elsewhere(&self, name: &[u8]) -> Option<Vec<u8>> {
        (name == b"mov/clip.mp4").then(|| b"CD/clip.mp4".to_vec())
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
        let dialect = Dialect::onscripter(Encoding::Utf8);
        let vm = Vm::new(script.into_bytes(), dialect, 1).unwrap();
        let mut engine = Engine::new(vm, Box::new(Files), font::font());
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

    fn input(&mut self, input: Input) -> Waiting {
        self.engine.input(input);
        self.after(0)
    }

    fn pixel(&self, x: u32, y: u32) -> u32 {
        self.engine.screen().pixel(x, y) & 0xff_ffff
    }

    fn int(&self, n: i32) -> i32 {
        self.engine.vm().memory().int(n)
    }
}

#[test]
fn blt_and_draw_change_the_screen_at_once() {
    let body = "*start\nbg #00ff00,1\nbtndef \"two.bmp\"\nblt 0,0,640,480,0,0,2,1\nclick\n\
                lsp 1,\">10,10,#ffffff\",0,0\ndrawclear\ndrawsp 1,0,255,20,20\nclick\ndraw\nclick";
    let mut game = Game::new("", body);
    assert_eq!(
        (game.pixel(0, 0), game.pixel(639, 479)),
        (0xff0000, 0x0000ff)
    );
    game.input(Input::Click);
    assert_eq!(game.pixel(0, 0), 0xff0000);
    game.input(Input::Click);
    assert_eq!((game.pixel(0, 0), game.pixel(25, 25)), (0, 0xffffff));
}

#[test]
fn a_movie_plays_to_its_end() {
    let body = "*start\nbg #00ff00,1\nmovie \"clip.mpg\"\nmov %0,1\nmpegplay \"clip.mpg\",1\nclick";
    let mut game = Game::new("", body);
    assert_eq!(game.engine.waiting(), Waiting::Time);
    assert_ne!(game.pixel(300, 200), 0x00ff00);
    assert_eq!(game.input(Input::Click), Waiting::Time);
    let first = game.engine.screen().pixels().to_vec();
    game.after(100);
    assert!(game.engine.screen().pixels() != first);
    while game.int(0) == 0 {
        let next = game.engine.next_change().unwrap();
        game.after(next.saturating_sub(game.now).max(1));
        assert!(game.now < 60_000);
    }
    // A click ends the second one, and the scene is back.
    assert_eq!(game.engine.waiting(), Waiting::Click);
    game.input(Input::Click);
    assert_eq!(game.pixel(300, 200), 0x00ff00);
    let requests = game.engine.take_requests();
    let count = |wanted: fn(&Request) -> bool| requests.iter().filter(|r| wanted(r)).count();
    assert_eq!(count(|r| matches!(r, Request::MovieSound { .. })), 2);
    assert_eq!(count(|r| matches!(r, Request::MovieEnd)), 2);
}

#[test]
fn a_movie_can_repeat_until_a_click() {
    let mut game = Game::new("", "*start\nmovie \"clip.mpg\",click,loop\nmov %0,1\nclick");
    for _ in 0..300 {
        game.after(33);
    }
    assert_eq!((game.engine.waiting(), game.int(0)), (Waiting::Click, 0));
    game.input(Input::Click);
    assert_eq!(game.int(0), 1);
}

#[test]
fn movies_that_do_not_work_are_left_out() {
    let body = "*start\nmovie \"none.mpg\"\nmpegplay \"broken.mpg\",0\nmov %0,1\nclick";
    let mut game = Game::new("", body);
    assert_eq!(game.int(0), 1);
    let requests = game.engine.take_requests();
    assert!(matches!(
        &requests[..],
        [Request::Warning(_), Request::Warning(_)]
    ));
}

#[test]
fn layers_fall_where_a_sprite_shows_them() {
    let body = "*start\nlayermessage 0,\"i|two.bmp\"\nlayermessage 0,\"s|1,5,0,0,0\"\n\
                lsp 5,\"*0\"\nprint 1\nclick\nlayermessage 0,\"n\"\ngetret %0\nvsp 5,0\nprint 1\nclick";
    let mut game = Game::new("setlayer 0,10,\"dll\\snow.dll\"", body);
    for _ in 0..100 {
        game.after(10);
    }
    let shown = |game: &Game| {
        game.engine
            .screen()
            .pixels()
            .iter()
            .any(|p| p & 0xffffff != 0)
    };
    assert!(shown(&game));
    assert!(game.engine.next_change().is_some());
    game.input(Input::Click);
    assert!(game.int(0) > 0);
    assert!(!shown(&game));
    assert_eq!(game.engine.next_change(), None);
}

#[test]
fn plug_in_effects() {
    let body = "*start\nbg #ff0000,1\nbg #0000ff,99,1000,\"trvswave.dll/\"\nclick";
    let mut game = Game::new("", body);
    game.after(500);
    let colors: std::collections::BTreeSet<_> = game.engine.screen().pixels().iter().collect();
    // The waves leave black gaps, which a crossfade does not.
    assert!(
        colors.contains(&0xff000000) && colors.len() > 1,
        "{colors:x?}"
    );
    assert_eq!(game.after(500), Waiting::Click);
    assert_eq!(game.pixel(0, 0), 0x0000ff);
}

#[test]
fn a_trap_jumps_at_a_click() {
    let body = "*start\ntrap *there\nwait 1000\nmov %0,1\nclick\n\
                *there\ntrap stop\nlr_trap *end\nbg #ff0000,10,1000\nmov %0,2\nclick\n\
                *end\nmov %0,3\nclick";
    let mut game = Game::new("", body);
    assert_eq!(game.input(Input::RightClick), Waiting::Time);
    assert_eq!((game.input(Input::Click), game.int(0)), (Waiting::Time, 0));
    // The effect ends at once with its last picture.
    game.input(Input::RightClick);
    assert_eq!((game.pixel(0, 0), game.int(0)), (0xff0000, 3));
    // It works once.
    assert_eq!(game.engine.waiting(), Waiting::Click);
}

#[test]
fn skipping_stops_at_new_text() {
    let body = "*start\nmov %9,0\n*again\nあ\\\nif %9 = 1 い\\\nmov %9,1:inc %0\nif %0 < 2 goto *again\nclick";
    let mut game = Game::new("kidokuskip", body);
    game.input(Input::Click);
    assert_eq!(game.int(0), 1);
    game.input(Input::Press(Key::S));
    assert_eq!(game.int(0), 1, "stopped at the second text");
    game.input(Input::Click);
    assert_eq!(game.int(0), 2);
}

#[test]
fn lines_can_be_pages() {
    let body = "*start\nあ\nmov %0,1\nい\nmov %0,2\nclick";
    let mut game = Game::new("linepage", body);
    assert_eq!((game.engine.waiting(), game.int(0)), (Waiting::Click, 0));
    game.input(Input::Click);
    assert_eq!((game.engine.waiting(), game.int(0)), (Waiting::Click, 1));
}

#[test]
fn a_roll_of_names() {
    let body = "*start\nbg #00ff00,1\nbtndef \"two.bmp\"\n\
                endroll 3,3,1,1,0,-1,1,1,1,100,1\nmov %0,1\nclick";
    let mut game = Game::new("", body);
    assert_eq!((game.pixel(3, 3), game.pixel(4, 3)), (0xff0000, 0xff00));
    assert_eq!((game.after(19), game.int(0)), (Waiting::Time, 0));
    assert_eq!((game.after(1), game.int(0)), (Waiting::Click, 1));
}

#[test]
fn skipping_stops_at_a_choice_that_asks_again() {
    let body = "*start\nclick\n*ask\ninc %1\ntextbtnwait %0\nif %0=0 goto *ask\nclick";
    let mut game = Game::new("", body);
    let waiting = game.input(Input::Skip(true));
    assert!(matches!(waiting, Waiting::Button(_)));
    assert_eq!(game.int(1), 2);
}

#[test]
fn an_mp4_movie_keeps_its_shape_and_can_be_in_another_folder() {
    // 48x32 on 640x480 leaves 26 rows free above and below.
    let mut game = Game::new(
        "",
        "*start\nbg #00ff00,1\nmpegplay \"mov/clip.mp4\",0\nmov %0,1\nclick",
    );
    let black = 0;
    assert_eq!(game.pixel(320, 20), black);
    assert_ne!(game.pixel(320, 240), black);
    let requests = game.engine.take_requests();
    let sound = requests.iter().find_map(|r| match r {
        Request::MovieSound { file, .. } => Some(file.as_slice()),
        _ => None,
    });
    assert_eq!(sound, Some(&b"CD/clip.mp4"[..]));
    game.after(500);
    assert_eq!((game.int(0), game.pixel(320, 20)), (1, 0x00ff00));
}
