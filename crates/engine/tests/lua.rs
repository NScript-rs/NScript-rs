// SPDX-License-Identifier: GPL-2.0-or-later

//! Games with Lua scripts.

#[path = "../../text/tests/font/mod.rs"]
mod font;

use std::collections::HashMap;

use nscript_engine::{Assets, Engine, Input, Key, MemoryStorage, Request, Waiting};
use nscript_script::{Dialect, Encoding, Env};
use nscript_vm::Vm;

struct Files(HashMap<&'static str, String>);

impl Assets for Files {
    fn read(&mut self, name: &[u8]) -> Option<Vec<u8>> {
        let name = std::str::from_utf8(name).ok()?;
        Some(self.0.get(name)?.clone().into_bytes())
    }
}

struct Game {
    engine: Engine,
    now: u64,
}

impl Game {
    fn new(definitions: &str, body: &str, lua: &str) -> Self {
        let mut game = Self::unchecked(definitions, body, lua);
        game.after(0);
        game
    }

    fn unchecked(definitions: &str, body: &str, lua: &str) -> Self {
        let script = format!(
            "*define\neffectblank 0\ndefaultspeed 0,0,0\n{definitions}\ngame\n*start\n{body}\nend\n"
        );
        let vm = Vm::new(script.into_bytes(), Dialect::onscripter(Encoding::Utf8), 1);
        let files = Files(HashMap::from([
            ("system.lua", lua.to_owned()),
            ("lib.lua", "library = 'loaded'".to_owned()),
        ]));
        let mut engine = Engine::new(vm.unwrap(), Box::new(files), font::font());
        engine.set_storage(Box::new(MemoryStorage::default()));
        Self { engine, now: 1000 }
    }

    fn after(&mut self, milliseconds: u64) -> Waiting {
        self.now += milliseconds;
        self.engine.update(self.now).unwrap();
        assert_eq!(self.engine.ignored_commands().count(), 0);
        self.engine.waiting()
    }

    fn input(&mut self, input: Input) {
        self.engine.input(input);
        self.after(0);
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

#[test]
fn a_command_reads_its_arguments() {
    let lua = "NL_dofile('lib.lua')
        function NSCOM_take()
            local n = NSPopInt() NSPopComma()
            local s = NSPopStr() NSPopComma()
            local target = NSPopIntRef() NSPopComma()
            local word = NSPopID() NSPopComma()
            local label = NSPopLabel()
            NSSetIntValue(target, n * 2)
            NSSetStrValue(1, s .. word .. label .. tostring(NSCheckComma()) .. library)
        end";
    let body = "mov %3,20\ntake %3+1,\"a,b\"+\"c\",%5,RED,*Here:inc %6\nclick";
    let game = Game::new("luasub take", body, lua);
    assert_eq!((game.int(5), game.int(6)), (42, 1));
    assert_eq!(game.str(1), "a,bcredherefalseloaded");
}

#[test]
fn a_missing_argument_is_an_error_of_the_command() {
    let lua = "function NSCOM_take() NSPopInt() NSPopInt() end";
    let mut game = Game::unchecked("luasub take", "take 1,2\ninc %6\nclick", lua);
    let error = game.engine.update(1000).unwrap_err().to_string();
    assert!(error.contains("NSPopInt"), "{error}");
    game.after(0);
    assert_eq!(game.int(6), 1);
}

#[test]
fn a_lua_command_takes_the_place_of_a_built_in_one() {
    let lua = "function NSCOM_bg() NSPopID() NSSetIntValue(1, 7) end";
    let body = "bg white,1\nmov %2,1\n_bg #00ff00,1\nclick";
    let game = Game::new("luasub bg", body, lua);
    assert_eq!((game.int(1), game.int(2)), (7, 1));
    assert_eq!(game.pixel(9, 9), 0x00ff00);
}

#[test]
fn effects_and_waits_inside_a_function() {
    let lua = "function NSCOM_show()
            NSExec('bg #ff0000,10,1000')
            NSSetIntValue(1, 1)
            NSSleep(500)
            NSSetIntValue(1, 2)
            NSClick()
            NSSetIntValue(1, 3)
        end";
    let mut game = Game::new("luasub show", "show\nmov %2,1\nclick", lua);
    assert_eq!((game.int(1), game.after(500)), (0, Waiting::Time));
    let half = game.pixel(5, 5) >> 16;
    assert!((100..150).contains(&half), "{half}");
    game.after(500);
    assert_eq!((game.pixel(5, 5), game.int(1)), (0xff0000, 1));
    game.after(499);
    assert_eq!(game.int(1), 1);
    assert_eq!((game.after(1), game.int(1)), (Waiting::Click, 2));
    game.input(Input::Click);
    assert_eq!((game.int(1), game.int(2)), (3, 1));
}

#[test]
fn jumps_happen_after_the_function() {
    let lua = "function NSCOM_away() NSGoto('*there') NSSetIntValue(1, 5) end
        function NSCOM_visit() NSGosub('*sub') end
        function NSCOM_back() NSReturn() end";
    let body = "visit:inc %3\naway\nmov %2,1\nclick\n*sub\ninc %4\nback\nmov %2,1\n*there\nmov %5,%1\nclick";
    let game = Game::new("luasub away\nluasub visit\nluasub back", body, lua);
    let numbers = [1, 2, 3, 4, 5].map(|n| game.int(n));
    assert_eq!(numbers, [5, 0, 1, 1, 5]);
}

#[test]
fn a_lua_command_inside_another() {
    let lua = "function NSCOM_outer() NSExec('inner 4') NSSetIntValue(2, NSGetIntValue(1) + 1) end
        function NSCOM_inner() NSSetIntValue(1, NSPopInt()) end";
    let game = Game::new("luasub outer\nluasub inner", "outer\nclick", lua);
    assert_eq!((game.int(1), game.int(2)), (4, 5));
}

#[test]
fn commands_that_jump_are_errors_in_exec() {
    for command in ["goto *there", "gosub *there", "return", "next"] {
        let lua = format!("function NSCOM_f() NSExec('{command}') NSSetIntValue(1, 1) end");
        let mut game = Game::unchecked("luasub f", "f\nmov %2,1\nclick\n*there\nclick", &lua);
        assert!(game.engine.update(1000).is_err(), "{command}");
        game.after(0);
        assert_eq!((game.int(1), game.int(2)), (1, 1), "{command}");
    }
}

#[test]
fn animation_goes_on_while_the_game_waits() {
    let lua = "function NSCOM_go() NSLuaAnimationInterval(20) NSLuaAnimationMode(true) end
        function NSCOM_stop() NSLuaAnimationMode(false) end
        function NSCALL_animation()
            NSSetIntValue(1, NSGetIntValue(1) + 1)
            NSExec('amsp 1,' .. 10 * NSGetIntValue(1) .. ',0')
            return true
        end";
    let body = "lsp 1,\":c;>10,10,#ff0000\",0,0\nprint 1\ngo\nclick\nstop\nclick";
    let mut game = Game::new("luacall animation\nluasub go\nluasub stop", body, lua);
    assert_eq!((game.int(1), game.engine.next_change()), (0, Some(1020)));
    for n in 1..4 {
        assert_eq!(game.after(20), Waiting::Click);
        assert_eq!(game.int(1), n);
        assert_eq!(game.pixel(10 * n as u32 + 5, 5), 0xff0000);
        assert_eq!(game.pixel(5, 5), 0);
    }
    game.input(Input::Click);
    game.after(100);
    assert_eq!((game.int(1), game.engine.next_change()), (3, None));
}

#[test]
fn an_animation_that_prints_does_not_lose_clicks() {
    let lua = "function NSCOM_go() NSLuaAnimationMode(true) end
        function NSCALL_animation() NSExec('print 1') end";
    let mut game = Game::new(
        "effectblank 10\nluacall animation\nluasub go",
        "go\nclick\nmov %1,1\nclick",
        lua,
    );
    game.after(20);
    game.input(Input::Click);
    assert_eq!(game.int(1), 1);
}

#[test]
fn text_goes_to_lua() {
    let lua = "function NSCALL_tag(tag) NSSetStrValue(1, NSGetStrValue(1) .. '<' .. tag .. '>') end
        function NSCALL_text(text) NSSetStrValue(1, NSGetStrValue(1) .. text) NSGosub('*wait') end";
    let body = "mov %3,5\n[name]あ%3い\\\nうえ\\\nclick\n*wait\nclick\nreturn";
    let mut game = Game::new("luacall tag\nluacall text", body, lua);
    assert_eq!(game.str(1), "<name>あ５い\\");
    game.input(Input::Click);
    assert_eq!(game.str(1), "<name>あ５い\\<>うえ\\");
}

#[test]
fn text_as_written() {
    let lua = "function NSCALL_text0(text) NSSetStrValue(1, text) end";
    let game = Game::new("luacall text0", "あ%3い\\\nclick", lua);
    assert_eq!(game.str(1), "あ%3い\\");
}

#[test]
fn saves_and_loads_are_announced() {
    let lua = "function NSCALL_savepoint() current = NSGetIntValue(1) end
        function NSCALL_save(n) saved = n * 100 + current end
        function NSCALL_load(n) NSSetIntValue(3, saved) NSSetIntValue(4, n) end
        function NSCALL_reset() resets = (resets or 0) + 1 NSSetIntValue(5, resets) end";
    let definitions = "luacall savepoint\nluacall save\nluacall load\nluacall reset";
    let body = "mov %1,7\nあ\\\nmov %1,8\nsavegame 2\nif %3=0 loadgame 2\nclick";
    let mut game = Game::new(definitions, body, lua);
    assert_eq!(game.int(5), 1);
    game.input(Input::Click);
    assert_eq!((game.int(3), game.int(4)), (208, 2));
}

#[test]
fn lua_decides_whether_the_game_closes() {
    let lua = "asked = 0
        function NSCALL_close() asked = asked + 1 return asked == 2 end
        function NSCALL_end() NSSetIntValue(1, 1) end";
    let mut game = Game::new("luacall close\nluacall end", "click", lua);
    assert!(!game.engine.close());
    assert_eq!(game.after(0), Waiting::Click);
    assert!(!game.engine.close());
    assert_eq!((game.after(0), game.int(1)), (Waiting::Ended, 1));
    assert!(Game::new("", "click", lua).engine.close());
}

#[test]
fn questions_to_the_player() {
    let lua = "function NSCOM_ask() if NSYesNoBox('q', 't') then NSSetIntValue(1, 1) end NSSetIntValue(2, 1) end";
    for (button, expected) in [(1, 1), (2, 0)] {
        let mut game = Game::new("luasub ask", "ask\nclick", lua);
        let Waiting::Button(buttons) = game.engine.waiting() else {
            panic!("{:?}", game.engine.waiting());
        };
        let area = buttons.iter().find(|(n, _)| *n == button).unwrap().1;
        game.input(Input::Move {
            x: area.x + 3,
            y: area.y + 3,
        });
        game.input(Input::Click);
        assert_eq!((game.int(1), game.int(2)), (expected, 1));
    }
}

#[test]
fn a_loop_that_asks_for_input() {
    let lua = "function NSCOM_loop()
            while true do
                if NSDoEvents() then return end
                NSSleep(1)
                local x, y = NSGetMouse()
                NSSetIntValue(1, x)
                local l, r, w = NSGetClick()
                NSSetIntValue(2, NSGetIntValue(2) + w)
                if l then return end
                if NSGetKey('UP') then NSSetIntValue(3, NSGetIntValue(3) + 1) end
            end
        end";
    let mut game = Game::new("luasub loop", "loop\nmov %4,1\nclick", lua);
    let turn = |game: &mut Game| (0..3).for_each(|_| _ = game.after(1));
    turn(&mut game);
    assert_eq!(game.int(1), -1);
    game.input(Input::Move { x: 33, y: 4 });
    game.input(Input::WheelUp);
    game.input(Input::Press(Key::Up));
    turn(&mut game);
    assert_eq!((game.int(1), game.int(2)), (33, 1));
    assert!(game.int(3) > 0);
    game.input(Input::Release(Key::Up));
    turn(&mut game);
    let presses = game.int(3);
    turn(&mut game);
    assert_eq!((game.int(3), game.int(4)), (presses, 0));
    game.input(Input::Click);
    turn(&mut game);
    assert_eq!(game.int(4), 1);
}

#[test]
fn a_loop_that_only_looks_at_the_clock() {
    let lua = "function NSCOM_hold() local t = NSTimer() while NSTimer() < t + 5 do end end";
    let mut game = Game::new("luasub hold", "hold\nmov %1,1\nclick", lua);
    for _ in 0..8 {
        game.after(1);
    }
    assert_eq!(game.int(1), 1);
}

#[test]
#[cfg(not(target_family = "wasm"))] // There it gets an error after ten seconds.
fn a_script_that_hangs_does_not_block_the_window() {
    let mut game = Game::new(
        "luasub hang",
        "hang\nclick",
        "function NSCOM_hang() while true do end end",
    );
    assert_eq!(game.after(1), Waiting::Time);
    assert!(game.engine.close());
}

#[test]
fn sprites() {
    let lua = "function NSCOM_f()
            NSSpLoad(1, ':c/2,0,3;>40,10,#ff0000#00ff00')
            local x = NSSpGetPos(1)
            NSSetIntValue(1, x)
            NSSpMove(1, 10, 20, 255) NSSpCell(1, 1) NSUpdate()
            local w, h, c = NSSpGetInfo(1)
            NSSetIntValue(2, w * 10000 + h * 100 + c)
            NSSp2Load(2, ':c;>10,10,#0000ff')
            NSSp2Move(2, 100, 100, 200, 300, 0, 255, 1)
            local cx, cy, xs, ys, rot, alpha, ope = NSSp2GetPos(2)
            NSSetStrValue(1, table.concat({cx, cy, xs, ys, rot, alpha, ope}, ' '))
            NSUpdate()
        end";
    let game = Game::new("luasub f", "f\nclick", lua);
    assert_eq!((game.int(1), game.int(2)), (641, 201002));
    assert_eq!(game.pixel(15, 25), 0x00ff00);
    assert_eq!(game.str(1), "100 100 200 300 0 255 1");
    assert_eq!((game.pixel(92, 113), game.pixel(88, 100)), (0x0000ff, 0));
}

#[test]
fn drawing_directly() {
    let lua = "function NSCOM_f()
            NSDClear()
            NSDFill(0, 0, 10, 10, 255, 0, 0)
            NSDLoad(1, '*20,20,0,255,0,255')
            NSDBlt(1, 50, 0, 5, 5, 0, 0)
            NSDSp(1, 0, 5, 10, 10, 0, 0, 128)
            NSDSpAdd(1, 5, 0, 5, 5, 0, 0, 255)
            NSDSp2(1, 200, 100, 0, 0, 10, 10, 2.0, 1.0, 0, 255)
            NSDPresent()
            local w, h = NSDGetSize(1)
            NSSetIntValue(1, w * 100 + h)
            local font = NSDDLL('deffont.dll', 'Font')
            NSDCall(2, '*200,30', font, '12,24,%#0000FFあ')
            NSDSetSprite(7, 2)
        end
        function NSCOM_g()
            NSDOffMode(true) NSDFill(0, 0, 640, 480, 0, 0, 255) NSSetIntValue(2, 1)
            NSDTransition(10, 100) NSDOffMode(false)
        end";
    let body = "f\nclick\nmsp 7,300,300:amsp 7,300,300:print 1\nclick\ng\nclick";
    let mut game = Game::new("luasub f\nluasub g", body, lua);
    assert_eq!((game.pixel(2, 2), game.pixel(52, 2)), (0xff0000, 0x00ff00));
    assert_eq!((game.pixel(2, 7), game.pixel(7, 2)), (0x7f8000, 0xffff00));
    // The original draws the column and the row at the centre twice.
    assert_eq!((game.pixel(188, 100), game.pixel(187, 100)), (0x00ff00, 0));
    assert_eq!((game.pixel(200, 94), game.pixel(200, 93)), (0x00ff00, 0));
    assert_eq!(game.int(1), 2020);
    game.input(Input::Click);
    let blue = |game: &Game| {
        let pixels = game.engine.screen().pixels().iter();
        pixels.filter(|&&p| p & 0xffffff == 0x0000ff).count()
    };
    assert!((1..900).contains(&blue(&game)), "{}", blue(&game));
    game.input(Input::Click);
    game.after(50);
    assert!((100..150).contains(&(game.pixel(600, 9) & 0xff)));
    game.after(50);
    assert_eq!(game.pixel(600, 9), 0x0000ff);
}

#[test]
fn sounds() {
    let lua = "function NSCOM_f()
            NSOggLoad(3, 'a.ogg') NSOggPlay(3, false) NSOggVolume(3, -5000)
            while NSOggIsPlaying(3) do NSSleep(1) end
            NSSetIntValue(1, 1)
        end";
    let mut game = Game::new("luasub f", "f\nclick", lua);
    let requests = game.engine.take_requests();
    let names: Vec<_> = requests
        .iter()
        .filter_map(|request| match request {
            Request::Sound { command, .. } => Some(*command),
            _ => None,
        })
        .collect();
    assert_eq!(names, ["dwaveload", "dwaveplay", "chvol"]);
    game.after(5);
    assert_eq!(game.int(1), 0);
    game.engine.sound_ended(3);
    game.after(5);
    assert_eq!(game.int(1), 1);
}

#[test]
fn a_reset_from_lua() {
    let lua =
        "function NSCOM_f() NSSystemCall('reset') NSSetIntValue(300, NSGetIntValue(300) + 1) end";
    let mut game = Game::new(
        "globalon\nluasub f",
        "inc %301\nclick\nf\nmov %2,1\nclick",
        lua,
    );
    game.input(Input::Click);
    assert_eq!([300, 301, 2].map(|n| game.int(n)), [1, 2, 0]);
    assert_eq!(game.engine.waiting(), Waiting::Click);
}
