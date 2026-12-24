// SPDX-License-Identifier: GPL-2.0-or-later

//! Lua scripts of NScripter games, as `nslua.dll` runs them.
//!
//! A script calls the engine in the middle of a function, for example to draw an effect that
//! takes a second. So that the engine never has to stop for that, the two take turns: the engine
//! gives an order, then gets [`Message`]s until the order is done. While it answers a request it
//! can give another order, which runs inside the function that asked.
//!
//! Lua runs on a thread of its own. Where there are no threads, as in a browser, it runs in
//! coroutines on the thread of the engine, with some limits that `turns.rs` lists.
//!
//! The Lua libraries that reach the computer are replaced, because scripts are untrusted. Files
//! go through the engine as the requests `read` and `write`.
//!
//! The rules follow NaokiTakahashi's description of NSLua and LUAHandler.cpp of ogapee's
//! ONScripter, Copyright (c) 2001-2020 Ogapee.

use std::{io, time::Duration};

use nscript_script::Encoding;

mod script;
#[cfg(not(target_family = "wasm"))]
mod thread;
mod turns;

#[cfg(not(target_family = "wasm"))]
use thread::Worker;
use turns::Turns;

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
pub struct Lua(Backend);

enum Backend {
    #[cfg(not(target_family = "wasm"))]
    Thread(Worker),
    Turns(Box<Turns>),
}

impl Lua {
    /// `encoding` is that of the scripts.
    pub fn start(encoding: Encoding) -> io::Result<Self> {
        #[cfg(not(target_family = "wasm"))]
        return Ok(Self(Backend::Thread(Worker::start(encoding)?)));
        #[cfg(target_family = "wasm")]
        Self::start_without_thread(encoding, turns::LIMIT)
    }

    /// Runs Lua as on targets without threads, to test that everywhere. `limit` is how long a
    /// script may work without asking anything.
    #[doc(hidden)]
    pub fn start_without_thread(encoding: Encoding, limit: Duration) -> io::Result<Self> {
        let turns = Turns::start(encoding, limit)?;
        Ok(Self(Backend::Turns(Box::new(turns))))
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
        match &self.0 {
            #[cfg(not(target_family = "wasm"))]
            Backend::Thread(worker) => worker.order(order),
            Backend::Turns(turns) => turns.order(order),
        }
    }

    /// What Lua says next. `None` if the script still works after `patience`. Without a thread
    /// this waits for the script, which gets an error if it takes far too long.
    pub fn next(&self, patience: Duration) -> Option<Message> {
        match &self.0 {
            #[cfg(not(target_family = "wasm"))]
            Backend::Thread(worker) => worker.next(patience),
            Backend::Turns(turns) => {
                let _ = patience;
                turns.next()
            }
        }
    }
}
