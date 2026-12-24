// SPDX-License-Identifier: GPL-2.0-or-later

//! Runs a game without a window.
//!
//! An [`Engine`] takes the events of the interpreter and carries them out: it loads images,
//! draws the screen, waits, and answers choices and buttons. The application around it calls
//! [`Engine::update`] with the current time, passes on [`Input`], and shows
//! [`Engine::screen`]. It also carries out each [`Request`], such as playing a sound.
//!
//! Nothing here reads a clock, opens a window or starts a thread, so a whole game can be
//! played by a test.
//!
//! The behaviour follows ogapee's ONScripter, Copyright (c) 2001-2020 Ogapee.

mod app;
mod args;
mod assets;
mod buttons;
mod commands;
mod csv;
mod drawing;
mod effect;
mod engine;
mod extras;
mod game;
mod images;
mod input;
mod keys;
mod links;
mod lua;
mod lua_drawing;
mod lua_functions;
mod menu;
mod menu_bar;
mod movie;
mod rare;
mod saving;
mod skip;
mod sounds;
mod storage;
mod text;

pub use assets::Assets;
pub use engine::{Engine, Request, Waiting};
pub use game::Description;
pub use input::{Input, Key};
#[cfg(target_family = "wasm")]
pub use storage::set_utc_offset;
pub use storage::{Folder, LocalTime, MemoryStorage, SaveTime, Storage};
