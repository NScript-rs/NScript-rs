// SPDX-License-Identifier: GPL-2.0-or-later

//! Small games, played by the test.

#[path = "../../text/tests/font/mod.rs"]
mod font;

use std::{cell::RefCell, io, rc::Rc};

use nscript_engine::{
    Assets, Engine, Input, Key, MemoryStorage, Request, SaveTime, Storage, Waiting,
};
use nscript_script::{Dialect, Encoding, Env};
use nscript_vm::Vm;

struct NoFiles;

impl Assets for NoFiles {
    fn read(&mut self, _: &[u8]) -> Option<Vec<u8>> {
        None
    }
}

/// Storage that several games can use.
#[derive(Clone, Default)]
struct Shared(Rc<RefCell<MemoryStorage>>);

impl Storage for Shared {
    fn read(&mut self, name: &[u8]) -> Option<Vec<u8>> {
        self.0.borrow_mut().read(name)
    }
    fn write(&mut self, name: &[u8], data: &[u8]) -> io::Result<()> {
        self.0.borrow_mut().write(name, data)
    }
    fn saved_at(&mut self, name: &[u8]) -> Option<SaveTime> {
        self.0.borrow_mut().saved_at(name)
    }
}

struct Game {
    engine: Engine,
    now: u64,
}

impl Game {
    /// A game of 640 by 480 with these definitions and this body. Its text appears at once.
    fn new(definitions: &str, body: &str) -> Self {
        Self::with_storage(definitions, body, Shared::default())
    }

