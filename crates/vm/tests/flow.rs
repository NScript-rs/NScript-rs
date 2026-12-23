// SPDX-License-Identifier: GPL-2.0-or-later

//! Whole scripts, checked by the events that they give.

use nscript_script::{ArgValue, Dialect, Encoding, Env, VarRef};
use nscript_vm::{Error, Event, Vm};

fn start(script: &str) -> Vm {
    start_in(Dialect::onscripter(Encoding::Utf8), script)
}

fn start_in(dialect: Dialect, script: &str) -> Vm {
    Vm::new(script.as_bytes(), dialect, 1).unwrap()
}

/// One event in a short form: `print 1`, `"text"`, `/` for a line end.
fn show(event: &Event) -> String {
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    match event {
        Event::Command { name, args } => {
            let args = args.iter().map(|arg| match arg {
                ArgValue::Int(i) => i.value.to_string(),
                ArgValue::Str(s) => format!("{:?}", text(&s.value)),
                ArgValue::Label(l) => format!("*{}", text(l)),
                ArgValue::Name(n) => text(n),
                other => format!("{other:?}"),
            });
            let args: Vec<_> = args.collect();
            format!("{name} {}", args.join(",")).trim_end().into()
        }
        Event::Unsupported(name) => format!("?{}", text(name)),
        Event::Lua { name, args } => format!("lua {}<{}>", text(name), text(args)),
        Event::Text { text: t, .. } => format!("{:?}", text(t)),
        Event::Newline => "/".into(),
        Event::Pretext(t) => format!("[{}]", text(t)),
        Event::Busy => "busy".into(),
        Event::End => "end".into(),
        other => format!("{other:?}"),
    }
}

/// Runs to the end or an error.
fn trace_of(vm: &mut Vm) -> String {
    let mut out = Vec::new();
    loop {
        match vm.run() {
            Ok(Event::End) => break,
            Ok(event) => out.push(show(&event)),
            Err(e) => {
                out.push(format!("error: {e}"));
                break;
            }
        }
    }
    out.join(" ")
}

/// The events of a script whose game section is `body`.
fn trace(body: &str) -> String {
    let mut vm = start(&format!("*define\ngame\n*start\n{body}\nend\n"));
    trace_of(&mut vm)
        .strip_prefix("game")
        .unwrap()
        .trim_start()
        .into()
}

fn check(cases: &[(&str, &str)]) {
    for (body, expected) in cases {
        assert_eq!(trace(body), *expected, "{body}");
    }
}

#[test]
fn definitions_then_game() {
    let script = "*define\nnumalias n,250\nstralias s,\"a.bmp\"\nmov %1,5\nmov %n,6\nhumanz 9\n\
                  game\n*start\nclick:lsp %1,s,%n,1\n";
    let mut vm = start(script);
    assert_eq!(trace_of(&mut vm), "humanz 9 game click lsp 0,\"a.bmp\",6,1");
    assert_eq!(vm.run(), Ok(Event::End));
    let mut vm = start("*define\nあ\n");
    assert_eq!(vm.run(), Err(Error::TextInDefinitions));
    assert_eq!(vm.line(), 2);
    assert_eq!(vm.run(), Ok(Event::End));
    let error = Vm::new(&b"*start\n"[..], Dialect::onscripter(Encoding::Utf8), 1).unwrap_err();
    assert_eq!(error, Error::NoLabel(b"define".to_vec()));
}

