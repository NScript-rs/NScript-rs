// SPDX-License-Identifier: GPL-2.0-or-later

//! What both ways to run Lua share.

use mlua::{Function, Lua as State, MultiValue, chunk::ChunkMode};
use nscript_script::Encoding;

use crate::{Order, Value};

/// How a script reaches the engine.
pub(crate) struct Ways {
    /// Takes the name of a file, and whether it is a script.
    pub read: Function,
    pub write: Function,
    /// Takes the name of a request and its arguments.
    pub ask: Function,
}

/// Defines everything that scripts find in Lua.
pub(crate) fn set_up(state: &State, encoding: Encoding, ways: Ways) -> mlua::Result<()> {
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
    prelude.call((ways.read, ways.write, ways.ask, convert))
}

/// The function that carries out an order, and its arguments.
pub(crate) fn prepare(
    state: &State,
    order: Order,
    encoding: Encoding,
) -> Result<(Function, MultiValue), String> {
    let prepared = match order {
        Order::Load { name, source } => state
            .load(protect(&source, encoding))
            .set_name(format!("@{name}"))
            .set_mode(ChunkMode::Text)
            .into_function()
            .map(|f| (f, MultiValue::new())),
        Order::Call { function, args } => {
            let found = state.globals().get::<Option<Function>>(function.as_str());
            match (found, to_lua(state, args)) {
                (Ok(Some(f)), Ok(args)) => Ok((f, args)),
                (Ok(None), _) => return Err(format!("there is no function {function}")),
                (Err(e), _) | (_, Err(e)) => Err(e),
            }
        }
        Order::Reply(_) => return Err("a reply without a request".into()),
    };
    prepared.map_err(|e| e.to_string())
}

pub(crate) fn to_lua(state: &State, values: Vec<Value>) -> mlua::Result<MultiValue> {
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

pub(crate) fn from_lua(values: MultiValue) -> Vec<Value> {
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
pub(crate) fn protect(source: &[u8], encoding: Encoding) -> Vec<u8> {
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
