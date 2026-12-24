// SPDX-License-Identifier: GPL-2.0-or-later

//! Orders, requests and what a script may do, with Lua on a thread and without one.

use std::time::Duration;

use nscript_lua::{Lua, Message, Value};
use nscript_script::Encoding;

const PATIENCE: Duration = Duration::from_secs(20);

fn text(text: &str) -> Value {
    Value::Str(text.as_bytes().to_vec())
}

/// Starts an interpreter.
type Backend = fn() -> Lua;

fn with_thread() -> Lua {
    Lua::start(Encoding::ShiftJis).unwrap()
}

fn without_thread() -> Lua {
    let limit = Duration::from_millis(200);
    Lua::start_without_thread(Encoding::ShiftJis, limit).unwrap()
}

/// Makes two tests of each function.
macro_rules! with_both {
    ($($name:ident)*) => {
        mod thread {
            $(#[test]
            fn $name() {
                super::$name(super::with_thread);
            })*
        }
        mod turns {
            $(#[test]
            fn $name() {
                super::$name(super::without_thread);
            })*
        }
    };
}

with_both! {
    a_call_inside_a_request
    errors_come_back
    a_backslash_inside_a_character
    scripts_cannot_reach_the_computer
    files_go_through_the_engine
    curves
    other_encodings
    protected_calls_with_requests
    errors_of_the_engine
    coroutines_with_requests
    what_a_coroutine_knows_of_itself
    nested_orders
    modules_and_other_files
    deep_calls
}

fn start(backend: Backend, source: &[u8]) -> Lua {
    let lua = backend();
    lua.load("system.lua", source.to_vec());
    assert_eq!(lua.next(PATIENCE), Some(Message::Done(Ok(vec![]))));
    lua
}

/// Runs a function that asks nothing.
fn result(backend: Backend, source: &str) -> Result<Vec<Value>, String> {
    let lua = start(backend, format!("function f() {source} end").as_bytes());
    lua.call("f", vec![]);
    match lua.next(PATIENCE) {
        Some(Message::Done(result)) => result,
        other => panic!("{other:?}"),
    }
}

