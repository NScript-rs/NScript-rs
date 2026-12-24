// SPDX-License-Identifier: GPL-2.0-or-later

//! The interpreter loop and the commands that steer it.
//!
//! Ported from ScriptParser_command.cpp and ONScripter.cpp in ogapee's ONScripter, Copyright
//! (c) 2001-2020 Ogapee.

use std::{
    collections::{BTreeSet, HashMap},
    sync::Arc,
};

use nscript_script::{
    ArgValue, Dialect, Header, IntArg, Labels, Language, Reader, Shape, Source, TextMode, Token,
    VarRef, commands,
};

use crate::{
    Error, Memory, Result,
    calc::{self, Random},
    place::Returns,
    text,
};

/// Steps without an event after which [`Vm::run`] returns [`Event::Busy`].
const MAX_STEPS: u32 = 100_000;
/// Most calls and loops that can be open at once.
const MAX_FRAMES: usize = 1 << 16;

/// Something for the host to do.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Event {
    /// A command with its arguments. `v12` and `dv12` arrive as `v` and `dv` with a number.
    ///
    /// The VM has already acted on `game` (it left the definition section) and `reset` (it
    /// cleared the local variables), and stands at the start of the game.
    Command {
        name: &'static str,
        args: Vec<ArgValue>,
    },
    /// A command that this engine does not know, or one whose arguments have not been
    /// established. Its arguments were skipped.
    Unsupported(Vec<u8>),
    /// A command written in Lua, after `luasub`. The script goes on behind its arguments, which
    /// are given as written, because only the Lua function knows how to read them.
    Lua { name: Vec<u8>, args: Vec<u8> },
    /// Text to display. Variables are expanded and other inline codes are not.
    ///
    /// After `luacall text0` the text is as written.
    Text { text: Vec<u8>, mode: TextMode },
    /// The end of a line that had text on it.
    Newline,
    /// The start of a line of text, after `pretextgosub` or `luacall tag`, with the inside of its
    /// `[tag]`. It is empty if the line has none. The host calls that label or function.
    Pretext(Vec<u8>),
    /// The call that [`Vm::run_subroutine`] waits for is over.
    Returned,
    /// The script ran for a long time without an event. Call [`Vm::run`] again to go on.
    Busy,
    /// The `end` command or the end of the script. Running again gives this again.
    End,
}

#[derive(Clone, Debug)]
pub(crate) enum Frame {
    Call {
        /// Where `return` goes. `getparam` reads the arguments of the call from here and moves
        /// it past them.
        next: usize,
        /// [`Vm::after_text`] at the call.
        after_text: bool,
        /// [`Vm::line_start`] at the call.
        line_start: LineStart,
        /// The call is about the start of a line of text. Text inside has no such calls.
        for_tag: bool,
    },
    Loop {
        /// Start of the loop body.
        body: usize,
        var: i32,
        to: i32,
        step: i32,
    },
}

/// What the host knows of the present line of text, for [`Event::Pretext`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LineStart {
    Unknown,
    /// It got the event. This lasts until there is text, also over the end of a line.
    Told,
    /// There was text on the line.
    Passed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum UserCommand {
    Label,
    Lua,
}

/// What the interpreter loop does after a command.
enum Flow {
    Next,
    Yield(Event),
}

/// A script and its state.
#[derive(Clone, Debug)]
pub struct Vm {
    pub(crate) text: Arc<[u8]>,
    pub(crate) returns: Returns,
    pub(crate) labels: Arc<Labels>,
    header: Header,
    dialect: Dialect,
    memory: Memory,
    random: Random,
    user_commands: HashMap<Vec<u8>, UserCommand>,
    /// What `luacall` named.
    lua_calls: BTreeSet<Vec<u8>>,
    pub(crate) frames: Vec<Frame>,
    pub(crate) pos: usize,
    /// Start of the last token.
    pub(crate) start: usize,
    /// Position after the last `~`, for `jumpb`.
    pub(crate) last_tilde: Option<usize>,
    /// Set by `break`, and by a `for` with nothing to do. Everything up to `next` is skipped.
    pub(crate) leaving_loop: bool,
    /// The last token was text, so a line end belongs to the text.
    pub(crate) after_text: bool,
    pub(crate) line_start: LineStart,
    /// The last event was [`Event::Pretext`].
    at_tag: bool,
    pub(crate) defining: bool,
    pub(crate) ended: bool,
    /// The text is not the script but what [`Vm::run_source`] got.
    is_outside: bool,
}

