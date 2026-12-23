// SPDX-License-Identifier: GPL-2.0-or-later

//! Argument shapes, and the notation for them in `data/commands.tsv`.
//!
//! ```text
//! shape    = "-" (no arguments) | "!" (own grammar) | "?" (not known) | form { " | " form }
//! form     = "-" | item { "," item }
//! item     = "[" form "]"        optional group
//!          | "[" form "]..."     group repeated zero or more times
//!          | "<" form ">..."     group repeated one or more times, over several lines
//!          | type { "/" type }   any of these types
//! type     = int str ivar svar var pvar arr label color effect name | "{" word { " " word } "}"
//! ```
//!
//! An optional group includes the comma before it: `int,[int]` is `NUM[,NUM]`.

use std::fmt;

/// One argument, or a group of them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Arg {
    /// Number expression.
    Int,
    /// String expression.
    Str,
    /// `%n` or an array element, as a target or a source.
    IntVar,
    /// `$n`.
    StrVar,
    /// `%n`, `$n` or an array element.
    Var,
    /// A `getparam` target: a variable, or `i%n` / `s%n` for a passed reference.
    ParamVar,
    /// `?n` with fewer indexes than the array has dimensions.
    Array,
    /// `*label`, or a string holding one.
    Label,
    /// `#RRGGBB`, or a string holding one.
    Color,
    /// An effect number, or a number, a duration and an optional mask image.
    Effect,
    /// A bare word that is taken as written, as in `defsub NAME`.
    Name,
    /// One of these bare words.
    Word(Box<[Box<str>]>),
    Either(Box<[Arg]>),
    Optional(Form),
    Repeat(Form),
    /// The choices of a `select`. They can start on the next line, and the comma between two
    /// of them can be at the end of a line or at the start of the next.
    Lines(Form),
}

/// Arguments in order, separated by commas.
pub type Form = Box<[Arg]>;

/// What may follow a command.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Shape {
    /// The alternatives, in the order in which they are tried.
    Forms(Box<[Form]>),
    /// The command has its own grammar, such as `if` and `for`.
    Special,
    /// The command exists in some engine, but its arguments have not been established.
    Unknown,
}

/// Why a shape could not be parsed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShapeError(String);

impl fmt::Display for ShapeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "bad shape near {:?}", self.0)
    }
}

impl std::error::Error for ShapeError {}

impl std::str::FromStr for Shape {
    type Err = ShapeError;

    fn from_str(s: &str) -> Result<Self, ShapeError> {
        match s {
            "!" => Ok(Self::Special),
            "?" => Ok(Self::Unknown),
            _ => s
                .split(" | ")
                .map(|form| {
                    let mut rest = form;
                    let parsed = parse_form(&mut rest)?;
                    if rest.is_empty() {
                        Ok(parsed)
                    } else {
                        Err(ShapeError(rest.into()))
                    }
                })
                .collect::<Result<_, _>>()
                .map(Self::Forms),
        }
    }
}

fn parse_form(rest: &mut &str) -> Result<Form, ShapeError> {
    if let Some(r) = rest.strip_prefix('-') {
        *rest = r;
        return Ok(Box::default());
    }
    let mut items = vec![parse_item(rest)?];
    while let Some(r) = rest.strip_prefix(',') {
        *rest = r;
        items.push(parse_item(rest)?);
    }
    Ok(items.into())
}

fn parse_item(rest: &mut &str) -> Result<Arg, ShapeError> {
    if let Some(r) = rest.strip_prefix('[') {
        *rest = r;
        let form = parse_form(rest)?;
        *rest = rest
            .strip_prefix(']')
            .ok_or_else(|| ShapeError((*rest).into()))?;
        return Ok(match rest.strip_prefix("...") {
            Some(r) => {
                *rest = r;
                Arg::Repeat(form)
            }
            None => Arg::Optional(form),
        });
    }
    if let Some(r) = rest.strip_prefix('<') {
        *rest = r;
        let form = parse_form(rest)?;
        *rest = rest
            .strip_prefix(">...")
            .ok_or_else(|| ShapeError((*rest).into()))?;
        return Ok(Arg::Lines(form));
    }
    let first = parse_type(rest)?;
    let mut all = vec![first];
    while let Some(r) = rest.strip_prefix('/') {
        *rest = r;
        all.push(parse_type(rest)?);
    }
    Ok(if all.len() == 1 {
        all.remove(0)
    } else {
        Arg::Either(all.into())
    })
}

fn parse_type(rest: &mut &str) -> Result<Arg, ShapeError> {
    let err = || ShapeError((*rest).into());
    if let Some(r) = rest.strip_prefix('{') {
        let (words, r) = r.split_once('}').ok_or_else(err)?;
        let valid = |w: &str| !w.is_empty() && w.bytes().all(crate::encoding::is_name_byte);
        if !words.split(' ').all(valid) {
            return Err(err());
        }
        *rest = r;
        return Ok(Arg::Word(words.split(' ').map(Into::into).collect()));
    }
    let end = rest
        .find(|c: char| !c.is_ascii_lowercase())
        .unwrap_or(rest.len());
    let (word, r) = rest.split_at(end);
    let arg = match word {
        "int" => Arg::Int,
        "str" => Arg::Str,
        "ivar" => Arg::IntVar,
        "svar" => Arg::StrVar,
        "var" => Arg::Var,
        "pvar" => Arg::ParamVar,
        "arr" => Arg::Array,
        "label" => Arg::Label,
        "color" => Arg::Color,
        "effect" => Arg::Effect,
        "name" => Arg::Name,
        _ => return Err(err()),
    };
    *rest = r;
    Ok(arg)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_groups_and_alternatives() {
        let shape: Shape = "ivar,int | svar,[str/int,{a b_2}]...,[int,[str]]"
            .parse()
            .unwrap();
        let words = Arg::Word(["a".into(), "b_2".into()].into());
        assert_eq!(
            shape,
            Shape::Forms(
                [
                    [Arg::IntVar, Arg::Int].into(),
                    [
                        Arg::StrVar,
                        Arg::Repeat([Arg::Either([Arg::Str, Arg::Int].into()), words].into()),
                        Arg::Optional([Arg::Int, Arg::Optional([Arg::Str].into())].into()),
                    ]
                    .into(),
                ]
                .into()
            )
        );
        assert_eq!("-".parse(), Ok(Shape::Forms([Form::default()].into())));
        assert_eq!("!".parse(), Ok(Shape::Special));
        let lines = Arg::Lines([Arg::Str].into());
        assert_eq!(
            "<str>...".parse(),
            Ok(Shape::Forms([[lines].into()].into()))
        );
    }

    #[test]
    fn rejects_bad_notation() {
        for bad in [
            "", "num", "int,", "[int", "int]", "{}", "{a", "int int", "int|str", "int/", "<int>",
            "<int...",
        ] {
            assert!(bad.parse::<Shape>().is_err(), "{bad:?}");
        }
    }
}