#[test]
fn jumps() {
    check(&[
        (
            "goto *b\n*a\nwait 1:end\n*b\nwait 2:goto *a",
            "wait 2 wait 1",
        ),
        ("mov $1,\"*b\":goto $1\n*b\nwait 2", "wait 2"),
        ("goto *none", "error: no label *none"),
        ("tablegoto 1,*a,*b\n*a\nwait 1\n*b\nwait 2", "wait 2"),
        ("tablegoto1 1,*a,*b\n*b\nwait 1\n*a\nwait 2", "wait 2"),
        ("tablegoto 2,*a,*b:wait 3\nend\n*a\n*b\nwait 2", "wait 3"),
        (
            "skip 2\nwait 1\nwait 2\nskip 0\nwait 3\nskip 9",
            "wait 2 wait 3",
        ),
        (
            "mov %0,2\nwait %0:dec %0\nif %0>0 skip -1\nwait 9",
            "wait 2 wait 1 wait 9",
        ),
        ("jumpf\nwait 1\n~\nwait 2", "wait 2"),
        (
            "mov %0,0\n~\ninc %0:wait %0:if %0<2 jumpb\nwait 9",
            "wait 1 wait 2 wait 9",
        ),
        ("jumpb", "error: `jumpb` is not allowed here"),
    ]);
}

#[test]
fn conditions() {
    check(&[
        ("if 1=1 wait 1:wait 2\nwait 3", "wait 1 wait 2 wait 3"),
        ("if 1=2 wait 1:wait 2\nwait 3", "wait 3"),
        ("notif 1=2 && 2=3 wait 1", "wait 1"),
        (
            "if lchk *a wait 1\ngoto *a\n*a\nif lchk *a wait 2",
            "wait 2",
        ),
        ("wait 0\n*a\nif lchk *a wait 2", "wait 0 wait 2"),
    ]);
}

#[test]
fn loops() {
    check(&[
        (
            "for %0=1 to 3\nwait %0\nnext\nwait 9",
            "wait 1 wait 2 wait 3 wait 9",
        ),
        ("for %0=4 to 0 step -2:wait %0:next", "wait 4 wait 2 wait 0"),
        ("for %0=2 to 1\nwait %0\nあ\nnext\nwait 9", "wait 9"),
        (
            "for %0=1 to 3\nif %0=2 break\nwait %0\nnext\nwait 9",
            "wait 1 wait 9",
        ),
        (
            "for %0=1 to 2\nfor %1=1 to 2\nwait %0*10+%1\nnext\nnext",
            "wait 11 wait 12 wait 21 wait 22",
        ),
        (
            "for %0=1 to 3\nbreak *a\nnext\n*a\nwait 1:next",
            "wait 1 error: `next` is not allowed here",
        ),
        (
            "for %0=2147483646 to 2147483647:wait 1:next:wait 2",
            "wait 1 wait 1 wait 2",
        ),
        ("break", "error: `break` is not allowed here"),
        ("for %0 1 to 2", "error: expected `=` at byte 27"),
    ]);
}

#[test]
fn calls() {
    check(&[
        ("gosub *a:wait 1\nend\n*a\nwait 2:return", "wait 2 wait 1"),
        (
            "gosub *a:wait 1\nend\n*a\nreturn *b\n*b\nwait 3:return",
            "wait 3 error: `return` is not allowed here",
        ),
        ("return", "error: `return` is not allowed here"),
        ("getparam %0", "error: `getparam` is not allowed here"),
    ]);
    let endless = trace("*a\ngosub *a");
    assert_eq!(endless, "error: the call stack is too large");
}

#[test]
fn user_commands() {
    let run = |sub: &str, body: &str| {
        let script = format!(
            "*define\ndefsub f\ndefsub wait\nluasub l\ngame\n*wait\ngetparam %9:_wait -%9:return\n\
             *f\n{sub}\n*start\n{body}\nend\n"
        );
        let mut vm = start(&script);
        let out = trace_of(&mut vm).replacen("game ", "", 1);
        (out, vm)
    };
    let (out, _) = run("getparam %0,$0:_wait %0:return", "f 3,\"x\":_wait 1");
    assert_eq!(out, "wait 3 wait 1");
    let (out, _) = run("return", "wait 4:l 1,2:_wait 1");
    assert_eq!(out, "wait -4 lua l<1,2> wait 1");

    // One at a time, and by reference.
    let (_, vm) = run("getparam %0:getparam i%1,s%2:return", "f 5,%7,$8");
    assert_eq!([0, 1, 2].map(|n| vm.memory().int(n)), [5, 7, 8]);

    // Fewer arguments than parameters.
    let before = "mov %1,1:mov $1,\"a\"\n";
    let (out, vm) = run("getparam %0,%1,$1:_wait 1:return", &format!("{before}f 5"));
    assert_eq!(
        (out.as_str(), vm.memory().int(1), vm.memory().str(1)),
        ("wait 1", 1, &b"a"[..])
    );
    let (_, vm) = run("getparam2 %0,%1,$1:return", &format!("{before}f 5"));
    assert_eq!((vm.memory().int(1), vm.memory().str(1)), (0, &b""[..]));
}