impl Vm {
    /// Loads a decoded script, ready to run its definition section. `seed` is for `rnd`.
    pub fn new(text: impl Into<Arc<[u8]>>, dialect: Dialect, seed: u64) -> Result<Self> {
        let text = text.into();
        let mut vm = Self {
            labels: Arc::new(Labels::index(&text, dialect.first_label_wins)),
            returns: Returns::new(&text),
            header: Header::parse(&text, dialect.encoding, dialect.header),
            text,
            dialect,
            memory: Memory::default(),
            random: Random::new(seed),
            user_commands: HashMap::new(),
            lua_calls: BTreeSet::new(),
            frames: Vec::new(),
            pos: 0,
            start: 0,
            last_tilde: None,
            leaving_loop: false,
            after_text: false,
            line_start: LineStart::Unknown,
            at_tag: false,
            defining: true,
            ended: false,
            is_outside: false,
        };
        vm.goto(b"define")?;
        Ok(vm)
    }

    pub fn header(&self) -> &Header {
        &self.header
    }

    pub fn memory(&self) -> &Memory {
        &self.memory
    }

    pub fn memory_mut(&mut self) -> &mut Memory {
        &mut self.memory
    }

    /// How the script is read now. Some commands change it.
    pub fn dialect(&self) -> Dialect {
        self.dialect
    }

    /// Line of the last token, counted from 1, for messages.
    pub fn line(&self) -> usize {
        self.labels.line_of(self.start) + 1
    }

    /// Offset of the last token in the script. It identifies text for the read-text log.
    pub fn offset(&self) -> usize {
        self.start
    }

    /// Number of open calls and loops. A host that calls [`Vm::gosub`] can wait with
    /// [`Vm::run_subroutine`] until this is back at its old value.
    pub fn depth(&self) -> usize {
        self.frames.len()
    }

    /// Whether the script goes on with this command after the present subroutine.
    pub fn returns_to(&self, command: &[u8]) -> bool {
        let Some(Frame::Call { next, .. }) = self.frames.last() else {
            return false;
        };
        let text = self.text.get(*next..).unwrap_or_default();
        text.trim_ascii_start().starts_with(command)
    }

    /// Whether the script has a label, given with or without `*`.
    pub fn has_label(&self, label: &[u8]) -> bool {
        let name = label.strip_prefix(b"*").unwrap_or(label);
        self.labels.find(name).is_some()
    }

    /// Goes on at a label, given with or without `*`.
    pub fn goto(&mut self, label: &[u8]) -> Result<()> {
        let name = label.strip_prefix(b"*").unwrap_or(label);
        let target = self
            .labels
            .find(name)
            .ok_or_else(|| Error::NoLabel(name.to_vec()))?;
        self.memory.log_label(name);
        self.pos = target.start;
        self.after_text = false;
        self.line_start = LineStart::Unknown;
        self.ended = false;
        Ok(())
    }

    /// Calls a label. Its `return` goes back to the current position.
    pub fn gosub(&mut self, label: &[u8]) -> Result<()> {
        let frame = Frame::Call {
            next: self.pos,
            after_text: self.after_text,
            line_start: self.line_start,
            for_tag: self.at_tag,
        };
        self.goto(label)?;
        self.push(frame)
    }

