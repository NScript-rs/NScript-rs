// SPDX-License-Identifier: GPL-2.0-or-later

//! Lua scripts of NScripter games, as `nslua.dll` runs them.
//!
//! A script calls the engine in the middle of a function, for example to draw an effect that
//! takes a second. So that the engine never has to stop for that, Lua runs on a thread of its
//! own, and the two take turns: the engine gives an order, then gets [`Message`]s until the
//! order is done. While it answers a request it can give another order, which runs inside the
//! function that asked.
//!
//! The Lua libraries that reach the computer are replaced, because scripts are untrusted. Files
//! go through the engine as the requests `read` and `write`.
//!
//! The rules follow NaokiTakahashi's description of NSLua and LUAHandler.cpp of ogapee's
//! ONScripter, Copyright (c) 2001-2020 Ogapee.

use std::{
    io,
    sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    thread,
    time::Duration,
};

use mlua::{Function, HookTriggers, Lua as State, MultiValue, VmState, chunk::ChunkMode};
use nscript_script::Encoding;

/// For scripts that call themselves deeply through the engine.
const STACK: usize = 16 << 20;

/// What goes between Lua and the engine.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Nil,
    Bool(bool),
    Number(f64),
    Str(Vec<u8>),
}

impl Value {
    /// Lua's rule: everything is true but `nil` and `false`.
    pub fn is_true(&self) -> bool {
        !matches!(self, Self::Nil | Self::Bool(false))
    }
}

/// What Lua says to the engine.
#[derive(Clone, Debug, PartialEq)]
pub enum Message {
    /// A script called a function of the engine, and waits for [`Lua::reply`].
    Request { name: String, args: Vec<Value> },
    /// The last order that is not done yet is done, with what it returned or its error.
    Done(Result<Vec<Value>, String>),
}

enum Order {
    Load { name: String, source: Vec<u8> },
    Call { function: String, args: Vec<Value> },
    Reply(Result<Vec<Value>, String>),
}

/// A Lua interpreter with the functions of NSLua.
pub struct Lua {
    orders: Sender<Order>,
    messages: Receiver<Message>,
}

impl Lua {
    /// `encoding` is that of the scripts.
    pub fn start(encoding: Encoding) -> io::Result<Self> {
        let (orders, inbox) = channel();
        let (outbox, messages) = channel();
        let side = Side { inbox, outbox };
        let worker = thread::Builder::new().name("lua".into()).stack_size(STACK);
        // It ends when the engine drops its side.
        worker.spawn(move || work(encoding, side))?;
        Ok(Self { orders, messages })
    }

    /// Orders to run a file.
    pub fn load(&self, name: &str, source: Vec<u8>) {
        let name = name.to_owned();
        self.order(Order::Load { name, source });
    }

    /// Orders to call a global function.
    pub fn call(&self, function: &str, args: Vec<Value>) {
        let function = function.to_owned();
        self.order(Order::Call { function, args });
    }

    /// Answers the last request. An error stops the script function, like Lua's `error`.
    pub fn reply(&self, values: Result<Vec<Value>, String>) {
        self.order(Order::Reply(values));
    }

    fn order(&self, order: Order) {
        // If the thread is gone, `next` says so.
        let _ = self.orders.send(order);
    }

    /// What Lua says next. `None` if the script still works after `patience`.
    pub fn next(&self, patience: Duration) -> Option<Message> {
        match self.messages.recv_timeout(patience) {
            Ok(message) => Some(message),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => {
                Some(Message::Done(Err("the interpreter has stopped".into())))
            }
        }
    }
}

struct Side {
    inbox: Receiver<Order>,
    outbox: Sender<Message>,
}

fn work(encoding: Encoding, side: Side) {
    let state = State::new();
    state.set_app_data(side);
    let ready = set_up(&state, encoding);
    while let Some(order) = next_order(&state) {
        let result = match &ready {
            Ok(()) => carry_out(&state, order, encoding),
            Err(e) => Err(e.to_string()),
        };
        say(&state, Message::Done(result));
    }
}

fn next_order(state: &State) -> Option<Order> {
    state.app_data_ref::<Side>()?.inbox.recv().ok()
}

fn say(state: &State, message: Message) {
    if let Some(side) = state.app_data_ref::<Side>() {
        // Without an engine the next order never comes, which ends the thread.
        let _ = side.outbox.send(message);
    }
}

