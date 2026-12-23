// SPDX-License-Identifier: GPL-2.0-or-later

//! Every command known from the manuals and the open engines.
//!
//! The data is in `data/commands.tsv`. Its columns are the name, where the command is allowed
//! (`D` definition block, `P` program block, `B` both, `-` not documented), the engines that
//! have it, its category in the manual, and its argument shape in the notation of
//! [`Shape`](crate::Shape).

use std::{collections::HashMap, sync::LazyLock};

use crate::Shape;

/// A set of engines.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Engines(u16);

impl Engines {
    pub const NSCRIPTER: Self = Self(1);
    pub const OGAPEE: Self = Self(1 << 1);
    pub const INSANI: Self = Self(1 << 2);
    pub const EN: Self = Self(1 << 3);
    pub const PONSCRIPTER: Self = Self(1 << 4);
    pub const PONSCRIPTER_07TH: Self = Self(1 << 5);
    pub const RU: Self = Self(1 << 6);
    pub const JH: Self = Self(1 << 7);
    pub const YURI: Self = Self(1 << 8);
    pub const ZERO: Self = Self(1 << 9);
    pub const ONSLAUGHT: Self = Self(1 << 10);
    pub const LONS: Self = Self(1 << 11);

    /// Short names used in the data file.
    const CODES: [(&'static str, Self); 12] = [
        ("nscr", Self::NSCRIPTER),
        ("ogapee", Self::OGAPEE),
        ("insani", Self::INSANI),
        ("en", Self::EN),
        ("pons", Self::PONSCRIPTER),
        ("07th", Self::PONSCRIPTER_07TH),
        ("ru", Self::RU),
        ("jh", Self::JH),
        ("yuri", Self::YURI),
        ("zero", Self::ZERO),
        ("onslaught", Self::ONSLAUGHT),
        ("lons", Self::LONS),
    ];

    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    pub const fn intersects(self, other: Self) -> bool {
        self.0 & other.0 != 0
    }

    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    fn parse(codes: &str) -> Option<Self> {
        if codes == "-" {
            return Some(Self::default());
        }
        codes.split(',').try_fold(Self::default(), |set, code| {
            let (_, engine) = Self::CODES.iter().find(|(name, _)| *name == code)?;
            Some(set.union(*engine))
        })
    }
}

/// The part of the script in which the manual allows a command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Block {
    Definition,
    Program,
    Both,
    Undocumented,
}

#[derive(Debug)]
pub struct Command {
    /// Lower case, without a leading `_`.
    pub name: &'static str,
    pub block: Block,
    /// Engines whose manual or source has the command. It may still be a stub there.
    pub engines: Engines,
    /// The manual's category, or `""`.
    pub category: &'static str,
    pub shape: Shape,
}

struct Table {
    commands: Vec<Command>,
    by_name: HashMap<&'static str, usize>,
}

static TABLE: LazyLock<Table> = LazyLock::new(|| {
    let commands: Vec<_> = include_str!("../data/commands.tsv")
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| parse_row(line).unwrap_or_else(|| panic!("bad row in commands.tsv: {line}")))
        .collect();
    let by_name = commands
        .iter()
        .enumerate()
        .map(|(i, c)| (c.name, i))
        .collect();
    Table { commands, by_name }
});

fn parse_row(line: &'static str) -> Option<Command> {
    let mut columns = line.split('\t');
    let command = Command {
        name: columns.next()?,
        block: match columns.next()? {
            "D" => Block::Definition,
            "P" => Block::Program,
            "B" => Block::Both,
            "-" => Block::Undocumented,
            _ => return None,
        },
        engines: Engines::parse(columns.next()?)?,
        category: columns.next()?,
        shape: columns.next()?.parse().ok()?,
    };
    columns.next().is_none().then_some(command)
}

/// All commands, sorted by name.
pub fn all() -> &'static [Command] {
    &TABLE.commands
}

/// Finds a command by its lower-case name, without the leading `_` that forces a built-in.
///
/// `v12` and `dv12` are the commands `v` and `dv` with the number attached, so they are found
/// under those names.
pub fn find(name: &[u8]) -> Option<&'static Command> {
    let name = std::str::from_utf8(name).ok()?;
    let index = TABLE.by_name.get(name).or_else(|| {
        let digits = name.strip_prefix("dv").or_else(|| name.strip_prefix('v'))?;
        if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        TABLE.by_name.get(&name[..name.len() - digits.len()])
    })?;
    Some(&TABLE.commands[*index])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_is_well_formed() {
        assert!(all().len() > 700);
        for pair in all().windows(2) {
            assert!(
                pair[0].name < pair[1].name,
                "{} is out of order",
                pair[1].name
            );
        }
        for command in all() {
            assert!(
                command.name.bytes().all(crate::encoding::is_name_byte),
                "{}",
                command.name
            );
            assert!(!command.engines.is_empty(), "{}", command.name);
        }
    }

    #[test]
    fn finds_commands() {
        let name = |text: &[u8]| find(text).map(|c| c.name);
        assert_eq!(name(b"mov"), Some("mov"));
        assert_eq!(name(b"v12"), Some("v"));
        assert_eq!(name(b"dv7"), Some("dv"));
        assert_eq!(name(b"mov3"), Some("mov3"));
        assert_eq!(name(b"vx1"), None);
        assert_eq!(name(b"nope"), None);
        assert_eq!(name(b"\xff"), None);
        assert_eq!(find(b"if").map(|c| &c.shape), Some(&Shape::Special));
        let ld = find(b"ld").unwrap();
        assert!(ld.engines.intersects(Engines::NSCRIPTER) && ld.block == Block::Program);
    }
}
