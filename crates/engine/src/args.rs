// SPDX-License-Identifier: GPL-2.0-or-later

use nscript_script::{ArgValue, VarRef};

/// The arguments of a command. The command table has already checked their types, so a missing
/// one here is an optional one.
#[derive(Clone, Copy)]
pub(crate) struct Args<'a>(pub &'a [ArgValue]);

impl<'a> Args<'a> {
    pub fn len(self) -> usize {
        self.0.len()
    }

    pub fn find_int(self, i: usize) -> Option<i32> {
        match self.0.get(i) {
            Some(ArgValue::Int(int)) => Some(int.value),
            _ => None,
        }
    }

    /// A number, or 0.
    pub fn int(self, i: usize) -> i32 {
        self.find_int(i).unwrap_or(0)
    }

    /// Ponscripter's ranges: with more than `count` arguments, the first two are the first and
    /// last sprite. Returns them and the arguments after them. Otherwise both are the same.
    pub fn range(self, count: usize) -> (i32, i32, Self) {
        let (first, second) = (self.int(0), self.int(1));
        if self.len() > count {
            (first.min(second), first.max(second), Self(&self.0[2..]))
        } else {
            (first, first, Self(self.0.get(1..).unwrap_or_default()))
        }
    }

    /// A string or a bare word, or nothing.
    pub fn bytes(self, i: usize) -> &'a [u8] {
        match self.0.get(i) {
            Some(ArgValue::Str(s)) => &s.value,
            Some(ArgValue::Name(name) | ArgValue::Label(name)) => name,
            _ => b"",
        }
    }

    /// Whether the argument is this bare word.
    pub fn is_word(self, i: usize, word: &[u8]) -> bool {
        matches!(self.0.get(i), Some(ArgValue::Name(name)) if name == word)
    }

    pub fn color(self, i: usize) -> Option<[u8; 3]> {
        match self.0.get(i) {
            Some(ArgValue::Color(color)) => Some(*color),
            _ => None,
        }
    }

    pub fn target(self, i: usize) -> Option<&'a VarRef> {
        match self.0.get(i) {
            Some(ArgValue::Var(var)) => Some(var),
            _ => None,
        }
    }
}
