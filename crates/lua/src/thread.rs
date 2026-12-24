// SPDX-License-Identifier: GPL-2.0-or-later

//! Lua on a thread of its own.

use std::{
    io,
    sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    thread,
    time::Duration,
};

use mlua::{HookTriggers, Lua as State, MultiValue, VmState};
use nscript_script::Encoding;

use crate::{
    Message, Order, Value,
    script::{self, Ways, from_lua, prepare, protect, to_lua},
};

/// For scripts that call themselves deeply through the engine.
const STACK: usize = 16 << 20;

/// The engine's side of the thread.
pub(crate) struct Worker {
    orders: Sender<Order>,
    messages: Receiver<Message>,
}

impl Worker {
    pub(crate) fn start(encoding: Encoding) -> io::Result<Self> {
        let (orders, inbox) = channel();
        let (outbox, messages) = channel();
        let side = Side { inbox, outbox };
        let worker = thread::Builder::new().name("lua".into()).stack_size(STACK);
        // It ends when the engine drops its side.
        worker.spawn(move || work(encoding, side))?;
        Ok(Self { orders, messages })
    }

    pub(crate) fn order(&self, order: Order) {
        // If the thread is gone, `next` says so.
        let _ = self.orders.send(order);
    }

    pub(crate) fn next(&self, patience: Duration) -> Option<Message> {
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
    let (function, args) = prepare(state, order, encoding)?;
    let result = function.call(args);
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
    script::set_up(state, encoding, Ways { read, write, ask })
}
