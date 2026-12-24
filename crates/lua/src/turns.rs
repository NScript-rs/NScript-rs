// SPDX-License-Identifier: GPL-2.0-or-later

//! Lua on the thread of the engine, for targets without threads.
//!
//! Each order runs in a coroutine. A request yields out of it, and [`Turns::next`] resumes it
//! with the answer. An order that comes before the answer runs in another coroutine. Lua only
//! works inside [`Turns::next`], which returns when there is something to say.
//!
//! Lua 5.1 cannot yield through functions written in C. `turns.lua` replaces those that matter:
//! `pcall`, `xpcall`, `require` and the coroutines of scripts. What is left cannot ask the engine
//! for anything, and gives the error "attempt to yield across metamethod/C-call boundary":
//!
//! - the functions given to `table.sort`, `string.gsub`, `table.foreach` and `table.foreachi`,
//! - metamethods other than `__call`,
//! - the function that a `for ... in` loop calls, also one from `coroutine.wrap`.
//!
//! An endless script would stop the engine too, so there is a limit for the time between two
//! requests. The hook that watches it counts instructions of Lua. A single call of a function
//! written in C, such as `string.rep`, is not interrupted.

use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    io,
    rc::Rc,
    time::{Duration, Instant},
};

use mlua::{
    HookTriggers, Lua as State, LuaString, MultiValue, VmState,
    thread::{Thread, ThreadStatus},
};
use nscript_script::Encoding;

use crate::{
    Message, Order, Value,
    script::{self, Ways, from_lua, prepare, protect, to_lua},
};

/// How long a script may work without asking the engine anything.
#[cfg(target_family = "wasm")]
pub(crate) const LIMIT: Duration = Duration::from_secs(10);
/// How many instructions Lua carries out between two looks at the clock.
const INSTRUCTIONS: u32 = 10_000;

/// Lua, and the orders it has not carried out.
pub(crate) struct Turns {
    /// Orders with an unanswered request, the innermost last.
    waiting: RefCell<Vec<Thread>>,
    orders: RefCell<VecDeque<Order>>,
    clock: Rc<Clock>,
    encoding: Encoding,
    state: State,
}

impl Turns {
    pub(crate) fn start(encoding: Encoding, limit: Duration) -> io::Result<Self> {
        let state = State::new();
        let clock = Rc::new(Clock::new(limit));
        set_up(&state, encoding, &clock).map_err(|e| io::Error::other(e.to_string()))?;
        Ok(Self {
            waiting: RefCell::default(),
            orders: RefCell::default(),
            clock,
            encoding,
            state,
        })
    }

    pub(crate) fn order(&self, order: Order) {
        self.orders.borrow_mut().push_back(order);
    }

    /// Works until Lua says something. `None` if there is no order to carry out.
    pub(crate) fn next(&self) -> Option<Message> {
        let order = self.orders.borrow_mut().pop_front()?;
        let message = self.carry_out(order);
        Some(message.unwrap_or_else(|e| Message::Done(Err(e))))
    }

    fn carry_out(&self, order: Order) -> Result<Message, String> {
        let waiting = match order {
            Order::Reply(_) => self.waiting.borrow_mut().pop(),
            _ => None,
        };
        match (waiting, order) {
            (Some(thread), Order::Reply(answer)) => {
                // `answer` in turns.lua takes these apart.
                let (is_ok, values) = match answer {
                    Ok(values) => (true, values),
                    Err(message) => (false, vec![Value::Str(message.into_bytes())]),
                };
                let values = to_lua(&self.state, values).map(|mut values| {
                    values.push_front(mlua::Value::Boolean(is_ok));
                    values
                });
                values.and_then(|values| self.resume(thread, values))
            }
            (_, order) => {
                let (function, args) = prepare(&self.state, order, self.encoding)?;
                let thread = self.state.create_thread(function);
                thread.and_then(|thread| self.resume(thread, args))
            }
        }
        .map_err(|e| e.to_string())
    }

    fn resume(&self, thread: Thread, values: MultiValue) -> mlua::Result<Message> {
        self.clock.start();
        let mut said: MultiValue = thread.resume(values)?;
        if thread.status() != ThreadStatus::Resumable {
            return Ok(Message::Done(Ok(from_lua(said))));
        }
        // The mark of a request, then its name.
        said.pop_front();
        let name = match said.pop_front() {
            Some(mlua::Value::String(name)) => name.to_string_lossy(),
            _ => String::new(),
        };
        self.waiting.borrow_mut().push(thread);
        let args = from_lua(said);
        Ok(Message::Request { name, args })
    }
}

/// Watches how long a script works.
struct Clock {
    limit: Duration,
    start: Cell<Instant>,
    is_over: Cell<bool>,
}

impl Clock {
    fn new(limit: Duration) -> Self {
        Self {
            limit,
            start: Cell::new(Instant::now()),
            is_over: Cell::new(false),
        }
    }

    fn start(&self) {
        self.start.set(Instant::now());
        self.is_over.set(false);
    }

    /// Once this is an error, it stays one until the next turn of Lua.
    fn check(&self) -> mlua::Result<()> {
        if !self.is_over.get() && self.start.get().elapsed() <= self.limit {
            return Ok(());
        }
        self.is_over.set(true);
        let message = "the script worked for too long without an answer";
        Err(mlua::Error::runtime(message))
    }
}

fn set_up(state: &State, encoding: Encoding, clock: &Rc<Clock>) -> mlua::Result<()> {
    // Coroutines take over the hook of the one that creates them.
    let triggers = HookTriggers::new().every_nth_instruction(INSTRUCTIONS);
    let for_hook = Rc::clone(clock);
    state.set_global_hook(triggers, move |_, _| {
        for_hook.check().map(|()| VmState::Continue)
    })?;
    let for_flag = Rc::clone(clock);
    let is_over = state.create_function(move |_, ()| Ok(for_flag.is_over.get()))?;
    let for_steps = Rc::clone(clock);
    let check_time = state.create_function(move |_, ()| for_steps.check())?;
    let protect = state.create_function(move |state, source: LuaString| {
        state.create_string(protect(&source.as_bytes(), encoding))
    })?;
    let turns = include_str!("turns.lua");
    let turns = state.load(turns).set_name("=turns");
    let (read, write, ask) = turns.call((protect, is_over, check_time))?;
    script::set_up(state, encoding, Ways { read, write, ask })
}
