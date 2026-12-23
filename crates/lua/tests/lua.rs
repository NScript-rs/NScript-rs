// SPDX-License-Identifier: GPL-2.0-or-later

//! Orders, requests and what a script may do.

use std::time::Duration;

use nscript_lua::{Lua, Message, Value};
use nscript_script::Encoding;

const PATIENCE: Duration = Duration::from_secs(20);

fn text(text: &str) -> Value {
    Value::Str(text.as_bytes().to_vec())
}

fn start(source: &[u8]) -> Lua {
    let lua = Lua::start(Encoding::ShiftJis).unwrap();
    lua.load("system.lua", source.to_vec());
    assert_eq!(lua.next(PATIENCE), Some(Message::Done(Ok(vec![]))));
    lua
}

/// Runs a function that asks nothing.
fn result(source: &str) -> Result<Vec<Value>, String> {
    let lua = start(format!("function f() {source} end").as_bytes());
    lua.call("f", vec![]);
    match lua.next(PATIENCE) {
        Some(Message::Done(result)) => result,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_call_inside_a_request() {
    let lua =
        start(b"function a(x) local y = NSPopInt() return x + y end function b() return true end");
    lua.call("a", vec![Value::Number(2.0)]);
    let request = Message::Request {
        name: "NSPopInt".into(),
        args: vec![],
    };
    assert_eq!(lua.next(PATIENCE), Some(request));
    lua.call("b", vec![]);
    let done = |value| Some(Message::Done(Ok(vec![value])));
    assert_eq!(lua.next(PATIENCE), done(Value::Bool(true)));
    lua.reply(Ok(vec![Value::Number(3.0)]));
    assert_eq!(lua.next(PATIENCE), done(Value::Number(5.0)));
}

#[test]
fn errors_come_back() {
    let error = result("local x = nil; return x.y").unwrap_err();
    assert!(error.contains("system.lua"), "{error}");
    let lua = start(b"");
    lua.call("missing", vec![]);
    assert!(matches!(lua.next(PATIENCE), Some(Message::Done(Err(_)))));
    lua.load("bad.lua", b"function (".to_vec());
    assert!(matches!(lua.next(PATIENCE), Some(Message::Done(Err(_)))));
}

#[test]
fn an_endless_script_does_not_stop_the_engine() {
    let lua = start(b"function f() while true do end end");
    lua.call("f", vec![]);
    assert_eq!(lua.next(Duration::from_millis(20)), None);
}

#[test]
fn a_backslash_inside_a_character() {
    // 0x95 0x5C is one character.
    let lua = start(b"function f() return \"\x95\x5c\" , \"a\\\\b\" end");
    lua.call("f", vec![]);
    let expected = vec![Value::Str(vec![0x95, 0x5c]), text("a\\b")];
    assert_eq!(lua.next(PATIENCE), Some(Message::Done(Ok(expected))));
}

#[test]
fn scripts_cannot_reach_the_computer() {
    let source = "return os.execute, os.exit, io.popen, package.loadlib, debug";
    assert_eq!(result(source), Ok(vec![Value::Nil; 5]));
    assert!(result("return loadstring('\\27Lua')").is_err());
    assert!(result("return loadstring(string.dump(function() end))").is_err());
}

#[test]
fn files_go_through_the_engine() {
    let lua = start(
        b"function f()
            local file = io.open('a.txt', 'w') file:write('x', 1, '\\n') file:close()
            local first, second = io.open('b.txt'):read('*l', '*n')
            return first, second, io.open('c.txt')
        end",
    );
    lua.call("f", vec![]);
    let mut asked = Vec::new();
    let result = loop {
        match lua.next(PATIENCE).unwrap() {
            Message::Done(result) => break result.unwrap(),
            Message::Request { name, args } => {
                lua.reply(Ok(match (name.as_str(), &args[0]) {
                    ("read", name) if *name == text("b.txt") => vec![text("line\r\n 12 ")],
                    _ => vec![],
                }));
                asked.push((name, args));
            }
        }
    };
    assert_eq!(result[..3], [text("line"), Value::Number(12.0), Value::Nil]);
    assert_eq!(
        asked[0],
        ("write".into(), vec![text("a.txt"), text("x1\n")])
    );
    assert_eq!(asked.len(), 3);
}

#[test]
fn curves() {
    assert_eq!(
        result("return NSLinear(1,5,3,15,4)"),
        Ok(vec![Value::Number(20.0)])
    );
    let line = "NSDefSpline(0,{1,2,4},{2,4,8}) return NSSpline(0,3)";
    assert_eq!(result(line), Ok(vec![Value::Number(6.0)]));
    let curve = "NSDefSpline(0,{0,1,2},{0,1,0}) return NSSpline(0,0.5), NSSpline(0,1)";
    assert_eq!(
        result(curve),
        Ok(vec![Value::Number(0.6875), Value::Number(1.0)])
    );
}

#[test]
fn other_encodings() {
    let source = "return nsutf.from_ansi('\\130\\160'), nsutf_to_ansi('\\227\\129\\130')";
    assert_eq!(
        result(source),
        Ok(vec![text("あ"), Value::Str(vec![0x82, 0xa0])])
    );
}