    /// Evaluates the number expression that `source` starts with, for expressions inside
    /// strings such as `":s/26,26,0;#FFFFFF"`. Also returns how many bytes it took, without a
    /// comma after it.
    pub fn evaluate_int(&self, source: &[u8]) -> Result<(i32, usize)> {
        let mut reader = Reader::new(source, self.dialect, 0);
        let value = reader.read_int(&self.memory)?.value;
        Ok((value, end_of_argument(source, &reader)))
    }

    /// Evaluates the string expression that `source` starts with, like [`Vm::evaluate_int`].
    pub fn evaluate_str(&self, source: &[u8]) -> Result<(Vec<u8>, usize)> {
        let mut reader = Reader::new(source, self.dialect, 0);
        let value = reader.read_str(&self.memory)?.value;
        Ok((value, end_of_argument(source, &reader)))
    }

    /// Reads the variable that `source` starts with, like [`Vm::evaluate_int`].
    pub fn evaluate_var(&self, source: &[u8]) -> Result<(Option<VarRef>, usize)> {
        let mut reader = Reader::new(source, self.dialect, 0);
        let var = reader.read_var(&self.memory)?;
        Ok((var, end_of_argument(source, &reader)))
    }

    /// Reads the bare word or label that `source` starts with, like [`Vm::evaluate_int`].
    pub fn evaluate_name(&self, source: &[u8]) -> Result<(Vec<u8>, usize)> {
        let mut reader = Reader::new(source, self.dialect, 0);
        let name = reader.read_name(&self.memory)?;
        Ok((name, end_of_argument(source, &reader)))
    }

    /// Whether `luacall` named this, so that a Lua function takes the place of what the engine
    /// does.
    pub fn calls_lua(&self, name: &str) -> bool {
        self.lua_calls.contains(name.as_bytes())
    }

    /// `return`, from outside the script.
    pub fn leave_subroutine(&mut self) -> Result<()> {
        self.return_from_call(&mut Reader::new(b"", self.dialect, 0))
    }

    /// Runs commands that are not in the script, from `pos` in `source` up to the next event.
    /// `pos` moves behind what was carried out. The end is [`Event::Returned`].
    ///
    /// The script itself stays where it is, so commands that jump are errors, except for
    /// `game`, `reset` and `end`.
    pub fn run_source(&mut self, source: &Arc<[u8]>, pos: &mut usize) -> Result<Event> {
        let place = (self.pos, self.start, self.after_text, self.ended);
        let script = std::mem::replace(&mut self.text, Arc::clone(source));
        self.pos = *pos;
        (self.after_text, self.ended) = (false, false);
        self.is_outside = true;
        let result = self.run();
        self.is_outside = false;
        self.text = script;
        let jumped = matches!(
            result,
            Ok(Event::Command {
                name: "game" | "reset",
                ..
            })
        );
        if jumped {
            *pos = source.len();
            return result;
        }
        *pos = self.pos;
        let ends = self.ended;
        (self.pos, self.start, self.after_text, self.ended) = place;
        self.ended |= ends;
        result
    }

    /// Runs up to the next thing that the host must do.
    ///
    /// After an error the VM stands behind the command that failed, so the host can report it
    /// and go on.
    pub fn run(&mut self) -> Result<Event> {
        self.run_to(None)
    }

    /// Like [`Vm::run`], but also stops with [`Event::Returned`] when [`Vm::depth`] goes back
    /// to `depth`, before anything after the call runs.
    pub fn run_subroutine(&mut self, depth: usize) -> Result<Event> {
        self.run_to(Some(depth))
    }