#[test]
fn text() {
    check(&[
        (
            "mov %0,7:mov $0,\"x\"\nあ%0$0@\nwait 1\n\nい\\",
            "\"あ７x@\" / wait 1 \"い\\\\\" /",
        ),
        ("goto *a\n*a あ\n", "\"あ\" /"),
    ]);
    let script = "*define\npretextgosub *p\ngame\n*p\nwait 1:return\n*start\n[n/v]あ\n";
    let mut vm = start(script);
    let mut out = Vec::new();
    loop {
        let event = vm.run().unwrap();
        match event {
            Event::End => break,
            Event::Pretext(_) => vm.gosub(b"p").unwrap(),
            _ => {}
        }
        out.push(show(&event));
    }
    assert_eq!(out.join(" "), "pretextgosub *p game [n/v] wait 1 \"あ\" /");
}

#[test]
fn a_call_during_text_keeps_the_line_end() {
    let mut vm = start("*define\ngame\n*wait\nclick\nreturn\n*start\nあ@\n");
    assert_eq!(show(&vm.run().unwrap()), "game");
    assert_eq!(show(&vm.run().unwrap()), "\"あ@\"");
    let depth = vm.depth();
    vm.gosub(b"*wait").unwrap();
    assert_eq!(show(&vm.run().unwrap()), "click");
    assert!(vm.depth() > depth);
    assert_eq!(vm.run(), Ok(Event::Newline));
    assert_eq!(vm.depth(), depth);
}

#[test]
fn reset_clears_local_variables() {
    let body = "if %200=1 end\nmov %200,1:mov %1,5:mov $1,\"a\"\nreset";
    let mut vm = start(&format!("*define\ngame\n*start\n{body}\n"));
    assert_eq!(trace_of(&mut vm), "game reset");
    let memory = vm.memory();
    assert_eq!(
        (memory.int(1), memory.str(1), memory.int(200)),
        (0, &b""[..], 1)
    );
}

#[test]
fn host_writes_results() {
    let mut vm = start("*define\ngame\n*start\nbtnwait %3:wait %3\n");
    vm.run().unwrap();
    let Ok(Event::Command {
        name: "btnwait",
        args,
    }) = vm.run()
    else {
        panic!("no btnwait");
    };
    let [ArgValue::Var(target @ VarRef::Int(3))] = args.as_slice() else {
        panic!("{args:?}");
    };
    vm.memory_mut().set_number(target, 0, 8).unwrap();
    assert_eq!(show(&vm.run().unwrap()), "wait 8");
}

#[test]
fn errors_do_not_stop_the_vm() {
    let mut vm =
        start("*define\ngame\n*start\ndiv %0,0:wait 1\nwait\nwait *a\nnosuch 1,2:wait 2\nv12\n");
    let mut out = Vec::new();
    for _ in 0..9 {
        out.push(vm.run().map_or_else(|_| "!".into(), |e| show(&e)));
    }
    assert_eq!(
        out.join(" "),
        "game ! wait 1 wait ! ?nosuch wait 2 v 12 end"
    );
}

