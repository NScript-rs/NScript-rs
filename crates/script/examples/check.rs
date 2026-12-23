// SPDX-License-Identifier: GPL-2.0-or-later

//! Reads a game's whole script without running it, and lists the commands that this crate does
//! not know or whose arguments do not fit the command table.
//!
//! `cargo run -p nscript-script --example check -- <game directory> [ons|en|pons]`
//!
//! The script is read twice, because many scripts use names above the place that defines them.
//!
//! A clean result does not prove that a script is read correctly. Variables have no values
//! here, and user commands are skipped.

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    env,
    error::Error,
    process::ExitCode,
};

use nscript_formats::{GameDir, ScriptOptions};
use nscript_script::{
    ArgValue, Dialect, Encoding, Env, Header, Labels, Reader, Result, Shape, Token, commands,
};

/// Aliases and user commands found so far. Every variable is 0, or a string that also passes
/// for a label.
#[derive(Default)]
struct Names {
    numbers: HashMap<Vec<u8>, i32>,
    strings: HashMap<Vec<u8>, Vec<u8>>,
    commands: HashSet<Vec<u8>>,
}

impl Env for Names {
    fn int(&self, _: i32) -> i32 {
        0
    }
    fn str(&self, _: i32) -> &[u8] {
        b"*variable"
    }
    fn array(&self, _: i32, _: &[i32]) -> Option<i32> {
        Some(0)
    }
    fn num_alias(&self, name: &[u8]) -> Option<i32> {
        self.numbers.get(name).copied()
    }
    fn str_alias(&self, name: &[u8]) -> Option<&[u8]> {
        self.strings.get(name).map(Vec::as_slice)
    }
    fn file_viewed(&self, _: &[u8]) -> bool {
        false
    }
    fn label_visited(&self, _: &[u8]) -> bool {
        false
    }
}

fn main() -> std::result::Result<ExitCode, Box<dyn Error>> {
    let mut args = env::args().skip(1);
    let Some(root) = args.next() else {
        eprintln!("usage: check <game directory> [ons|en|pons]");
        return Ok(ExitCode::from(2));
    };
    let make_dialect = match args.next().as_deref() {
        None | Some("ons") => Dialect::onscripter,
        Some("en") => Dialect::onscripter_en,
        Some("pons") => Dialect::ponscripter,
        Some(other) => return Err(format!("unknown dialect {other}").into()),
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
    let dialect = make_dialect(encoding);
    let text = &script.bytes;

    let header = Header::parse(text, encoding, dialect.header);
    let labels = Labels::index(text, dialect.first_label_wins);
    println!("{header:?}");
    println!("{} labels", labels.all().len());

    let mut names = Names::default();
    let mut reader = Reader::new(text, dialect, 0);
    loop {
        match reader.next_token() {
            Token::End => break,
            Token::Command { name, builtin } => {
                let name = name.of(text).to_ascii_lowercase();
                _ = command(&mut reader, &mut names, &name, builtin);
            }
            _ => {}
        }
    }

    let mut reader = Reader::new(text, dialect, 0);
    let mut counts = BTreeMap::<&str, usize>::new();
    let mut problems = 0;
    let mut after_arguments = false;
    loop {
        let token = reader.next_token();
        let start = reader.start();
        let kind = match token {
            Token::End => break,
            Token::Command { .. } => "commands",
            Token::Text { .. } => "text",
            Token::Label(_) => "labels",
            Token::Comment(_) => "comments",
            Token::Unknown(_) => "unknown characters",
            _ => "separators",
        };
        *counts.entry(kind).or_default() += 1;
        let leftover = std::mem::take(&mut after_arguments);
        let problem = match token {
            Token::Text { .. } if leftover => Some("text directly after arguments".into()),
            Token::Command { name, builtin } => {
                let name = name.of(text).to_ascii_lowercase();
                after_arguments = !matches!(name.as_slice(), b"if" | b"notif");
                command(&mut reader, &mut names, &name, builtin).err()
            }
            Token::Unknown(_) => Some("stray character".into()),
            _ => None,
        };
        if let Some(problem) = problem {
            problems += 1;
            let line = labels.line_of(start);
            let begin = labels.line_start(line).unwrap_or(0);
            let end = labels.line_start(line + 1).unwrap_or(text.len());
            let (shown, _) = script_text(encoding, &text[begin..end]);
            println!("line {}: {problem}: {}", line + 1, shown.trim_end());
        }
    }
    println!("{counts:?}, {problems} problems");
    Ok(if problems == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

fn script_text(encoding: Encoding, bytes: &[u8]) -> (std::borrow::Cow<'_, str>, bool) {
    let encoding = match encoding {
        Encoding::ShiftJis => encoding_rs::SHIFT_JIS,
        Encoding::Gbk => encoding_rs::GBK,
        Encoding::Utf8 => encoding_rs::UTF_8,
    };
    encoding.decode_without_bom_handling(bytes)
}

/// Reads the arguments of one command. On an error the rest of the command is skipped.
fn command(
    reader: &mut Reader<'_>,
    names: &mut Names,
    name: &[u8],
    builtin: bool,
) -> std::result::Result<(), String> {
    if !builtin && names.commands.contains(name) {
        reader.skip_command();
        return Ok(());
    }
    let start = reader.clone();
    let Some(command) = commands::find(name) else {
        reader.skip_command();
        return Err("unknown command".into());
    };
    let result = match (&command.shape, name) {
        (Shape::Special, b"if" | b"notif") => condition(reader, names),
        (Shape::Special, b"for") => for_loop(reader, names),
        (Shape::Special, b"dim") => reader.read_var(names).map(drop),
        (Shape::Special | Shape::Unknown, _) => {
            reader.skip_command();
            Ok(())
        }
        (shape, _) => reader.read_args(shape, names).map(|values| {
            define(names, name, values.unwrap_or_default());
        }),
    };
    result.map_err(|e| {
        *reader = start;
        reader.skip_command();
        e.to_string()
    })
}

fn condition(reader: &mut Reader<'_>, names: &Names) -> Result<()> {
    // A false part ends the reading early, so go on until no part is left.
    while !reader.read_condition(names, false)? && reader.peek(b"&") {
        while reader.eat(b"&") {}
    }
    Ok(())
}

fn for_loop(reader: &mut Reader<'_>, names: &Names) -> Result<()> {
    let missing = |what, reader: &Reader<'_>| nscript_script::Error::Expected {
        what,
        at: reader.pos(),
    };
    reader.read_var(names)?;
    if !reader.eat(b"=") {
        return Err(missing("`=`", reader));
    }
    reader.read_int(names)?;
    if !reader.eat(b"to") {
        return Err(missing("`to`", reader));
    }
    reader.read_int(names)?;
    if reader.eat(b"step") {
        reader.read_int(names)?;
    }
    Ok(())
}

/// Records the names that a definition command creates.
fn define(names: &mut Names, command: &[u8], values: Vec<ArgValue>) {
    let mut values = values.into_iter();
    let (first, second) = (values.next(), values.next());
    match (command, first, second) {
        (b"numalias", Some(ArgValue::Name(name)), Some(ArgValue::Int(value))) => {
            names.numbers.insert(name, value.value);
        }
        (b"stralias", Some(ArgValue::Name(name)), Some(ArgValue::Str(value))) => {
            names.strings.insert(name, value.value);
        }
        (b"defsub" | b"luasub", Some(ArgValue::Name(name)), _) => {
            names.commands.insert(name);
        }
        _ => {}
    }
}