fn carry_out(state: &State, order: Order, encoding: Encoding) -> Result<Vec<Value>, String> {
    let result = match order {
        Order::Load { name, source } => state
            .load(protect(&source, encoding))
            .set_name(format!("@{name}"))
            .set_mode(ChunkMode::Text)
            .exec()
            .map(|()| MultiValue::new()),
        Order::Call { function, args } => {
            let found = state.globals().get::<Option<Function>>(function.as_str());
            match (found, to_lua(state, args)) {
                (Ok(Some(f)), Ok(args)) => f.call(args),
                (Ok(None), _) => return Err(format!("there is no function {function}")),
                (Err(e), _) | (_, Err(e)) => Err(e),
            }
        }
        Order::Reply(_) => return Err("a reply without a request".into()),
    };
    result.map(from_lua).map_err(|e| e.to_string())
}

/// Sends a request and waits for the answer. Orders that come before it are carried out.
fn ask(
    state: &State,
    name: String,
    args: MultiValue,
    encoding: Encoding,
) -> mlua::Result<MultiValue> {
    let args = from_lua(args);
    say(state, Message::Request { name, args });
    loop {
        match next_order(state) {
            Some(Order::Reply(Ok(values))) => return to_lua(state, values),
            Some(Order::Reply(Err(message))) => return Err(mlua::Error::runtime(message)),
            Some(order) => {
                let result = carry_out(state, order, encoding);
                say(state, Message::Done(result));
            }
            None => {
                // The engine is gone. A script could catch one error and go on for ever, so
                // every further step is an error too.
                let stop = || mlua::Error::runtime("the game is over");
                let every = HookTriggers::new().every_nth_instruction(1);
                state.set_hook(every, move |_, _| -> mlua::Result<VmState> { Err(stop()) })?;
                return Err(stop());
            }
        }
    }
}

fn set_up(state: &State, encoding: Encoding) -> mlua::Result<()> {
    let read =
        state.create_function(move |state, (name, is_script): (mlua::LuaString, bool)| {
            let name = mlua::Value::String(name);
            let answer = ask(
                state,
                "read".into(),
                MultiValue::from_iter([name]),
                encoding,
            )?;
            Ok(match answer.into_iter().next() {
                Some(mlua::Value::String(data)) if is_script => {
                    Some(state.create_string(protect(&data.as_bytes(), encoding))?)
                }
                Some(mlua::Value::String(data)) => Some(data),
                _ => None,
            })
        })?;
    let write = state.create_function(move |state, args: MultiValue| {
        ask(state, "write".into(), args, encoding)
    })?;
    let ask = state.create_function(move |state, (name, args): (String, MultiValue)| {
        ask(state, name, args, encoding)
    })?;
    let convert =
        state.create_function(move |state, (text, decode): (mlua::LuaString, bool)| {
            let codec = match encoding {
                Encoding::Gbk => encoding_rs::GBK,
                // UTF-8 games still have scripts that were written for the Japanese original.
                Encoding::ShiftJis | Encoding::Utf8 => encoding_rs::SHIFT_JIS,
            };
            let text = text.as_bytes();
            if decode {
                let (text, _) = codec.decode_without_bom_handling(&text);
                return state.create_string(text.as_bytes());
            }
            let text = String::from_utf8_lossy(&text);
            state.create_string(codec.encode(&text).0)
        })?;
    let prelude = include_str!("prelude.lua");
    let prelude = state.load(prelude).set_name("=prelude");
    prelude.call((read, write, ask, convert))
}

fn to_lua(state: &State, values: Vec<Value>) -> mlua::Result<MultiValue> {
    let values = values.into_iter().map(|value| {
        Ok(match value {
            Value::Nil => mlua::Value::Nil,
            Value::Bool(b) => mlua::Value::Boolean(b),
            Value::Number(n) => mlua::Value::Number(n),
            Value::Str(text) => mlua::Value::String(state.create_string(text)?),
        })
    });
    values.collect()
}

fn from_lua(values: MultiValue) -> Vec<Value> {
    let values = values.into_iter().map(|value| match value {
        mlua::Value::Boolean(b) => Value::Bool(b),
        mlua::Value::Integer(n) => Value::Number(n as f64),
        mlua::Value::Number(n) => Value::Number(n),
        mlua::Value::String(text) => Value::Str(text.as_bytes().to_vec()),
        // The functions of the engine take nothing else.
        _ => Value::Nil,
    });
    values.collect()
}

/// Doubles each backslash that is the second byte of a character, such as in 表. Lua would take
/// it for the start of an escape. Scripts for NScripter are written without care for this.
fn protect(source: &[u8], encoding: Encoding) -> Vec<u8> {
    let mut out = Vec::with_capacity(source.len());
    let mut rest = source;
    while let [lead, ..] = rest {
        let (character, after) = rest.split_at(encoding.char_len(*lead).min(rest.len()));
        for (i, &byte) in character.iter().enumerate() {
            if i > 0 && byte == b'\\' {
                out.push(b'\\');
            }
            out.push(byte);
        }
        rest = after;
    }
    out
}