    fn run_to(&mut self, depth: Option<usize>) -> Result<Event> {
        let text = Arc::clone(&self.text);
        for _ in 0..MAX_STEPS {
            if self.ended {
                return Ok(Event::End);
            }
            let mut reader = Reader::new(&text, self.dialect, self.pos);
            let token = reader.next_token();
            self.start = reader.start();
            self.pos = reader.pos();
            let after_text = std::mem::replace(&mut self.after_text, false);
            self.at_tag = false;
            if token == Token::Newline && self.line_start == LineStart::Passed {
                self.line_start = LineStart::Unknown;
            }
            match token {
                Token::End if self.is_outside => return Ok(Event::Returned),
                Token::End => self.ended = true,
                Token::Newline if after_text => return Ok(Event::Newline),
                Token::Newline | Token::Colon | Token::Comment(_) | Token::Unknown(_) => {}
                Token::Tilde => self.last_tilde = Some(self.pos),
                Token::Label(name) => self.memory.log_label(name.of(&text)),
                Token::Command { name, builtin } => {
                    let name = name.of(&text).to_ascii_lowercase();
                    let arguments = reader.clone();
                    match self.command(&name, builtin, &mut reader) {
                        Ok(Flow::Next) => {
                            if depth.is_some_and(|depth| self.frames.len() <= depth) {
                                return Ok(Event::Returned);
                            }
                        }
                        Ok(Flow::Yield(event)) => return Ok(event),
                        Err(e) => {
                            self.skip_command(arguments);
                            return Err(e);
                        }
                    }
                }
                Token::Pretext(_) | Token::Text { .. } if self.leaving_loop => {}
                Token::Pretext(span) => {
                    (self.line_start, self.at_tag) = (LineStart::Told, true);
                    return Ok(Event::Pretext(span.of(&text).to_vec()));
                }
                Token::Text { .. } if self.defining => return Err(Error::TextInDefinitions),
                Token::Text { .. } if self.needs_tag() => {
                    (self.line_start, self.at_tag) = (LineStart::Told, true);
                    self.pos = self.start;
                    return Ok(Event::Pretext(Vec::new()));
                }
                Token::Text { span, mode } => {
                    self.after_text = true;
                    self.line_start = LineStart::Passed;
                    let text = match self.calls_lua("text0") {
                        true => span.of(&text).to_vec(),
                        false => text::expand(&text, span, mode, self.dialect, &mut self.memory)?,
                    };
                    return Ok(Event::Text { text, mode });
                }
            }
        }
        Ok(Event::Busy)
    }

    /// Whether text here is the start of a line that the host should know about first.
    fn needs_tag(&self) -> bool {
        let in_routine = matches!(self.frames.last(), Some(Frame::Call { for_tag: true, .. }));
        self.dialect.pretext_token && self.line_start == LineStart::Unknown && !in_routine
    }

    fn command(&mut self, name: &[u8], builtin: bool, reader: &mut Reader<'_>) -> Result<Flow> {
        if self.leaving_loop && name != b"next" {
            self.skip_command(reader.clone());
            return Ok(Flow::Next);
        }
        if !builtin {
            match self.user_commands.get(name) {
                Some(UserCommand::Label) => {
                    self.forbid_outside("defsub")?;
                    self.gosub(name)?;
                    return Ok(Flow::Next);
                }
                Some(UserCommand::Lua) => {
                    let start = reader.pos();
                    self.skip_command(reader.clone());
                    let args = self.text.get(start..self.pos).unwrap_or_default().to_vec();
                    let name = name.to_vec();
                    return Ok(Flow::Yield(Event::Lua { name, args }));
                }
                None => {}
            }
        }
        if self.control(name, reader)? {
            return Ok(Flow::Next);
        }
        let encoding = self.dialect.encoding;
        if calc::run(name, reader, &mut self.memory, &mut self.random, encoding)? {
            self.pos = reader.pos();
            return Ok(Flow::Next);
        }
        let Some(command) = commands::find(name) else {
            return Ok(self.unsupported(name, reader));
        };
        if matches!(command.shape, Shape::Special) {
            return Ok(self.unsupported(name, reader));
        }
        let args = reader.read_args(&command.shape, &self.memory);
        let args = args.or_else(|error| {
            let short = reader.read_short_args(&command.shape, &self.memory);
            short.map_err(|_| error)
        });
        let Some(mut args) = args? else {
            return Ok(self.unsupported(name, reader));
        };
        self.pos = reader.pos();
        if let Some(number) = attached_number(name, command.name) {
            args.push(ArgValue::Int(IntArg {
                value: number,
                source: Source::Const,
            }));
        }
        match command.name {
            "game" if !self.defining => return Err(Error::Misplaced("game")),
            "game" | "reset" => self.restart()?,
            "end" => {
                self.ended = true;
                return Ok(Flow::Yield(Event::End));
            }
            "pretextgosub" => self.dialect.pretext_token = true,
            "zenkakko" => self.dialect.zenkakko = true,
            "english" => self.dialect.english = true,
            _ => {}
        }
        Ok(Flow::Yield(Event::Command {
            name: command.name,
            args,
        }))
    }

