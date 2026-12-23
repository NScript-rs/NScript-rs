// SPDX-License-Identifier: GPL-2.0-or-later

//! Small games, played by the test.

#[path = "../../text/tests/font/mod.rs"]
mod font;

use nscript_engine::{Assets, Engine, Input, Key, Request, Waiting};
use nscript_script::{Dialect, Encoding, Env};
use nscript_vm::Vm;

struct NoFiles;

impl Assets for NoFiles {
    fn read(&mut self, _: &[u8]) -> Option<Vec<u8>> {
        None
    }
}

struct Game {
    engine: Engine,
    now: u64,
}

impl Game {
    /// A game of 640 by 480 with these definitions and this body. Its text appears at once.
    fn new(definitions: &str, body: &str) -> Self {
        let script = format!(
            "*define\neffectblank 0\ndefaultspeed 0,0,0\n{definitions}\ngame\n{body}\nend\n"
        );
        let dialect = Dialect::onscripter(Encoding::Utf8);
        let vm = Vm::new(script.into_bytes(), dialect, 1).unwrap();
        let mut game = Self {
            engine: Engine::new(vm, Box::new(NoFiles), font::font()),
            now: 1000,
        };
        game.after(0);
        game
    }

    fn after(&mut self, milliseconds: u64) -> Waiting {
        self.now += milliseconds;
        self.engine.update(self.now).unwrap();
        self.engine.waiting()
    }

    fn click(&mut self) -> Waiting {
        self.engine.input(Input::Click);
        self.after(0)
    }

    fn click_at(&mut self, x: i32, y: i32) -> Waiting {
        self.engine.input(Input::Move { x, y });
        self.click()
    }

    fn pixel(&self, x: u32, y: u32) -> u32 {
        self.engine.screen().pixel(x, y) & 0xff_ffff
    }

    fn int(&self, n: i32) -> i32 {
        self.engine.vm().memory().int(n)
    }
}

#[test]
fn pictures_change_only_with_an_effect() {
    let body = "*start\nbg #ff0000,1\nlsp 1,\">10,10,#00ff00\",5,5\ndelay 10\nprint 10,100\nclick";
    let mut game = Game::new("", body);
    assert_eq!(
        (game.pixel(6, 6), game.engine.waiting()),
        (0xff0000, Waiting::Click)
    );
    assert_eq!(game.after(10), Waiting::Time);
    game.after(50);
    let half = game.pixel(6, 6);
    assert!(
        (0x60_0000..0x90_0000).contains(&half) && half & 0xff00 > 0x6000,
        "{half:06x}"
    );
    assert_eq!(game.after(50), Waiting::Click);
    assert_eq!((game.pixel(6, 6), game.pixel(50, 50)), (0x00ff00, 0xff0000));
    assert_eq!(game.click(), Waiting::Ended);
}

#[test]
fn a_click_ends_an_effect_and_a_delay_but_not_a_wait() {
    let body = "*start\nbg #0000ff,10,1000\ndelay 1000\nwait 1000\nmov %0,1\nclick";
    let mut game = Game::new("", body);
    game.after(10);
    game.click();
    assert_eq!(
        (game.pixel(0, 0), game.engine.waiting()),
        (0x0000ff, Waiting::Click)
    );
    assert_eq!(game.click(), Waiting::Time);
    assert_eq!((game.click(), game.int(0)), (Waiting::Time, 0));
    assert_eq!((game.after(1000), game.int(0)), (Waiting::Click, 1));
}

#[test]
fn text_waits() {
    let body = "*start\nあ@い\\\nmov %0,1\nう!w500\nmov %0,2\nclick";
    let mut game = Game::new("", body);
    assert_eq!((game.click(), game.int(0)), (Waiting::Click, 0));
    assert_eq!((game.click(), game.int(0)), (Waiting::Time, 1));
    assert_eq!((game.after(500), game.int(0)), (Waiting::Click, 2));
}

#[test]
fn text_routine() {
    let body = "*text\ninc %0:ispage %1:click:texec:return\n\
                *start\nあ@い@\nう\\\nmov %2,1\nclick";
    let mut game = Game::new("textgosub *text", body);
    assert_eq!((game.int(0), game.int(1)), (1, 0));
    game.click();
    assert_eq!((game.int(0), game.int(1)), (2, 0));
    game.click();
    assert_eq!((game.int(0), game.int(1), game.int(2)), (3, 1, 0));
    game.click();
    assert_eq!((game.int(0), game.int(2)), (3, 1));
}