fn a_call_inside_a_request(backend: Backend) {
    let lua = start(
        backend,
        b"function a(x) local y = NSPopInt() return x + y end function b() return true end",
    );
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

fn errors_come_back(backend: Backend) {
    let error = result(backend, "local x = nil; return x.y").unwrap_err();
    assert!(error.contains("system.lua"), "{error}");
    let lua = start(backend, b"");
    lua.call("missing", vec![]);
    assert!(matches!(lua.next(PATIENCE), Some(Message::Done(Err(_)))));
    lua.load("bad.lua", b"function (".to_vec());
    assert!(matches!(lua.next(PATIENCE), Some(Message::Done(Err(_)))));
}

#[test]
#[cfg(not(target_family = "wasm"))]
fn an_endless_script_does_not_stop_the_engine() {
    let lua = start(with_thread, b"function f() while true do end end");
    lua.call("f", vec![]);
    assert_eq!(lua.next(Duration::from_millis(20)), None);
}

fn a_backslash_inside_a_character(backend: Backend) {
    // 0x95 0x5C is one character.
    let lua = start(
        backend,
        b"function f() return \"\x95\x5c\" , \"a\\\\b\" end",
    );
    lua.call("f", vec![]);
    let expected = vec![Value::Str(vec![0x95, 0x5c]), text("a\\b")];
    assert_eq!(lua.next(PATIENCE), Some(Message::Done(Ok(expected))));
}

fn scripts_cannot_reach_the_computer(backend: Backend) {
    let source = "return os.execute, os.exit, io.popen, package.loadlib, debug";
    assert_eq!(result(backend, source), Ok(vec![Value::Nil; 5]));
    assert!(result(backend, "return loadstring('\\27Lua')").is_err());
    assert!(result(backend, "return loadstring(string.dump(function() end))").is_err());
}

fn files_go_through_the_engine(backend: Backend) {
    let lua = start(
        backend,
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

fn curves(backend: Backend) {
    assert_eq!(
        result(backend, "return NSLinear(1,5,3,15,4)"),
        Ok(vec![Value::Number(20.0)])
    );
    let line = "NSDefSpline(0,{1,2,4},{2,4,8}) return NSSpline(0,3)";
    assert_eq!(result(backend, line), Ok(vec![Value::Number(6.0)]));
    let curve = "NSDefSpline(0,{0,1,2},{0,1,0}) return NSSpline(0,0.5), NSSpline(0,1)";
    assert_eq!(
        result(backend, curve),
        Ok(vec![Value::Number(0.6875), Value::Number(1.0)])
    );
}

fn other_encodings(backend: Backend) {
    let source = "return nsutf.from_ansi('\\130\\160'), nsutf_to_ansi('\\227\\129\\130')";
    assert_eq!(
        result(backend, source),
        Ok(vec![text("あ"), Value::Str(vec![0x82, 0xa0])])
    );
}

/// Runs `f`. The engine answers `NSPopInt` with 7, `NSPopStr` with an error, and reads files
/// from `files`.
fn play(
    backend: Backend,
    source: &str,
    files: &[(&str, &str)],
) -> (Result<Vec<Value>, String>, usize) {
    let lua = start(backend, source.as_bytes());
    lua.call("f", vec![]);
    let mut requests = 0;
    loop {
        match lua.next(PATIENCE).unwrap() {
            Message::Done(result) => return (result, requests),
            Message::Request { name, args } => {
                requests += 1;
                lua.reply(match name.as_str() {
                    "NSPopInt" => Ok(vec![Value::Number(7.0)]),
                    "NSPopStr" => Err("nothing to pop".into()),
                    "read" => {
                        let file = files.iter().find(|(name, _)| args[0] == text(name));
                        Ok(file.map(|(_, data)| text(data)).into_iter().collect())
                    }
                    _ => Ok(vec![]),
                });
            }
        }
    }
}

fn expect(backend: Backend, source: &str, expected: &[Value]) {
    let (result, requests) = play(backend, source, &[]);
    assert_eq!(result.as_deref(), Ok(expected), "{source}");
    assert!(requests > 0);
}

fn protected_calls_with_requests(backend: Backend) {
    let seven = Value::Number(7.0);
    expect(
        backend,
        "function f()
            return pcall(function(a) return a, NSPopInt(), nil end, 'x')
        end",
        &[Value::Bool(true), text("x"), seven.clone(), Value::Nil],
    );
    expect(
        backend,
        "function f()
            local ok, e = pcall(function() NSPopInt() error({ code = 5 }) end)
            local inner, outer = pcall(pcall, function() NSPopInt() error('no', 0) end)
            return ok, e.code, inner, outer
        end",
        &[
            Value::Bool(false),
            Value::Number(5.0),
            Value::Bool(true),
            Value::Bool(false),
        ],
    );
    expect(
        backend,
        "function f()
            return xpcall(function() NSPopInt() error('no', 0) end, function(e)
                return e .. '!'
            end)
        end",
        &[Value::Bool(false), text("no!")],
    );
    // Functions of the engine can be called directly.
    expect(
        backend,
        "function f()
            return select('#', pcall(NSUpdate)), select(2, pcall(NSPopInt))
        end",
        &[Value::Number(1.0), seven],
    );
}

fn errors_of_the_engine(backend: Backend) {
    let source = "function f()
        local ok, e = pcall(NSPopStr)
        return ok, tostring(e):find('nothing to pop', 1, true) ~= nil, NSPopInt()
    end";
    let expected = [Value::Bool(false), Value::Bool(true), Value::Number(7.0)];
    expect(backend, source, &expected);
    let source = "function f() local x = NSPopStr() return 1 end";
    let error = play(backend, source, &[]).0.unwrap_err();
    assert!(error.contains("nothing to pop"), "{error}");
    assert!(error.contains("system.lua:1"), "{error}");
}

fn coroutines_with_requests(backend: Backend) {
    let source = "function f()
        local log = {}
        local co = coroutine.create(function(a)
            local b = coroutine.yield(a + NSPopInt())
            local ok, c = pcall(NSPopInt)
            c = c + coroutine.yield(b + NSPopInt())
            log[#log + 1] = tostring(ok) .. c
            error('end', 0)
        end)
        for i = 1, 4 do
            local ok, value = coroutine.resume(co, i)
            log[#log + 1] = tostring(ok) .. tostring(value) .. coroutine.status(co)
        end
        return table.concat(log, ' ')
    end";
    let expected = "true8suspended true9suspended true10 falseenddead \
                    falsecannot resume dead coroutinedead";
    expect(backend, source, &[text(expected)]);
    let source = "function f()
        local outer = coroutine.wrap(function()
            local inner = coroutine.wrap(function()
                coroutine.yield(NSPopInt())
                error('deep', 0)
            end)
            coroutine.yield(inner())
            inner()
        end)
        local first = outer()
        local ok, e = pcall(outer)
        return first, ok, e:sub(-4)
    end";
    let expected = [Value::Number(7.0), Value::Bool(false), text("deep")];
    expect(backend, source, &expected);
}

fn what_a_coroutine_knows_of_itself(backend: Backend) {
    let source = "function f()
        local co, other
        local inside, state, again
        co = coroutine.create(function()
            NSPopInt()
            pcall(function()
                inside = coroutine.running() == co
                state = coroutine.status(co)
                again = coroutine.resume(co)
                other = coroutine.wrap(function() return coroutine.status(co) end)()
            end)
        end)
        coroutine.resume(co)
        return inside, state, again, other, coroutine.running(), (pcall(coroutine.yield, 1))
    end";
    let expected = [
        Value::Bool(true),
        text("running"),
        Value::Bool(false),
        text("normal"),
        Value::Nil,
        Value::Bool(false),
    ];
    expect(backend, source, &expected);
}

fn nested_orders(backend: Backend) {
    let lua = start(
        backend,
        b"function deep(n)
            local ok, x = pcall(function()
                co = coroutine.wrap(function() return NSPopInt() end)
                running = coroutine.create(function() return co() end)
                return select(2, coroutine.resume(running))
            end)
            return n, x
        end
        function touch() return coroutine.status(running), (coroutine.resume(running)) end
        function fail() error('inside') end",
    );
    for n in 0..5 {
        lua.call("deep", vec![Value::Number(n.into())]);
        let message = lua.next(PATIENCE);
        assert!(matches!(message, Some(Message::Request { .. })), "{n}");
    }
    // Other orders cannot disturb a coroutine that waits for the engine.
    lua.call("touch", vec![]);
    let expected = vec![text("normal"), Value::Bool(false)];
    assert_eq!(lua.next(PATIENCE), Some(Message::Done(Ok(expected))));
    lua.call("fail", vec![]);
    assert!(matches!(lua.next(PATIENCE), Some(Message::Done(Err(_)))));
    for n in (0..5).rev() {
        lua.reply(Ok(vec![Value::Number((n * 10).into())]));
        let expected = [n, n * 10].map(|n| Value::Number(n.into()));
        assert_eq!(lua.next(PATIENCE), Some(Message::Done(Ok(expected.into()))));
    }
    lua.reply(Ok(vec![]));
    assert!(matches!(lua.next(PATIENCE), Some(Message::Done(Err(_)))));
}

fn modules_and_other_files(backend: Backend) {
    let files = [
        (
            "lib\\a.lua",
            "local name = ... count = (count or 0) + 1 return { name = name, b = require('b') }",
        ),
        ("b.lua", "NSPopInt() module('b', package.seeall) x = 4"),
        ("loop.lua", "require('loop')"),
        ("bad.lua", "x = = 1"),
        ("run.lua", "ran = NSPopInt() return ran"),
    ];
    let source = "function f()
        local a = require('lib.a')
        local same = require('lib.a') == a and count == 1
        local errors = {}
        for i, name in ipairs({ 'missing', 'loop', 'bad' }) do
            local ok, e = pcall(require, name)
            errors[i] = not ok and tostring(e) or 'none'
        end
        local chunk = loadfile('run.lua')
        return a.name, a.b.x, same, dofile('run.lua') + chunk(), loadfile('missing.lua'),
            errors[1]:find(\"module 'missing' not found\", 1, true) ~= nil,
            errors[2]:find('loop or previous error', 1, true) ~= nil, errors[3] ~= 'none'
    end";
    let (result, _) = play(backend, source, &files);
    let yes = Value::Bool(true);
    let expected = vec![
        text("lib.a"),
        Value::Number(4.0),
        yes.clone(),
        Value::Number(14.0),
        Value::Nil,
        yes.clone(),
        yes.clone(),
        yes,
    ];
    assert_eq!(result, Ok(expected));
}

fn deep_calls(backend: Backend) {
    // Too deep is an error, and the next function runs as if nothing happened.
    let lua = start(
        backend,
        b"function down(n) local ok, x = pcall(down, n + 1) return ok and x or n end
        function f() return down(1) > 50 end
        function g() return g() + 1 end",
    );
    for _ in 0..3 {
        lua.call("f", vec![]);
        let expected = Message::Done(Ok(vec![Value::Bool(true)]));
        assert_eq!(lua.next(PATIENCE), Some(expected));
        lua.call("g", vec![]);
        assert!(matches!(lua.next(PATIENCE), Some(Message::Done(Err(_)))));
    }
}

#[test]
fn endless_scripts_get_an_error() {
    let sources = [
        "while true do end",
        "while true do pcall(function() while true do end end) end",
        "while true do coroutine.resume(coroutine.create(function() while true do end end)) end",
        "while true do xpcall(function() while true do end end, function() end) end",
        "while true do pcall(NSPopInt, pcall(function() while true do end end)) end",
        "table.sort({ 1, 2, 3 }, function() while true do end end)",
        // No coroutine does much here, but there are many.
        "local function g() pcall(g) pcall(g) end g()",
    ];
    for source in sources {
        let lua = without_thread();
        let source = format!("function f() NSPopInt() {source} end function g() return 1 end");
        lua.load("system.lua", source.into_bytes());
        assert_eq!(lua.next(PATIENCE), Some(Message::Done(Ok(vec![]))));
        lua.call("f", vec![]);
        assert!(matches!(lua.next(PATIENCE), Some(Message::Request { .. })));
        lua.reply(Ok(vec![]));
        match lua.next(PATIENCE) {
            Some(Message::Done(Err(e))) => assert!(e.contains("too long"), "{e}"),
            other => panic!("{other:?}"),
        }
        lua.call("g", vec![]);
        let expected = Message::Done(Ok(vec![Value::Number(1.0)]));
        assert_eq!(lua.next(PATIENCE), Some(expected));
    }
}

/// Lua 5.1 cannot do this by itself.
#[test]
fn a_yield_inside_a_protected_call() {
    let source = "local co = coroutine.wrap(function(a)
            return pcall(function() return coroutine.yield(a + 1) + 1 end)
        end)
        return co(1), co(5)";
    let expected = vec![Value::Number(2.0), Value::Bool(true), Value::Number(6.0)];
    assert_eq!(result(without_thread, source), Ok(expected));
}

#[test]
fn time_with_the_engine_does_not_count() {
    let lua = start(without_thread, b"function f() NSSleep(300) return 1 end");
    lua.call("f", vec![]);
    assert!(matches!(lua.next(PATIENCE), Some(Message::Request { .. })));
    std::thread::sleep(Duration::from_millis(300));
    lua.reply(Ok(vec![]));
    let expected = Message::Done(Ok(vec![Value::Number(1.0)]));
    assert_eq!(lua.next(PATIENCE), Some(expected));
    assert_eq!(lua.next(PATIENCE), None);
}

#[test]
fn requests_that_need_a_thread_are_errors() {
    let sources = [
        "table.sort({ 1, 2 }, function() return NSPopInt() end)",
        "string.gsub('a', 'a', NSPopInt)",
        "return setmetatable({}, { __index = function() return NSPopInt() end }).x",
        "for x in coroutine.wrap(function() NSPopInt() end) do end",
    ];
    for source in sources {
        let error = result(without_thread, source).unwrap_err();
        assert!(error.contains("attempt to yield across"), "{error}");
    }
}