    /// Runs a command that changes the position or defines a command. Returns false if `name`
    /// is not one.
    fn control(&mut self, name: &[u8], reader: &mut Reader<'_>) -> Result<bool> {
        #[rustfmt::skip]
        let jumps = matches!(
            name,
            b"goto" | b"gosub" | b"return" | b"getparam" | b"getparam2" | b"for" | b"next" | b"break" | b"skip"
                | b"tablegoto" | b"tablegoto1" | b"tablegosub" | b"jumpf" | b"jumpb"
        );
        if jumps {
            self.forbid_outside("goto")?;
        }
        match name {
            b"goto" => {
                let label = self.label(reader)?;
                self.goto(&label)?;
            }
            b"gosub" => {
                let label = self.label(reader)?;
                self.pos = reader.pos();
                self.gosub(&label)?;
            }
            b"return" => self.return_from_call(reader)?,
            b"getparam" => self.get_params(reader, false)?,
            b"getparam2" => self.get_params(reader, true)?,
            b"if" | b"notif" => {
                if !reader.read_condition(&self.memory, name == b"notif")? {
                    reader.skip_line();
                }
                self.pos = reader.pos();
            }
            b"for" => self.start_loop(reader)?,
            b"next" => self.next_round()?,
            b"break" => {
                if !matches!(self.frames.last(), Some(Frame::Loop { .. })) {
                    return Err(Error::Misplaced("break"));
                }
                if reader.peek(b"*") {
                    let label = self.label(reader)?;
                    self.goto(&label)?;
                    self.frames.pop();
                } else {
                    self.leaving_loop = true;
                }
            }
            b"skip" => {
                let lines = match reader.read_int(&self.memory)?.value {
                    0 => 1,
                    lines => lines as isize,
                };
                let line = self.labels.line_of(self.start).saturating_add_signed(lines);
                self.pos = self.labels.line_start(line).unwrap_or(self.text.len());
            }
            b"tablegoto" | b"tablegoto1" => {
                let number = reader.read_int(&self.memory)?.value;
                // `tablegoto1` is Ponscripter's, and counts from 1.
                let mut n = i32::from(name == b"tablegoto1");
                while reader.has_more() {
                    let label = self.label(reader)?;
                    if n == number {
                        self.goto(&label)?;
                        return Ok(true);
                    }
                    n += 1;
                }
                self.pos = reader.pos();
            }
            b"tablegosub" => {
                let number = reader.read_int(&self.memory)?.value;
                let mut chosen = None;
                let mut n = 0;
                while reader.has_more() {
                    let label = self.label(reader)?;
                    if n == number {
                        chosen = Some(label);
                    }
                    n += 1;
                }
                // `return` goes behind the whole table.
                self.pos = reader.pos();
                if let Some(label) = chosen {
                    self.gosub(&label)?;
                }
            }
            b"jumpf" => {
                let rest = &self.text[self.pos..];
                let tilde = rest.iter().position(|&b| b == b'~');
                self.pos = tilde.map_or(self.text.len(), |n| self.pos + n);
            }
            b"jumpb" => self.pos = self.last_tilde.ok_or(Error::Misplaced("jumpb"))?,
            b"defsub" | b"luasub" => {
                let kind = if name == b"defsub" {
                    UserCommand::Label
                } else {
                    UserCommand::Lua
                };
                let name = reader.read_name(&self.memory)?;
                // The first definition wins.
                self.user_commands.entry(name).or_insert(kind);
                self.pos = reader.pos();
            }
            b"luacall" => {
                let name = reader.read_name(&self.memory)?;
                self.dialect.pretext_token |= name == b"tag";
                self.lua_calls.insert(name);
                self.pos = reader.pos();
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    fn forbid_outside(&self, what: &'static str) -> Result<()> {
        match self.is_outside {
            true => Err(Error::Misplaced(what)),
            false => Ok(()),
        }
    }

    /// Reads a jump target.
    fn label(&self, reader: &mut Reader<'_>) -> Result<Vec<u8>> {
        let mut label = reader.read_str(&self.memory)?.value;
        if label.first() != Some(&b'*') {
            return Err(Error::NoLabel(label));
        }
        Ok(label.split_off(1))
    }

    fn push(&mut self, frame: Frame) -> Result<()> {
        if self.frames.len() == MAX_FRAMES {
            return Err(Error::TooLarge("the call stack"));
        }
        self.frames.push(frame);
        Ok(())
    }

    fn return_from_call(&mut self, reader: &mut Reader<'_>) -> Result<()> {
        let Some(&Frame::Call {
            next,
            after_text,
            line_start,
            ..
        }) = self.frames.last()
        else {
            return Err(Error::Misplaced("return"));
        };
        if reader.peek(b"*") || reader.peek(b"$") {
            let label = self.label(reader)?;
            self.goto(&label)?;
        } else {
            self.pos = next;
            (self.after_text, self.line_start) = (after_text, line_start);
        }
        self.frames.pop();
        Ok(())
    }

    /// Copies the arguments of the call into variables.
    ///
    /// If the call has fewer arguments, the variables left over keep their values, or are
    /// cleared if `clear` is set. Further arguments stay for the next `getparam`.
    fn get_params(&mut self, reader: &mut Reader<'_>, clear: bool) -> Result<()> {
        let Some(&Frame::Call {
            next,
            after_text,
            line_start,
            for_tag,
        }) = self.frames.last()
        else {
            return Err(Error::Misplaced("getparam"));
        };
        let text = Arc::clone(&self.text);
        let mut caller = Reader::new(&text, self.dialect, next);
        let mut has_value = true;
        while let Some((target, by_ref)) = reader.read_param(&self.memory)? {
            match target {
                _ if !has_value && !clear => {}
                VarRef::Str(n) if !by_ref => {
                    let value = match has_value {
                        true => caller.read_str(&self.memory)?.value,
                        false => Vec::new(),
                    };
                    self.memory.set_str(n, value)?;
                }
                target => {
                    // `s%n` and `i%n` name a number variable that receives a variable number.
                    let value = match (has_value, by_ref) {
                        (false, _) => 0,
                        (true, false) => caller.read_int(&self.memory)?.value,
                        (true, true) => match caller.read_var(&self.memory)? {
                            Some(VarRef::Int(n) | VarRef::Str(n) | VarRef::Array { n, .. }) => n,
                            None => 0,
                        },
                    };
                    self.memory.set_number(&target, 0, value)?;
                }
            }
            has_value = has_value && caller.has_more();
            if !reader.has_more() {
                break;
            }
        }
        self.pos = reader.pos();
        self.frames.pop();
        self.push(Frame::Call {
            next: caller.pos(),
            after_text,
            line_start,
            for_tag,
        })
    }

    fn start_loop(&mut self, reader: &mut Reader<'_>) -> Result<()> {
        let expected = |what, at| Error::Script(nscript_script::Error::Expected { what, at });
        let Some(VarRef::Int(var)) = reader.read_var(&self.memory)? else {
            return Err(expected("a number variable", reader.start()));
        };
        if !reader.eat(b"=") {
            return Err(expected("`=`", reader.pos()));
        }
        let from = reader.read_int(&self.memory)?.value;
        self.memory.set_int(var, from);
        if !reader.eat(b"to") {
            return Err(expected("`to`", reader.pos()));
        }
        let to = reader.read_int(&self.memory)?.value;
        let step = match reader.eat(b"step") {
            true => reader.read_int(&self.memory)?.value,
            false => 1,
        };
        self.pos = reader.pos();
        self.push(Frame::Loop {
            body: self.pos,
            var,
            to,
            step,
        })?;
        self.leaving_loop = is_past(from, to, step);
        Ok(())
    }

    fn next_round(&mut self) -> Result<()> {
        let Some(&Frame::Loop {
            body,
            var,
            to,
            step,
        }) = self.frames.last()
        else {
            self.leaving_loop = false;
            return Err(Error::Misplaced("next"));
        };
        let mut done = std::mem::replace(&mut self.leaving_loop, false);
        if !done {
            let next = nscript_script::Env::int(&self.memory, var).checked_add(step);
            if let Some(next) = next {
                self.memory.set_int(var, next);
            }
            let value = nscript_script::Env::int(&self.memory, var);
            done = next.is_none() || is_past(value, to, step);
        }
        if done {
            self.frames.pop();
        } else {
            self.pos = body;
        }
        Ok(())
    }

    /// `definereset`: goes back to the definition section with nothing defined.
    pub fn define_again(&mut self) -> Result<()> {
        self.defining = true;
        self.frames.clear();
        self.user_commands.clear();
        self.lua_calls.clear();
        self.leaving_loop = false;
        self.last_tilde = None;
        self.memory.forget();
        self.goto(b"define")
    }

    /// `showlangjp` and `showlangen`: which lines of a script for two languages are read.
    /// Dialects without such lines stay as they are.
    pub fn set_language(&mut self, language: Language) {
        if self.dialect.language.is_some() {
            self.dialect.language = Some(language);
        }
    }

    /// Goes to the start of the game with the local variables cleared.
    pub fn restart(&mut self) -> Result<()> {
        self.defining = false;
        self.frames.clear();
        self.leaving_loop = false;
        self.last_tilde = None;
        let end = i32::try_from(self.header.global_start).unwrap_or(i32::MAX);
        self.memory.clear_below(end);
        self.goto(b"start")
    }

    fn unsupported(&mut self, name: &[u8], reader: &Reader<'_>) -> Flow {
        self.skip_command(reader.clone());
        Flow::Yield(Event::Unsupported(name.to_vec()))
    }

    /// Moves behind the arguments that `reader` stands at.
    fn skip_command(&mut self, mut reader: Reader<'_>) {
        reader.skip_command();
        self.pos = reader.pos();
    }
}

/// Whether a loop variable is behind the last value of the loop. A loop with a step of 0 never
/// ends by itself.
fn is_past(value: i32, to: i32, step: i32) -> bool {
    (step > 0 && value > to) || (step < 0 && value < to)
}

/// The number in `v12` and `dv12`, which are found as `command`.
fn attached_number(name: &[u8], command: &str) -> Option<i32> {
    let digits = name.strip_prefix(command.as_bytes())?;
    std::str::from_utf8(digits).ok()?.parse().ok()
}

/// Where the first argument in `source` ends, which `reader` has just read.
fn end_of_argument(source: &[u8], reader: &Reader<'_>) -> usize {
    let read = &source[..reader.pos()];
    let comma = reader
        .has_more()
        .then(|| read.iter().rposition(|&b| b == b','));
    comma.flatten().unwrap_or(read.len())
}