#[test]
fn choices() {
    let body = "*start\nselect \"あ\",*a,\n\"い\",*b\n*a\nmov %0,1:click\n*b\nmov %0,2:click";
    let mut game = Game::new("", body);
    let Waiting::Button(places) = game.engine.waiting() else {
        panic!("no choices");
    };
    assert_eq!(places.len(), 2);
    assert!(matches!(game.click_at(-1, -1), Waiting::Button(_)));
    let (_, second) = places.iter().find(|(number, _)| *number == 2).unwrap();
    assert_eq!(game.click_at(second.x + 1, second.y + 1), Waiting::Click);
    assert_eq!(game.int(0), 2);
}

#[test]
fn custom_choices() {
    let body = "*customsel\ngetcselnum %0:getcselstr $0,1\n\
                cselbtn 0,10,100,100:cselbtn 1,11,100,200\n\
                selectbtnwait %1:sub %1,10:cselgoto %1\n\
                *start\ncsel \"xx\",*a,\"yy\",*b\n*a\nmov %2,1:click\n*b\nmov %2,2:click";
    let mut game = Game::new("", body);
    assert_eq!(
        (game.int(0), game.engine.vm().memory().str(0)),
        (2, &b"yy"[..])
    );
    assert_eq!(game.click_at(101, 201), Waiting::Click);
    assert_eq!(game.int(2), 2);
}

#[test]
fn sprite_buttons() {
    let body = "*start\nlsp 1,\":/2,0,3;>20,10,#ff0000#0000ff\",10,10\nlsp 2,\">5,5,#00ff00\",300,300\n\
                print 1\nspbtn 1,7\nexbtn 1,8,\"P2S1,(a.wav)\":exbtn_d \"C2\"\n\
                btnwait2 %0\nbtnwait2 %1\nbtntime 300:btnwait %2\nclick";
    let mut game = Game::new("", body);
    assert_eq!((game.pixel(12, 12), game.pixel(301, 301)), (0xff0000, 0));
    game.engine.input(Input::Move { x: 12, y: 12 });
    assert_eq!(
        (game.pixel(12, 12), game.pixel(301, 301)),
        (0x0000ff, 0x00ff00)
    );
    let sound = Request::ButtonSound {
        channel: 1,
        file: b"a.wav".to_vec(),
    };
    assert!(game.engine.take_requests().contains(&sound));
    game.click();
    assert_eq!(game.int(0), 8);
    game.engine.input(Input::RightClick);
    game.after(0);
    assert_eq!(game.int(1), -1);
    assert_eq!(game.after(300), Waiting::Click);
    assert_eq!(game.int(2), -2);
}

#[test]
fn keys_choose_buttons() {
    let body = "*start\nbtn 1,0,0,10,10,0,0\nbtn 2,20,0,10,10,0,0\nbtnwait %0\nclick";
    let mut game = Game::new("", body);
    game.engine.input(Input::Press(Key::Down));
    game.engine.input(Input::Press(Key::Down));
    game.engine.input(Input::Press(Key::Enter));
    game.after(0);
    assert_eq!(game.int(0), 2);
}

#[test]
fn moving_sprites_and_queries() {
    let body = "*start\nlsp 3,\">8,4,#ffffff\",10,20\nmsp 3,5,-5,-55\nprint 1\n\
                getspsize 3,%0,%1,%2\ngetsppos 3,%3,%4\namsp 3,0,0\ngetsppos 3,%5,%6\n\
                vsp 3,0\ngetspmode %7,3\ncsp -1\ngetspsize 3,%0,%9\nclick";
    let game = Game::new("", body);
    assert_eq!(
        [1, 2, 3, 4, 5, 6, 7].map(|n| game.int(n)),
        [4, 1, 15, 15, 0, 0, 0]
    );
    let shade = game.pixel(16, 16) & 0xff;
    assert!((195..=205).contains(&shade), "{shade}");
}

#[test]
fn skipping_passes_text_but_not_choices() {
    let body = "*start\nあ@い\\\ndelay 5000\nselect \"a\",*start,\"b\",*start";
    let mut game = Game::new("", body);
    game.engine.input(Input::Press(Key::S));
    assert!(matches!(game.after(20), Waiting::Button(_)));
}

#[test]
fn a_missing_jump_target_is_reported() {
    let mut game = Game::new("", "*start\nselect \"a\",*nowhere\nclick");
    let Waiting::Button(places) = game.engine.waiting() else {
        panic!("no choices");
    };
    let (_, area) = places[0];
    game.engine.input(Input::Move {
        x: area.x,
        y: area.y,
    });
    game.engine.input(Input::Click);
    assert!(game.engine.update(game.now).is_err());
    assert_eq!(game.after(0), Waiting::Click);
}

