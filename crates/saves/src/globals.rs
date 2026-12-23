// SPDX-License-Identifier: GPL-2.0-or-later
// Ported from ONScripter (ScriptParser.cpp), Copyright (c) 2001-2020 Ogapee. All rights reserved.

//! Global variables: a number and a string for each, from the global border to the last variable.

use crate::bytes::{Reader, put_int, put_string};
use crate::{Result, Variable};

/// Reads every variable in the file. The first is the one numbered by the game's global border.
pub fn read_globals(data: &[u8]) -> Result<Vec<Variable>> {
    let mut reader = Reader::new(data);
    let mut variables = Vec::new();
    while !reader.rest().is_empty() {
        variables.push((reader.int()?, reader.string()?));
    }
    Ok(variables)
}

pub fn write_globals(variables: &[Variable]) -> Vec<u8> {
    let mut out = Vec::new();
    for (number, string) in variables {
        put_int(&mut out, *number);
        put_string(&mut out, string);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let variables = vec![
            (0, Vec::new()),
            (-5, b"a\x82\xa0".to_vec()),
            (i32::MAX, b"x".to_vec()),
        ];
        let data = write_globals(&variables);
        assert_eq!(read_globals(&data).unwrap(), variables);
        for end in 0..data.len() {
            if let Ok(read) = read_globals(&data[..end]) {
                assert_eq!(write_globals(&read), data[..end]);
            }
        }
    }
}