#[test]
fn endless_loops_give_control_back() {
    let mut vm = start("*define\ngame\n*start\ngoto *start\n");
    vm.run().unwrap();
    assert_eq!((vm.run(), vm.run()), (Ok(Event::Busy), Ok(Event::Busy)));
}

#[test]
fn evaluating_parts_of_strings() {
    let mut vm = start("*define\nnumalias n,3\nend\n");
    assert_eq!(vm.run(), Ok(Event::End));
    vm.memory_mut().set_int(1, 20);
    vm.memory_mut().set_str(5, b"abc".to_vec()).unwrap();
    assert_eq!(vm.evaluate_int(b"%1+n*2,24;x"), Ok((26, 6)));
    assert_eq!(vm.evaluate_int(b"24;#FFFFFF"), Ok((24, 2)));
    assert_eq!(vm.evaluate_str(b"$5"), Ok((b"abc".to_vec(), 2)));
    assert_eq!(vm.evaluate_int(b""), Ok((0, 0)));
}

#[test]
fn every_line_of_text_begins_with_a_tag() {
    // NScripter 3.07 does this, too.
    let run = |body: &str| {
        let script = format!(
            "*define\npretextgosub *p\ngame\n*p\nwait 1\nえ\nreturn\n*s\nう\nreturn\n*start\n{body}\nend\n"
        );
        let mut vm = start(&script);
        let mut out = Vec::new();
        loop {
            match vm.run().unwrap() {
                Event::End => break,
                Event::Command { .. } | Event::Newline => {}
                Event::Pretext(tag) => {
                    out.push(format!("[{}]", String::from_utf8_lossy(&tag)));
                    vm.gosub(b"p").unwrap();
                }
                Event::Text { text, .. } => out.push(String::from_utf8_lossy(&text).into_owned()),
                other => panic!("{other:?}"),
            }
        }
        out.join("")
    };
    assert_eq!(run("あ\n[a]い\n\nか"), "[]えあ[a]えい[]えか");
    assert_eq!(run("あ\ngosub *s\nい"), "[]えあ[]えう[]えい");
    // A tag alone counts for the next text.
    assert_eq!(run("[a]\nwait 1\nい\nう"), "[a]えい[]えう");
}

#[test]
fn commands_from_outside_the_script() {
    let mut vm =
        start("*define\nluasub l\ndefsub d\ngame\n*start\nwait 1\nwait 2\n*d\nreturn\nend\n");
    assert_eq!(show(&vm.run().unwrap()), "game");
    assert_eq!(show(&vm.run().unwrap()), "wait 1");
    let run = |vm: &mut Vm, source: &str| {
        let source = source.as_bytes().into();
        let mut pos = 0;
        let mut out = Vec::new();
        loop {
            match vm.run_source(&source, &mut pos) {
                Ok(Event::Returned) => break out.join(" "),
                Ok(Event::End) => break "end".into(),
                Ok(event) => out.push(show(&event)),
                Err(e) => out.push(e.to_string()),
            }
        }
    };
    let source = "mov %1,3:if %1=3 wait %1:l 4";
    assert_eq!(run(&mut vm, source), "wait 3 lua l<4>");
    for jump in ["goto *d", "return", "d", "jumpf"] {
        assert!(run(&mut vm, jump).contains("not allowed"), "{jump}");
    }
    assert_eq!(vm.line(), 6);
    assert_eq!(show(&vm.clone().run().unwrap()), "wait 2");
    assert_eq!(run(&mut vm.clone(), "end"), "end");
    assert_eq!(run(&mut vm, "reset"), "reset");
    assert_eq!(show(&vm.run().unwrap()), "wait 1");
}

#[test]
fn what_lua_takes_over() {
    let script = "*define\nluacall Tag\nluacall text0\ngame\n*start\n[a]い%1\nう\nend\n";
    let mut vm = start(script);
    assert_eq!(trace_of(&mut vm), "game [a] \"い%1\" / [] \"う\" /");
    assert!(vm.calls_lua("tag") && !vm.calls_lua("text"));
}
