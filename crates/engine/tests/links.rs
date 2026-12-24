// SPDX-License-Identifier: GPL-2.0-or-later

//! Text buttons, CSV files, the menu bar of a script, and other commands that only NScripter
//! and ONScripter-EN have.

#[path = "../../text/tests/font/mod.rs"]
mod font;

use std::{cell::RefCell, io, rc::Rc};

use nscript_engine::{
    Assets, Engine, Input, Key, MemoryStorage, Request, SaveTime, Storage, Waiting,
};
use nscript_render::Rect;
use nscript_script::{Dialect, Encoding, Env};
use nscript_vm::Vm;

struct NoFiles;

impl Assets for NoFiles {
    fn read(&mut self, _: &[u8]) -> Option<Vec<u8>> {
        None
    }
}

/// Files that the test can look at while the game runs.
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
    files: Shared,
    now: u64,
}

impl Game {
    fn new(definitions: &str, body: &str) -> Self {
        Self::with_files(definitions, body, Shared::default())
    }

    fn with_files(definitions: &str, body: &str, files: Shared) -> Self {
        let script = format!(
            "*define\neffectblank 0\ndefaultspeed 0,0,0\n{definitions}\ngame\n*start\n{body}\nend\n"
        );
        let dialect = Dialect::onscripter(Encoding::Utf8);
        let vm = Vm::new(script.into_bytes(), dialect, 1).unwrap();
        let mut engine = Engine::new(vm, Box::new(NoFiles), font::font());
        engine.set_storage(Box::new(files.clone()));
        let mut game = Self {
            engine,
            files,
            now: 1000,
        };
        game.run();
        game
    }

    fn run(&mut self) -> Waiting {
        self.engine.update(self.now).unwrap();
        self.engine.waiting()
    }

    fn input(&mut self, input: Input) -> Waiting {
        self.engine.input(input);
        self.run()
    }