    fn with_storage(definitions: &str, body: &str, storage: Shared) -> Self {
        let script = format!(
            "*define\neffectblank 0\ndefaultspeed 0,0,0\n{definitions}\ngame\n{body}\nend\n"
        );
        let dialect = Dialect::onscripter(Encoding::Utf8);
        let vm = Vm::new(script.into_bytes(), dialect, 1).unwrap();
        let mut engine = Engine::new(vm, Box::new(NoFiles), font::font());
        engine.set_storage(Box::new(storage));
        let mut game = Self { engine, now: 1000 };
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

/// -2 is the wheel in games that ask for it, and opens their log.
#[test]
fn late_buttons_are_not_the_wheel() {
    let mut game = Game::new("usewheel\n", "*start\nbtntime 300:btnwait %0\nclick");
    assert_eq!(game.after(300), Waiting::Click);
    assert_eq!(game.int(0), -5);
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

#[test]
fn a_loaded_game_goes_on_at_the_start_of_the_page() {
    let definitions = "dim ?3[1][2]\nselectcolor #00ff00,#ff0000";
    let body = format!(
        "*start\r\n{WINDOW}\ntextspeed 0\ntextcolor #ff0000\r\n\
         bg #0000ff,1\nlsp 5,\">10,10,#00ff00\",300,300,128\nlsph 6,\">9,9,#ffffff\",1,2\n\
         lsp2 7,\">20,20,#ffffff\",400,400,50,50,0\nbgm \"a.ogg\"\nwave \"b.wav\"\n\
         for %5=1 to 3:gosub *page:next\nend\n\
         *page\r\nmov ?3[1][2],%5*10:mov $4,\"x\":stralias dummy,\"\"\n\
         あ@\nい\\\ninc %6\nreturn"
    )
    .replace(":stralias dummy,\"\"", "");
    let storage = Shared::default();
    let mut game = Game::with_storage(definitions, &body, storage.clone());
    // To the middle of the second page.
    for _ in 0..3 {
        assert_eq!(game.click(), Waiting::Click);
    }
    assert_eq!((game.int(5), game.int(6)), (2, 1));
    assert!(game.engine.save_game(1, Some(b"title")));

    let mut loaded = Game::with_storage(definitions, &body, storage);
    assert!(!loaded.engine.load_game(2).unwrap());
    loaded.engine.take_requests();
    assert!(loaded.engine.load_game(1).unwrap());
    let sounds: Vec<_> = loaded.engine.take_requests();
    assert!(matches!(
        &sounds[..],
        [
            Request::Sound {
                command: "stop",
                ..
            },
            Request::Sound {
                command: "loopbgmstop",
                ..
            },
            Request::Sound { command: "bgm", .. },
        ]
    ));
    loaded.after(0);
    assert_eq!((loaded.int(5), loaded.int(6)), (2, 1));
    let places = [
        (5, 5),
        (15, 5),
        (5, 17),
        (305, 305),
        (400, 400),
        (3, 3),
        (639, 479),
    ];
    let pixels = places.map(|(x, y)| loaded.pixel(x, y));
    assert_eq!(pixels[..3], [0xff0000, 0x0000ff, 0x0000ff], "one letter");
    assert_eq!(pixels[4..], [0xffffff, 0xff0000, 0x0000ff]);
    let mixed = pixels[3];
    assert!(
        mixed & 0xff > 0x70 && mixed >> 8 & 0xff > 0x70,
        "{mixed:06x}"
    );
    let memory = loaded.engine.vm().memory();
    assert_eq!(
        (memory.array(3, &[1, 2]), memory.str(4)),
        (Some(20), &b"x"[..])
    );
    // The loop and the call go on: two waits in each of the pages 2 and 3.
    for _ in 0..3 {
        assert_eq!(loaded.click(), Waiting::Click);
    }
    assert_eq!(loaded.click(), Waiting::Ended);
    assert_eq!((loaded.int(5), loaded.int(6)), (4, 3));
}

#[test]
fn save_commands() {
    let definitions = "globalon\nloadgosub *loaded\nsavedir \"s\"";
    let body = "*loaded\nmov %9,1:return\n\
                *start\nif %200>0 goto *second\n\
                savefileexist %0,3\nmov %1,5\nmov %200,7\nmov $201,\"g\"\nsavepoint\nmov %1,6\n\
                savegame2 3,\"name\"\nsavefileexist %2,3\ngetsavestr $3,3\n\
                if %9=0 loadgame 3\nend\n*second\nmov %1,%200\nend";
    let storage = Shared::default();
    let mut game = Game::with_storage(definitions, body, storage.clone());
    assert_eq!(game.after(0), Waiting::Ended);
    // `savegame2` is still there after loading, so it runs twice.
    let ints = [0, 1, 2, 9].map(|n| game.int(n));
    assert_eq!(ints, [0, 6, 1, 1]);
    assert_eq!(game.engine.vm().memory().str(3), b"name");
    let mut storage = storage;
    assert!(storage.read(b"s\\save3.dat").is_some());

    let game = Game::with_storage(definitions, body, storage);
    assert_eq!(game.int(1), 7, "global variables stay");
    assert_eq!(game.engine.vm().memory().str(201), b"g");
}

#[test]
fn a_save_from_another_script_is_refused() {
    let storage = Shared::default();
    let long = "*start\n".to_owned() + &"mov %0,1\n".repeat(50) + "あ\\";
    let mut game = Game::with_storage("", &long, storage.clone());
    assert!(game.engine.save_game(1, None));
    let mut other = Game::with_storage("", "*start\nmov %1,3\nclick", storage);
    assert!(other.engine.load_game(1).is_err());
    assert_eq!((other.int(1), other.after(0)), (3, Waiting::Click));
}

#[test]
fn screenshots() {
    let body = "*start\nbg #ff0000,1\nlsp 1,\">320,480,#0000ff\",0,0\nprint 1\n\
                getscreenshot 5,3\ncsp 1\nsavescreenshot \"pic\\a.bmp\"\n\
                lsp 2,\":c;pic\\a.bmp\",100,100\nprint 1\nclick";
    let game = Game::new("", body);
    let pixels = [100, 101, 103, 104, 105].map(|x| game.pixel(x, 102));
    assert_eq!(pixels, [0x0000ff, 0x0000ff, 0xff0000, 0xff0000, 0xff0000]);
    let middle = game.pixel(102, 100);
    assert!(middle & 0xff > 0x70 && middle >> 16 > 0x70, "{middle:06x}");
}

const MENU: &str = "rmenu \"ＡＡ\",save,\"ＢＢ\",load,\"ＣＣ\",lookback,\"ＤＤ\",reset,\"ＥＥ\",skip\n\
                    savename \"Ｓ\",\"Ｌ\",\"Ｎ\"\nsavenumber 3\nmenusetwindow 20,20,0,0,0,0,#202020";

impl Game {
    fn right_click(&mut self) -> Waiting {
        self.engine.input(Input::RightClick);
        self.after(0)
    }

    /// Clicks the button with this number.
    fn press(&mut self, number: i32) -> Waiting {
        let Waiting::Button(buttons) = self.engine.waiting() else {
            panic!("no buttons");
        };
        let area = buttons.iter().find(|(n, _)| *n == number).unwrap().1;
        self.click_at(area.x + area.w / 2, area.y + area.h / 2)
    }

    fn button_count(&self) -> usize {
        match self.engine.waiting() {
            Waiting::Button(buttons) => buttons.len(),
            _ => 0,
        }
    }
}

#[test]
fn the_menu_covers_the_text_and_goes_away() {
    let body = "*start\nbg #ff0000,1\nあ@い\\\nmov %0,1\nclick";
    let mut game = Game::new(MENU, body);
    let before = game.engine.screen().pixels().to_vec();
    game.right_click();
    assert_eq!(game.button_count(), 5);
    // The colour of the menu window darkens the picture.
    assert_eq!(game.pixel(5, 5), 0x200000);
    // Beside the items nothing happens.
    game.click_at(5, 5);
    assert_eq!(game.button_count(), 5);
    assert_eq!(game.right_click(), Waiting::Click);
    assert!(game.engine.screen().pixels() == before);
    game.click();
    assert_eq!((game.click(), game.int(0)), (Waiting::Click, 1));
}

#[test]
fn the_menu_saves_and_loads() {
    let body = "*start\nmov %1,5\nあ\\\nmov %1,6\nい\\\nmov %1,7\nclick";
    let mut game = Game::new(MENU, body);
    game.right_click();
    game.press(1);
    assert_eq!(game.button_count(), 3);
    game.press(2);
    // No goes back to the slots.
    game.press(2);
    assert_eq!(game.button_count(), 3);
    game.press(2);
    assert_eq!(game.press(1), Waiting::Click);
    assert!(game.engine.saved_at(2).is_some());
    game.click();
    assert_eq!(game.int(1), 6);
    game.right_click();
    game.press(2);
    // An empty slot does nothing.
    game.press(1);
    assert_eq!(game.button_count(), 3);
    game.press(2);
    assert_eq!((game.press(1), game.int(1)), (Waiting::Click, 5));
    game.click();
    assert_eq!(game.int(1), 6);
}

#[test]
fn the_menu_resets_and_skips() {
    let body = "*start\ninc %1:inc %4000\nあ\\い\\\nmov %1,9\nclick";
    let mut game = Game::new(MENU, body);
    game.right_click();
    game.press(4);
    game.press(1);
    assert_eq!((game.int(1), game.int(4000)), (1, 2));
    game.right_click();
    assert_eq!((game.press(5), game.int(1)), (Waiting::Click, 9));
}

#[test]
fn old_pages_can_be_read_again() {
    let body =
        "*start\nsetwindow 0,0,20,10,20,20,0,0,0,0,0,#ffffff,0,0,639,479\nあ\\い\\う\\\nclick";
    let mut game = Game::new(MENU, body);
    game.click();
    game.click();
    let now = game.engine.screen().pixels().to_vec();
    game.engine.input(Input::WheelUp);
    game.after(0);
    // Up and down.
    assert_eq!(game.button_count(), 2);
    game.press(1);
    // This is the first page.
    assert_eq!(game.button_count(), 1);
    assert!(game.engine.screen().pixels() != now);
    game.engine.input(Input::WheelDown);
    game.engine.input(Input::WheelDown);
    assert_eq!(game.after(0), Waiting::Click);
    assert!(game.engine.screen().pixels() == now);
}

#[test]
fn a_script_can_open_the_menu_and_ask() {
    let body = "*start\nsystemcall load\nmov %0,1\nyesnobox %1,\"？\",\"\"\n\
                okcancelbox %2,\"？\",\"\"\nmesbox \"！\",\"\"\nclick";
    let mut game = Game::new(MENU, body);
    assert_eq!((game.button_count(), game.int(0)), (3, 0));
    game.right_click();
    assert_eq!((game.button_count(), game.int(0)), (2, 1));
    game.press(1);
    game.press(2);
    assert_eq!((game.int(1), game.int(2), game.button_count()), (1, 0, 1));
    assert_eq!(game.press(1), Waiting::Click);
}

#[test]
fn pages_turn_by_themselves() {
    let body = "*start\nあ\\\ninc %0\nい\\\ninc %0\nう\\\ninc %0\nclick";
    let mut game = Game::new("automode_time 500", body);
    assert_eq!((game.after(5000), game.int(0)), (Waiting::Click, 0));
    game.engine.input(Input::Press(Key::A));
    assert_eq!((game.after(499), game.int(0)), (Waiting::Click, 0));
    game.after(1);
    assert_eq!(game.int(0), 1);
    // The first click only ends this mode.
    game.click();
    assert_eq!((game.after(5000), game.int(0)), (Waiting::Click, 1));
    game.click();
    assert_eq!(game.int(0), 2);
}

#[test]
fn clicks_and_choices_make_sounds() {
    let define = "clickvoice \"c.wav\",\"p.wav\"\nselectvoice \"o.wav\",\"h.wav\",\"s.wav\"";
    let mut game = Game::new(define, "*start\nあ@い\\\nselnum %0,\"う\",\"え\"\nclick");
    game.click();
    game.click();
    game.press(1);
    let sounds = game
        .engine
        .take_requests()
        .into_iter()
        .filter_map(|r| match r {
            Request::Sound { args, .. } => match args.first() {
                Some(nscript_script::ArgValue::Str(s)) => Some(s.value.clone()),
                _ => None,
            },
            _ => None,
        });
    let files: Vec<_> = sounds.collect();
    assert_eq!(
        files,
        [&b"c.wav"[..], b"p.wav", b"o.wav", b"h.wav", b"s.wav"]
    );
}

#[test]
fn a_text_routine_can_end_without_a_command() {
    let body = "*text\nclick:texec:inc %0\nreturn\n*start\nあ@い@う\\\nmov %1,1\nclick";
    let mut game = Game::new("textgosub *text", body);
    game.click();
    game.click();
    assert_eq!((game.int(0), game.int(1)), (2, 0));
    game.click();
    assert_eq!((game.int(0), game.int(1)), (3, 1));
}

/// What follows was compared with the pictures of NScripter 3.07.
fn window_after(mode: i32, commands: &str) -> bool {
    let window = WINDOW.replace("#ffffff", "#999999");
    let body =
        format!("*start\nerasetextwindow {mode}\n{window}\nbg white,1\nあ\n{commands}\nclick");
    let mut game = Game::new("", &body);
    // Each effect takes a frame.
    while game.engine.waiting() == Waiting::Time {
        game.after(16);
    }
    game.pixel(300, 100) != 0xffffff
}

#[test]
fn printing_nothing_new_keeps_the_text_window() {
    for mode in 0..3 {
        assert!(window_after(mode, "print 1"), "{mode}");
        let new = "lsp 1,\">10,10,#ff0000\",500,400\nprint 1";
        assert_eq!(window_after(mode, new), mode == 0, "{mode}");
    }
}

#[test]
fn portraits_can_leave_the_text_window() {
    for (mode, stays) in [(0, true), (1, false), (2, true)] {
        let new = "ld c,\">10,10,#ff0000\",1\ncl a,1";
        assert_eq!(window_after(mode, new), stays, "{mode}");
        assert_eq!(window_after(mode, "bg white,1"), mode == 0, "{mode}");
    }
}

#[test]
fn shadows_fall_to_the_right_and_numbers_have_none() {
    let body = "*start\nbg #808080,1\nlsp 1,\":s/10,10,0;#ffffffあ\",100,100\n\
                prnum 1,5,200,200,10,10,#ffffff\nprint 1\nclick";
    let game = Game::new("", body);
    let rows = |x: u32, y: u32, color| {
        let row = |y: &u32| (x..x + 40).any(|x| game.pixel(x, *y) == color);
        (y..y + 20).filter(row).collect::<Vec<_>>()
    };
    assert_eq!(rows(100, 100, 0), rows(100, 100, 0xffffff));
    assert_eq!(rows(200, 200, 0), []);
}
