// SPDX-License-Identifier: GPL-2.0-or-later

//! Calling the Lua functions of a game, and waiting for them.
//!
//! The rules follow NaokiTakahashi's description of NSLua, and LUAHandler.cpp of ogapee's
//! ONScripter, Copyright (c) 2001-2020 Ogapee, where it is not clear.

use std::{
    collections::{BTreeMap, VecDeque},
    sync::Arc,
    time::Duration,
};

use nscript_lua::{Lua, Message, Value};
use nscript_render::Surface;
use nscript_vm::{Error, Event, Result};

use crate::{Assets, Engine, Input, Key, engine::Wait};

/// The file that runs when a game starts, if there is one.
const FIRST_FILE: &[u8] = b"system.lua";
/// How long an update waits for a script that works without asking anything.
const PATIENCE: Duration = Duration::from_millis(100);

/// Why a Lua function is called.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Purpose {
    /// A whole file, with its contents.
    File(Vec<u8>),
    /// A command from `luasub`.
    Command(Vec<u8>),
    Tag,
    Text,
    /// The text as written.
    Text0,
    Animation,
    Close,
    End,
    SavePoint,
    Save,
    Load,
    Reset,
}

impl Purpose {
    fn function(&self) -> String {
        let name = match self {
            Self::Command(name) => return format!("NSCOM_{}", String::from_utf8_lossy(name)),
            Self::File(_) => return String::new(),
            Self::Tag => "tag",
            Self::Text => "text",
            Self::Text0 => "text0",
            Self::Animation => "animation",
            Self::Close => "close",
            Self::End => "end",
            Self::SavePoint => "savepoint",
            Self::Save => "save",
            Self::Load => "load",
            Self::Reset => "reset",
        };
        format!("NSCALL_{name}")
    }
}

/// A call that has not started.
pub(crate) struct Planned {
    purpose: Purpose,
    args: Vec<Value>,
    /// The arguments of a command, as written.
    source: Vec<u8>,
    /// How many functions were running. Those that start later do not get this call inside.
    depth: usize,
}

/// What the engine was doing when it was called.
struct Interrupted {
    wait: Wait,
    postponed: Option<Event>,
    in_text: bool,
}

pub(crate) enum State {
    /// The function works. It says something next.
    Running,
    /// `NSExec`: these commands are being carried out, from this position.
    Commands(Arc<[u8]>, usize),
    /// The function waits for this answer until the engine has nothing else to wait for.
    Answer(Vec<Value>),
    /// `NSYesNoBox`: the answer is what the player chose.
    PlayersAnswer,
}

/// A Lua function that is running, or waits for one that it called through the engine.
pub(crate) struct Call {
    purpose: Purpose,
    /// What the function has not read of its arguments.
    pub source: Vec<u8>,
    pub state: State,
    /// `None` after a load or a reset, because there is nothing to go back to.
    interrupted: Option<Interrupted>,
    /// Number of open `textgosub` routines at the start.
    text_calls: usize,
}

pub(crate) struct LuaSide {
    lua: Option<Lua>,
    /// The first file has been looked for.
    started: bool,
    planned: VecDeque<Planned>,
    /// The innermost last.
    pub calls: Vec<Call>,
    /// The script did not answer in time.
    is_busy: bool,
    ending: bool,
    pub interval: u64,
    pub animates: bool,
    pub next_animation: u64,
    /// The last time that `NSTimer` gave, and how often.
    pub timer: (u64, u32),
    /// The last line of the script that was a place to save.
    line: usize,
    /// What `NSYesNoBox` got.
    pub yes: bool,
    pub inputs: Inputs,
    pub textures: BTreeMap<i32, Surface>,
    /// Where `NSDOffMode(true)` draws.
    pub hidden_screen: Option<Surface>,
}

impl Default for LuaSide {
    fn default() -> Self {
        Self {
            lua: None,
            started: false,
            planned: VecDeque::new(),
            calls: Vec::new(),
            is_busy: false,
            ending: false,
            interval: 15,
            animates: false,
            next_animation: 0,
            timer: (0, 0),
            line: 0,
            yes: false,
            inputs: Inputs::default(),
            textures: BTreeMap::new(),
            hidden_screen: None,
        }
    }
}

impl LuaSide {
    pub(crate) fn plan(&mut self, purpose: Purpose, args: Vec<Value>) {
        self.planned.push_back(Planned {
            purpose,
            args,
            source: Vec::new(),
            depth: self.calls.len(),
        });
    }

    /// `definereset`: the game starts again, with what Lua knows.
    pub(crate) fn start_again(&mut self) {
        self.started = false;
        self.animates = false;
        self.forget_interrupted();
    }

