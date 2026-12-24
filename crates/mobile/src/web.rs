// SPDX-License-Identifier: GPL-2.0-or-later

//! The functions for the web page. `apps/web/js/worker.js` calls them and has the ones that are
//! called here. Text goes through one piece of memory: the page asks for room with
//! [`nscript_room`], fills it, and finds the answer in the same place.

#![allow(unsafe_code)]

use std::cell::{Cell, RefCell};

use nscript_engine::{Input, Key};

use crate::{
    api,
    gestures::Phase,
    player::{self, Command},
    screen::{Target, Window},
};

#[link(wasm_import_module = "nscript")]
unsafe extern "C" {
    #[link_name = "show"]
    fn page_show(pixels: *const u8, width: u32, height: u32);
    #[link_name = "progress"]
    fn page_progress(done: f64, total: f64);
}

unsafe extern "C" {
    /// Made by the linker. If nobody called it, the linker would treat every call from the page
    /// as a whole run of a program.
    fn __wasm_call_ctors();
}

thread_local! {
    static TEXT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static SOUND: RefCell<Vec<[f32; 2]>> = const { RefCell::new(Vec::new()) };
    /// The game that is open, by its number in the calls.
    static GAME: Cell<u64> = const { Cell::new(0) };
}

/// Shows a picture with four bytes for each pixel.
pub fn show(bytes: &[u8], width: u32, height: u32) {
    // SAFETY: the page only reads the picture, and before it returns.
    unsafe { page_show(bytes.as_ptr(), width, height) }
}

pub fn report_progress(done: u64, total: u64) {
    // SAFETY: only numbers.
    unsafe { page_progress(done as f64, total as f64) }
}

/// Must come once, before everything else.
#[unsafe(no_mangle)]
pub extern "C" fn nscript_start() {
    // SAFETY: the page calls this once, first.
    unsafe { __wasm_call_ctors() }
}

/// Minutes that the local time is ahead of UTC, and the sample rate or 0.
#[unsafe(no_mangle)]
pub extern "C" fn nscript_set_up(offset: i32, rate: u32) {
    nscript_engine::set_utc_offset(offset);
    nscript_host::set_page_rate(rate);
}

/// Room for a request.
#[unsafe(no_mangle)]
pub extern "C" fn nscript_room(len: usize) -> *mut u8 {
    TEXT.with_borrow_mut(|text| {
        text.clear();
        text.resize(len, 0);
        text.as_mut_ptr()
    })
}

/// Carries out the request that was written. Returns the length of the answer.
#[unsafe(no_mangle)]
pub extern "C" fn nscript_call() -> usize {
    let request = TEXT.take();
    let answer = api::call(&String::from_utf8_lossy(&request));
    let len = answer.len();
    TEXT.set(answer.into_bytes());
    len
}

/// Where the answer is.
#[unsafe(no_mangle)]
pub extern "C" fn nscript_answer() -> *const u8 {
    TEXT.with_borrow(|text| text.as_ptr())
}

fn send(command: Command) {
    if let Some(player) = api::player(GAME.get()) {
        player.send(command);
    }
}

/// Chooses the game for the functions below.
#[unsafe(no_mangle)]
pub extern "C" fn nscript_game(game: f64) {
    GAME.set(game as u64);
}

/// The size of the canvas on the page, in points.
#[unsafe(no_mangle)]
pub extern "C" fn nscript_place(width: u32, height: u32) {
    let target = Target {
        window: Window,
        width: width.max(1),
        height: height.max(1),
        scale: 1.0,
    };
    if let Some(player) = api::player(GAME.get()) {
        player.send_and_wait(|done| Command::Screen(Some(target), done));
    }
}

/// Milliseconds until the next step, or -1 if only a command changes anything.
#[unsafe(no_mangle)]
pub extern "C" fn nscript_step() -> f64 {
    player::step().map_or(-1.0, |wait| wait.as_secs_f64() * 1000.0)
}

/// Mixes sound: left, right, left and so on. Null if the game has no sound.
#[unsafe(no_mangle)]
pub extern "C" fn nscript_sound(frames: usize) -> *const f32 {
    SOUND.with_borrow_mut(|sound| {
        sound.resize(frames, [0.0; 2]);
        match player::render_sound(sound) {
            true => sound.as_flattened().as_ptr(),
            false => std::ptr::null(),
        }
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn nscript_touch(phase: i32, finger: i32, x: f32, y: f32) {
    let phase = match phase {
        0 => Phase::Down,
        1 => Phase::Move,
        2 => Phase::Up,
        _ => Phase::Cancel,
    };
    send(Command::Touch {
        phase,
        finger,
        x,
        y,
    });
}

#[unsafe(no_mangle)]
pub extern "C" fn nscript_pointer(x: f32, y: f32) {
    send(Command::Pointer { x, y });
}

/// Mouse buttons and the wheel: 0 left down, 1 left up, 2 right, 3 middle, 4 wheel up, 5 wheel
/// down. 6 and 7 are the control key down and up.
#[unsafe(no_mangle)]
pub extern "C" fn nscript_button(button: i32) {
    let input = match button {
        0 => Input::MouseDown,
        1 => Input::Click,
        2 => Input::RightClick,
        3 => Input::MiddleClick,
        4 => Input::WheelUp,
        5 => Input::WheelDown,
        6 => Input::Skip(true),
        7 => Input::Skip(false),
        _ => return,
    };
    send(Command::Input(input));
}

/// A key goes down or up. Letters and digits are their ASCII codes, F1 to F12 are 1 to 12, and
/// the others start at 128, in the order here.
#[unsafe(no_mangle)]
pub extern "C" fn nscript_key(code: u8, is_down: bool) {
    let key = match code {
        1..=12 => Key::F(code),
        b'0'..=b'9' => Key::Digit(code - b'0'),
        b'S' => Key::S,
        b'A' => Key::A,
        b'B'..=b'R' | b'T'..=b'Z' => Key::Letter(code),
        128 => Key::Enter,
        129 => Key::Space,
        130 => Key::Escape,
        131 => Key::Up,
        132 => Key::Down,
        133 => Key::Left,
        134 => Key::Right,
        135 => Key::PageUp,
        136 => Key::PageDown,
        137 => Key::Tab,
        138 => Key::Insert,
        139 => Key::Shift,
        _ => return,
    };
    send(Command::Input(match is_down {
        true => Input::Press(key),
        false => Input::Release(key),
    }));
}