    fn click(&mut self, x: i32, y: i32) -> Waiting {
        self.input(Input::Move { x, y });
        self.input(Input::Click)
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

    fn assert_all_known(&self) {
        let ignored: Vec<_> = self.engine.ignored_commands().collect();
        assert!(ignored.is_empty(), "{ignored:?}");
    }
}

/// Ten columns of 10x10 characters at the top left, on black.
const WINDOW: &str = "erasetextwindow 0\nsetwindow 0,0,10,4,10,10,0,2,0,0,0,#000000,0,0,639,279";
/// Shows what a click on the links of each text gives in %0, and goes on for 0.
const LINKS: &str = "textgosub *text\nlinkcolor #ff0000,#00ff00";
const ROUTINE: &str = "end\n*text\ntextbtnwait %0\nif %0>0 goto *text\ntexec\nreturn";

#[test]
fn links_are_buttons() {
    let body = format!("{WINDOW}\nあ<い>う<7えお><か>@\n{ROUTINE}");
    let mut game = Game::new(LINKS, &body);
    let buttons = |numbers: &[(i32, i32, i32)]| {
        let rects = numbers.iter();
        Waiting::Button(
            rects
                .map(|&(n, x, w)| (n, Rect::new(x, 0, w, 10)))
                .collect(),
        )
    };
    // The newest is first. A number counts on from the one before.
    assert_eq!(
        game.run(),
        buttons(&[(8, 50, 10), (7, 30, 20), (1, 10, 10)])
    );
    assert_eq!(game.pixel(5, 5), 0xffffff);
    assert_eq!(game.pixel(15, 5), 0xff0000);
    assert_eq!(game.pixel(25, 5), 0xffffff);

    game.input(Input::Move { x: 45, y: 5 });
    assert_eq!([35, 45].map(|x| game.pixel(x, 5)), [0x00ff00; 2]);
    assert_eq!(game.pixel(15, 5), 0xff0000);
    game.input(Input::Click);
    assert_eq!(game.int(0), 7);
    // Beside the links the text goes on, and the links go with the page.
    game.click(300, 300);
    assert_eq!(game.int(0), 0);
    game.assert_all_known();
}

#[test]
fn a_link_on_two_lines() {
    let body = format!("{WINDOW}\nああああああああ<いいいい>@\n{ROUTINE}");
    let mut game = Game::new(LINKS, &body);
    let Waiting::Button(mut buttons) = game.run() else {
        panic!("no links");
    };
    buttons.reverse();
    let areas = [Rect::new(80, 0, 20, 10), Rect::new(0, 12, 20, 10)];
    assert_eq!(buttons, areas.map(|area| (1, area)));
    // Both parts light up.
    game.input(Input::Move { x: 5, y: 17 });
    assert_eq!(game.pixel(85, 5), 0x00ff00);
    assert_eq!(game.pixel(5, 17), 0x00ff00);
}

#[test]
fn a_pressed_link_keeps_its_colour() {
    let body = format!(
        "{WINDOW}\n<あ>@\nend\n*text\nbtndef clear\ntextbtnwait %0\nclick\nerasetextbtn\nclick"
    );
    let mut game = Game::new(LINKS, &body);
    game.click(5, 5);
    assert_eq!(game.pixel(5, 5), 0x00ff00);
    game.input(Input::Click);
    assert_eq!(game.pixel(5, 5), 0xff0000);
}

#[test]
fn commands_about_links() {
    let body = format!(
        "{WINDOW}\nあ<いう>{{$5,え、お}}か<き>@\nend\n*text\nbtndef clear\n\
         gettextbtnstr $0,20:gettextbtnstr $1,21:gettextbtn $2,22\n\
         textexbtn 21,\"P3\"\nexbtn_d \"C3\"\n\
         textbtnoff\nbtntime 100\nbtnwait2 %1\nbtntime 0\n*loop\ntextbtnwait %0\ngoto *loop"
    );
    let definitions = format!("{LINKS}\ntextbtnstart 20\nbtnnowindowerase");
    let mut game = Game::new(&definitions, &body);
    assert_eq!([0, 1, 2].map(|n| game.str(n)), ["いう", "き", ""]);
    assert_eq!(game.str(5), "え、お");
    // The first wait has no buttons, only a time.
    assert_eq!(game.run(), Waiting::Button(Vec::new()));
    game.now += 100;
    assert!(matches!(game.run(), Waiting::Button(list) if list.len() == 2));
    assert_eq!(game.int(1), -2);
    game.assert_all_known();
}

#[test]
fn a_control_string_for_a_link() {
    let body = format!(
        "lsph 3,\":s/10,10,0;#0000ffあ\",300,300\n{WINDOW}\n<あ>い@\nend\n*text\n\
         btndef clear\nexbtn_d \"C3\"\ntextexbtn 1,\"P3\"\ntextbtnwait %0"
    );
    let mut game = Game::new(LINKS, &body);
    let sprite = |game: &Game| game.pixel(305, 305) == 0x0000ff;
    assert!(!sprite(&game));
    game.input(Input::Move { x: 5, y: 5 });
    assert!(sprite(&game));
    game.input(Input::Move { x: 15, y: 5 });
    assert!(!sprite(&game));
}

#[test]
fn old_pages_have_no_links() {
    let body = format!("{WINDOW}\n<あ>\\\nい@\nend");
    let mut game = Game::new("linkcolor #ff0000,#00ff00\nlookbackcolor #0000ff", &body);
    assert_eq!(game.pixel(5, 5), 0xff0000);
    game.input(Input::Click);
    game.input(Input::WheelUp);
    assert!(game.engine.menu_is_open());
    assert_eq!(game.pixel(5, 5), 0x0000ff);
}

#[test]
fn the_window_stays_for_buttons() {
    for (setting, color) in [("", 0), ("btnnowindowerase", 0xffffff)] {
        let window = WINDOW.replace("erasetextwindow 0\n", "");
        let game = Game::new(setting, &format!("{window}\nあ\nbtnwait %0"));
        assert_eq!(game.pixel(5, 5), color, "{setting}");
    }
}

#[test]
fn csv_files() {
    let body = "csvopen \"a.csv\",\"w\"\nmov $0,\"い,\"\ncsvwrite \"あ\",$0,-12\n\
        csvwrite 3,\"\",\"x\"\ncsvclose\n\
        csvopen \"a.csv\",\"r\"\ncsvread $1,$2,%1\ncsveof %2\ncsvread %3,$3,$4\ncsveof %4\n\
        csvread %1,$1\ncsvclose\ncsveof %5\nclick";
    let mut game = Game::new("", body);
    let data = game.files.read(b"a.csv").unwrap();
    assert_eq!(String::from_utf8(data).unwrap(), "あ,\"い,\",-12\r\n3,,x");
    // Behind the end everything is empty.
    assert_eq!([1, 2, 3, 4].map(|n| game.str(n)), ["", "い,", "", "x"]);
    assert_eq!([1, 2, 3, 4, 5].map(|n| game.int(n)), [0, 0, 3, 1, 0]);
    game.assert_all_known();
}

#[test]
fn hidden_and_foreign_csv_files() {
    let mut files = Shared::default();
    files
        .write(b"b.csv", b"\xef\xbb\xbf1x,\"a\"\"b\"\n\n")
        .unwrap();
    let body = "csvopen \"b.csv\",\"r\"\ncsvread %1,$1,$2\ncsveof %2\ncsvread $3\ncsveof %3\n\
        csvopen \"c.csv\",\"wc\"\ncsvwrite \"abc\"\n\
        csvopen \"c.csv\",\"rc\"\ncsvread $4\n\
        csvopen \"0.txt\",\"w\"\ncsvwrite 1\ncsvclose\nclick";
    let mut game = Game::with_files("", body, files);
    assert_eq!((game.int(1), game.str(1)), (1, "a\"b".into()));
    // An empty last line counts as a value.
    assert_eq!([game.int(2), game.int(3)], [0, 1]);
    assert_ne!(game.files.read(b"c.csv").unwrap(), b"abc");
    assert_eq!(game.str(4), "abc");
    assert_eq!(game.files.read(b"0.txt"), None);
}

#[test]
fn the_menu_bar_of_a_script() {
    let definitions = "resetmenu\ninsertmenu \"end\",END\ninsertmenu \"text\",SUB\n\
        insertmenu \"font\",FONT,1\ninsertmenu \"screen\",SUB,1\ninsertmenu \"full\",FULL,2\n\
        insertmenu \"cd\",CDON";
    let mut game = Game::new(definitions, &format!("{WINDOW}\nあ@\nい@"));
    let numbers = |waiting| match waiting {
        Waiting::Button(list) => list
            .into_iter()
            .map(|(n, area)| (n, area.x, area.y))
            .collect(),
        _ => Vec::new(),
    };
    let press = |game: &mut Game, number| {
        let list = numbers(game.run());
        let &(_, x, y) = list.iter().find(|(n, ..)| *n == number).unwrap();
        numbers(game.click(x + 2, y + 2))
    };
    let shown = |list: Vec<(i32, i32, i32)>| list.iter().map(|b| b.0).collect::<Vec<_>>();
    // The first item is for CD audio, which there is none of.
    assert_eq!(shown(numbers(game.input(Input::Press(Key::F(10))))), [3, 2]);
    assert_eq!(shown(press(&mut game, 2)), [1]);
    assert_eq!(shown(numbers(game.input(Input::RightClick))), [3, 2]);
    press(&mut game, 2);
    assert_eq!(shown(press(&mut game, 1)), [1]);
    press(&mut game, 1);
    assert!(
        game.engine
            .take_requests()
            .contains(&Request::Fullscreen(true))
    );
    assert_eq!(game.run(), Waiting::Click);
    assert!(!game.engine.menu_is_open());
    game.assert_all_known();
}

#[test]
fn a_font_for_sprites() {
    let body = format!(
        "{WINDOW}\nspfont \"font\",20,30,0,0,0,0\nlsp 0,\":s;#ffffffああ\",0,0\nspfont clear\n\
         lsp 1,\":s;#ffffffああ\",0,0\ngetspsize 0,%0,%1\ngetspsize 1,%2,%3\nclick"
    );
    let game = Game::new("", &body);
    let sizes = [0, 1, 2, 3].map(|n| game.int(n));
    assert!(
        sizes[0] > sizes[2] + 15 && sizes[1] > sizes[3] + 15,
        "{sizes:?}"
    );
    game.assert_all_known();
}

#[test]
fn clicks_do_not_end_effects() {
    for (setting, waits) in [("effectskip 0", true), ("", false)] {
        let mut game = Game::new("", &format!("{setting}\nbg #ff0000,10,1000\nclick"));
        assert_eq!(game.run(), Waiting::Time);
        game.input(Input::Click);
        assert_eq!(game.run() == Waiting::Time, waits, "{setting}");
    }
}

#[test]
fn labels_and_lines() {
    let body = format!(
        "labelexist %0,*sub\nlabelexist %1,*none\n\
         for %9=0 to 3:tablegosub %9,*sub,*sub2:inc %3:next\n\
         {WINDOW}\nああ\ngetnextline %4,%5\ngetcursorpos %6,%7\nclick\nend\n\
         *sub\nadd %2,1\nreturn\n*sub2\nadd %2,10\nreturn"
    );
    let game = Game::new("", &body);
    assert_eq!([0, 1, 2, 3].map(|n| game.int(n)), [1, 0, 11, 4]);
    assert_eq!([game.int(4), game.int(5) - game.int(7)], [0, 12]);
    game.assert_all_known();
}