    /// The game went somewhere else, so what was interrupted does not go on.
    pub(crate) fn forget_interrupted(&mut self) {
        for call in &mut self.calls {
            call.interrupted = None;
        }
    }

    /// Whether a function called from another one would find it waiting.
    fn can_call(&self) -> bool {
        let last = self.calls.last();
        last.is_none_or(|call| !matches!(call.state, State::Running))
    }
}

/// What the player did, for scripts that ask.
#[derive(Default)]
pub(crate) struct Inputs {
    pub left: bool,
    pub right: bool,
    pub left_down: bool,
    pub wheel: i32,
    held: Vec<Key>,
    /// Keys that went down since a script last asked for them. They may be up again.
    pressed: Vec<Key>,
}

impl Inputs {
    pub(crate) fn note(&mut self, input: Input) {
        match input {
            Input::Click => self.left = true,
            Input::MouseDown => self.left_down = true,
            Input::RightClick => self.right = true,
            Input::WheelUp => self.wheel += 1,
            Input::WheelDown => self.wheel -= 1,
            Input::Press(key) => {
                for keys in [&mut self.held, &mut self.pressed] {
                    if !keys.contains(&key) {
                        keys.push(key);
                    }
                }
            }
            Input::Release(key) => self.held.retain(|k| *k != key),
            Input::Move { .. } | Input::MiddleClick | Input::Skip(_) => {}
        }
    }

    /// Whether the key is down, or was since the last question.
    pub(crate) fn take_key(&mut self, key: Key) -> bool {
        let before = self.pressed.len();
        self.pressed.retain(|k| *k != key);
        self.pressed.len() < before || self.held.contains(&key)
    }
}

impl Engine {
    /// `luacall` asked for this, so the call is planned. Returns whether it is.
    pub(crate) fn plan_lua(&mut self, name: &str, purpose: Purpose, args: Vec<Value>) -> bool {
        let is_wanted = self.vm.calls_lua(name);
        if is_wanted {
            self.lua.plan(purpose, args);
        }
        is_wanted
    }

    /// A command from `luasub`.
    pub(crate) fn plan_lua_command(&mut self, name: Vec<u8>, source: Vec<u8>) {
        self.lua.planned.push_back(Planned {
            purpose: Purpose::Command(name),
            args: Vec::new(),
            source,
            depth: self.lua.calls.len(),
        });
    }

    /// Where Lua shows the text, the engine does not see where a page begins. So every line is
    /// a place to save, as in NScripter.
    pub(crate) fn begin_line_for_lua(&mut self) {
        let shows_text = ["tag", "text", "text0"]
            .iter()
            .any(|name| self.vm.calls_lua(name));
        let line = self.vm.line();
        if shows_text && self.lua.line != line && self.lua.calls.is_empty() {
            self.lua.line = line;
            self.remember_line();
        }
    }

    /// The player wants to close the window. Returns whether the application should do so. If
    /// not, the game decides, and ends by itself if it agrees.
    pub fn close(&mut self) -> bool {
        // A script that hangs cannot decide anything.
        if self.lua.is_busy || matches!(self.wait, Wait::Ended) {
            return true;
        }
        let is_planned = |p: &Planned| p.purpose == Purpose::Close;
        if self.vm.calls_lua("close") {
            if !self.lua.planned.iter().any(is_planned) {
                self.lua.plan(Purpose::Close, Vec::new());
            }
            return false;
        }
        let asks = self.vm.calls_lua("end");
        if asks {
            self.end_game();
        }
        !asks
    }

    /// The game is over, after a last word of Lua.
    pub(crate) fn end_game(&mut self) {
        if !self.lua.ending && self.plan_lua("end", Purpose::End, Vec::new()) {
            self.lua.ending = true;
            return;
        }
        if !self
            .lua
            .calls
            .iter()
            .any(|call| call.purpose == Purpose::End)
        {
            self.close_csv();
            self.save_globals();
            self.wait = Wait::Ended;
        }
    }

    /// Plans the call for `luacall animation` if it is due. It comes where the cells of sprites
    /// move too.
    pub(crate) fn animate_with_lua(&mut self) {
        if self.next_lua_animation().is_some_and(|due| due <= self.now)
            && !matches!(
                self.wait,
                Wait::Nothing | Wait::Effect(_) | Wait::Movie(_) | Wait::Menu | Wait::Ended
            )
        {
            self.lua.next_animation = self.now + self.lua.interval;
            self.lua.plan(Purpose::Animation, Vec::new());
        }
    }