#[test]
fn reset_starts_again() {
    let body =
        "*start\nif %200=1 click\nmov %200,1\nbg #ff0000,1\nlsp 1,\">9,9,#ffffff\",0,0\nreset";
    let game = Game::new("", body);
    assert_eq!(
        (game.engine.waiting(), game.pixel(1, 1)),
        (Waiting::Click, 0)
    );
}

#[test]
fn ponscripter_ranges() {
    let sprites: String = (1..=4)
        .map(|n| format!("lsp {n},\":/3,0,3;>30,9,#000001#000002#000003\",{n}0,0\n"))
        .collect();
    let body = format!(
        "*start\n{sprites}cell 1,3,2\nvsp 4,3,0\nspbtn 1,3,7\nmsp 4,-55\nbtnwait2 %0\n\
         csp 1,3\ngetspmode %1,1\nvsp 4,1\nclick"
    );
    let mut game = Game::new("", &body);
    game.click_at(20, 5);
    assert_eq!(
        (game.int(0), game.int(1), game.engine.waiting()),
        (8, 0, Waiting::Click)
    );
}

const WINDOW: &str = "setwindow 0,0,10,4,10,10,0,2,100,0,0,#ffffff,0,0,639,479";

#[test]
fn text_appears_one_character_at_a_time() {
    let body = format!("*start\n{WINDOW}\nbg white,1\ntextcolor #ff0000\nああああ@ああ\\\nclick");
    let mut game = Game::new("", &body);
    let shown = |game: &Game| [5, 15, 25, 35, 45].map(|x| game.pixel(x, 5) == 0xff0000);
    assert_eq!(shown(&game), [true, false, false, false, false]);
    assert_eq!(game.after(99), Waiting::Time);
    game.after(1);
    assert_eq!(shown(&game), [true, true, false, false, false]);
    // A click shows the rest, but only to the next wait.
    assert_eq!(game.click(), Waiting::Click);
    assert_eq!(shown(&game), [true, true, true, true, false]);
    assert_eq!(game.click(), Waiting::Time);
    assert_eq!(shown(&game), [true, true, true, true, true]);
    assert_eq!(game.after(200), Waiting::Click);
    // The next page is empty.
    assert_eq!(game.click(), Waiting::Click);
    assert_eq!(shown(&game), [false; 5]);
}

#[test]
fn a_late_update_shows_all_characters_that_are_due() {
    let body = format!("*start\n{WINDOW}\ntextspeed 20\nbg white,1\ntextcolor #ff0000\nああああ\\");
    let mut game = Game::new("", &body);
    game.after(45);
    let shown = [5, 15, 25, 35].map(|x| game.pixel(x, 5) == 0xff0000);
    assert_eq!(shown, [true, true, true, false]);
}

#[test]
fn a_cursor_shows_where_text_waits() {
    let body = format!(
        "*start\n{WINDOW}\ntextspeed 0\nbg white,1\n\
         setcursor 0,\">4,4,#00ff00\",1,2\nabssetcursor 1,\">4,4,#0000ff\",100,50\n\
         あ@あ\\\nclick"
    );
    let mut game = Game::new("", &body);
    assert_eq!(
        (game.pixel(12, 3), game.pixel(101, 51)),
        (0x00ff00, 0xffffff)
    );
    game.click();
    assert_eq!(
        (game.pixel(22, 3), game.pixel(101, 51)),
        (0xffffff, 0x0000ff)
    );
    game.click();
    assert_eq!(game.pixel(101, 51), 0xffffff);
}

#[test]
fn choices_change_colour_under_the_pointer() {
    let body = format!(
        "*start\n{WINDOW}\nbg black,1\nselectcolor #00ff00,#ff0000\n\
         select \"ああ\",*a,\"あ\",*b\n*a\nmov %0,1\nclick\n*b\nmov %0,2\nclick"
    );
    let mut game = Game::new("", &body);
    assert_eq!((game.pixel(15, 5), game.pixel(5, 17)), (0xff0000, 0xff0000));
    game.engine.input(Input::Move { x: 5, y: 17 });
    assert_eq!((game.pixel(15, 5), game.pixel(5, 17)), (0xff0000, 0x00ff00));
    game.click();
    assert_eq!((game.int(0), game.pixel(5, 17)), (2, 0));
}

#[test]
fn text_as_a_sprite() {
    let body = "*start\nlsp 1,\":s/10,10,0;#ff0000#0000ffああ\",20,30\n\
                strsp 2,\"あ\",50,60,5,1,10,10,0,0,0,0,#00ff00\nprint 1\nclick\n\
                cell 1,1\nprint 1\nclick";
    let mut game = Game::new("", body);
    assert_eq!(
        (game.pixel(35, 35), game.pixel(55, 65)),
        (0xff0000, 0x00ff00)
    );
    game.click();
    assert_eq!(game.pixel(35, 35), 0x0000ff);
}
