// SPDX-License-Identifier: GPL-2.0-or-later

//! Runs a game's script without graphics or sound and prints what it asks for.
//!
//! `cargo run -p nscript-vm --example trace -- <game directory> [ons|en|pons] [choices]`
//!
//! There is no player and no clock. Commands that wait return at once. `choices` is a list of
//! numbers with commas between them. Each `select`, `btnwait` and similar command takes the
//! next one, and 1 when the list is used up. The trace stops after 100,000 events.

use std::{env, error::Error, process::ExitCode};

use nscript_formats::{GameDir, ScriptOptions};
use nscript_script::{ArgValue, Dialect, Encoding};
use nscript_vm::{Event, Vm};

const MAX_EVENTS: usize = 100_000;

fn main() -> Result<ExitCode, Box<dyn Error>> {
    let mut args = env::args().skip(1);
    let Some(root) = args.next() else {
        eprintln!("usage: trace <game directory> [ons|en|pons] [choices]");
        return Ok(ExitCode::from(2));
    };
    let make_dialect = match args.next().as_deref() {
        None | Some("ons") => Dialect::onscripter,
        Some("en") => Dialect::onscripter_en,
        Some("pons") => Dialect::ponscripter,
        Some(other) => return Err(format!("unknown dialect {other}").into()),
    };
    let choices: Vec<i32> = match args.next() {
        Some(list) => list.split(',').map(str::parse).collect::<Result<_, _>>()?,
        None => Vec::new(),
    };
    let options = ScriptOptions {
        prefer_utf8: true,
        ..Default::default()
    };
    let script = GameDir::new(root, encoding_rs::SHIFT_JIS).load_script(None, &options)?;
    let encoding = if script.declared_utf8 {
        Encoding::Utf8
    } else {
        Encoding::detect(&script.bytes)
    };
    let decoder = match encoding {
        Encoding::ShiftJis => encoding_rs::SHIFT_JIS,
        Encoding::Gbk => encoding_rs::GBK,
        Encoding::Utf8 => encoding_rs::UTF_8,
    };
    let show = |bytes: &[u8]| decoder.decode_without_bom_handling(bytes).0.into_owned();

    let mut vm = Vm::new(script.bytes, make_dialect(encoding), 1)?;
    let mut choices = choices.into_iter();
    let mut pretext = None;
    let mut errors = 0;
    for _ in 0..MAX_EVENTS {
        let event = vm.run();
        let line = vm.line();
        match event {
            Ok(Event::End) => {
                println!("{line}: end, {errors} errors");
                return Ok(if errors == 0 {
                    ExitCode::SUCCESS
                } else {
                    ExitCode::FAILURE
                });
            }
            Ok(Event::Busy) => {
                println!("{line}: stopped, a loop without events");
                return Ok(ExitCode::FAILURE);
            }
            Ok(Event::Command { name, args }) => {
                let shown: Vec<_> = args.iter().map(|arg| show_arg(arg, &show)).collect();
                println!("{line}: {name} {}", shown.join(", "));
                if name == "pretextgosub" {
                    pretext = args.first().cloned();
                }
                answer(&mut vm, name, &args, &mut choices)?;
            }
            Ok(Event::Text { text, .. }) => println!("{line}: text {}", show(&text)),
            Ok(Event::Pretext(tag)) => {
                println!("{line}: tag {}", show(&tag));
                if let Some(ArgValue::Label(label)) = &pretext {
                    vm.gosub(label)?;
                }
            }
            Ok(Event::Unsupported(name)) => {
                errors += 1;
                println!("{line}: unsupported command {}", show(&name));
            }
            Ok(_) => {}
            Err(e) => {
                errors += 1;
                println!("{line}: error: {e}");
            }
        }
    }
    println!("stopped after {MAX_EVENTS} events, {errors} errors");
    Ok(ExitCode::SUCCESS)
}

fn show_arg(arg: &ArgValue, show: &dyn Fn(&[u8]) -> String) -> String {
    match arg {
        ArgValue::Int(i) => i.value.to_string(),
        ArgValue::Str(s) => format!("\"{}\"", show(&s.value)),
        ArgValue::Label(name) => format!("*{}", show(name)),
        ArgValue::Name(name) => show(name),
        ArgValue::Color([r, g, b]) => format!("#{r:02x}{g:02x}{b:02x}"),
        other => format!("{other:?}"),
    }
}

/// Plays the part of the player for commands that need an answer.
fn answer(
    vm: &mut Vm,
    name: &str,
    args: &[ArgValue],
    choices: &mut dyn Iterator<Item = i32>,
) -> nscript_vm::Result<()> {
    let labels = args.iter().filter_map(|arg| match arg {
        ArgValue::Label(label) => Some(label),
        _ => None,
    });
    let labels: Vec<_> = labels.collect();
    match name {
        "select" | "csel" | "selgosub" if !labels.is_empty() => {
            let choice = usize::try_from(choices.next().unwrap_or(1)).unwrap_or(1);
            let label = labels[choice.clamp(1, labels.len()) - 1];
            println!("    chose *{}", String::from_utf8_lossy(label));
            if name == "selgosub" {
                vm.gosub(label)?;
            } else {
                vm.goto(label)?;
            }
        }
        "btnwait" | "btnwait2" | "textbtnwait" | "selnum" => {
            if let Some(ArgValue::Var(target)) = args.first() {
                let choice = choices.next().unwrap_or(1);
                println!("    answered {choice}");
                vm.memory_mut().set_number(target, 0, choice)?;
            }
        }
        _ => {}
    }
    Ok(())
}