    pub(crate) fn next_lua_animation(&self) -> Option<u64> {
        let is_free = self.lua.calls.is_empty() && self.lua.planned.is_empty();
        (self.lua.animates && is_free && self.vm.calls_lua("animation"))
            .then_some(self.lua.next_animation)
    }

    /// Whether an animation is being drawn now, which must not hold up the game.
    pub(crate) fn is_in_lua_animation(&self) -> bool {
        let mut calls = self.lua.calls.iter();
        calls.any(|call| call.purpose == Purpose::Animation)
    }

    /// Starts the next planned call if Lua can take it.
    pub(crate) fn start_lua_call(&mut self) -> Result<()> {
        if !self.lua.started {
            self.lua.started = true;
            if let Some(source) = self.files.read(FIRST_FILE) {
                self.lua.plan(Purpose::File(source), Vec::new());
            }
        }
        if !self.lua.can_call() || matches!(self.wait, Wait::Ended) {
            return Ok(());
        }
        let depth = self.lua.calls.len();
        let next = self.lua.planned.iter().position(|p| p.depth >= depth);
        let Some(planned) = next.and_then(|i| self.lua.planned.remove(i)) else {
            return Ok(());
        };
        if self.lua.lua.is_none() {
            let lua = Lua::start(self.vm.dialect().encoding);
            self.lua.lua = Some(lua.map_err(|e| Error::Lua(e.to_string()))?);
        }
        let Some(lua) = &self.lua.lua else {
            return Ok(());
        };
        match &planned.purpose {
            Purpose::File(source) => lua.load("system.lua", source.clone()),
            purpose => lua.call(&purpose.function(), planned.args),
        }
        self.lua.calls.push(Call {
            purpose: planned.purpose,
            source: planned.source,
            state: State::Running,
            interrupted: Some(Interrupted {
                wait: std::mem::replace(&mut self.wait, Wait::Nothing),
                postponed: self.postponed.take(),
                in_text: std::mem::take(&mut self.in_text),
            }),
            text_calls: self.text_calls.len(),
        });
        Ok(())
    }

    /// Whether a Lua function goes on next, and not the script.
    pub(crate) fn is_in_lua(&self) -> bool {
        let last = self.lua.calls.last();
        last.is_some_and(|call| self.text_calls.len() <= call.text_calls)
    }

    /// Goes on with the innermost Lua function. Returns false if it still works.
    pub(crate) fn advance_lua(&mut self) -> Result<bool> {
        let (Some(call), Some(lua)) = (self.lua.calls.last_mut(), &self.lua.lua) else {
            return Ok(true);
        };
        match std::mem::replace(&mut call.state, State::Running) {
            State::Running => {
                let message = lua.next(PATIENCE);
                self.lua.is_busy = message.is_none();
                match message {
                    None => return Ok(false),
                    Some(Message::Done(result)) => self.end_lua_call(result)?,
                    Some(Message::Request { name, args }) => {
                        // Most functions answer at once. The others leave a state.
                        let answer = self.lua_function(&name, &args);
                        let (call, lua) = (self.lua.calls.last_mut(), &self.lua.lua);
                        match (answer, call, lua) {
                            (Ok(Some(state)), Some(call), _) => call.state = state,
                            (Ok(None), Some(call), _) => call.state = State::Answer(Vec::new()),
                            (Err(e), _, Some(lua)) => lua.reply(Err(format!("{name}: {e}"))),
                            _ => {}
                        }
                    }
                }
            }
            State::Answer(values) => lua.reply(Ok(values)),
            State::PlayersAnswer => lua.reply(Ok(vec![Value::Bool(self.lua.yes)])),
            State::Commands(source, mut pos) => {
                let event = self.vm.run_source(&source, &mut pos);
                call.state = match event {
                    Ok(Event::Returned) => State::Answer(Vec::new()),
                    _ => State::Commands(source, pos),
                };
                match event? {
                    Event::Returned => {}
                    event => self.handle(event)?,
                }
            }
        }
        Ok(true)
    }

    fn end_lua_call(&mut self, result: std::result::Result<Vec<Value>, String>) -> Result<()> {
        let Some(call) = self.lua.calls.pop() else {
            return Ok(());
        };
        if let Some(before) = call.interrupted {
            self.wait = before.wait;
            self.postponed = before.postponed;
            self.in_text = before.in_text;
        }
        let is_true = match &result {
            Ok(values) => values.first().is_some_and(Value::is_true),
            Err(_) => false,
        };
        match call.purpose {
            Purpose::Animation if is_true => self.redraw_all(),
            Purpose::Close if is_true => self.end_game(),
            Purpose::End => self.end_game(),
            _ => {}
        }
        result.map(|_| ()).map_err(Error::Lua)
    }
}
