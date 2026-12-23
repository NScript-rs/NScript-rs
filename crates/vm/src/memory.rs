// SPDX-License-Identifier: GPL-2.0-or-later

//! Variables, aliases and logs.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use nscript_script::{Env, VarRef};

use crate::{Error, Result};

/// Longest string that a variable can hold, in bytes. `add $0,$0` in a loop must not use up
/// all memory.
const MAX_STRING: usize = 1 << 20;
/// Most array elements in total.
const MAX_ELEMENTS: usize = 1 << 24;

#[derive(Clone, Copy, Debug, Default)]
struct Number {
    value: i32,
    /// Lowest and highest value, set by `intlimit`.
    limits: Option<(i32, i32)>,
}

#[derive(Clone, Debug)]
struct Array {
    /// Number of elements in each dimension.
    dims: Vec<usize>,
    data: Vec<i32>,
}

/// Everything that a script can read and write.
#[derive(Clone, Debug, Default)]
pub struct Memory {
    numbers: BTreeMap<i32, Number>,
    strings: BTreeMap<i32, Vec<u8>>,
    arrays: BTreeMap<i32, Array>,
    /// Keys of `arrays` in the order of their declarations.
    array_order: Vec<i32>,
    num_aliases: HashMap<Vec<u8>, i32>,
    str_aliases: HashMap<Vec<u8>, Vec<u8>>,
    files: BTreeSet<Vec<u8>>,
    labels: BTreeSet<Vec<u8>>,
}

impl Memory {
    /// Sets `%n`, within its limits.
    pub fn set_int(&mut self, n: i32, value: i32) {
        let number = self.numbers.entry(n).or_default();
        number.value = match number.limits {
            Some((low, _)) if value < low => low,
            Some((_, high)) if value > high => high,
            _ => value,
        };
    }

    /// Sets `$n`.
    pub fn set_str(&mut self, n: i32, value: Vec<u8>) -> Result<()> {
        if value.len() > MAX_STRING {
            return Err(Error::TooLarge("a string"));
        }
        self.strings.insert(n, value);
        Ok(())
    }

    /// Sets a number variable or array element. `offset` moves to a later variable, or to a
    /// later element in the last dimension, as `mov3` needs.
    ///
    /// A string variable is left alone.
    pub fn set_number(&mut self, target: &VarRef, offset: i32, value: i32) -> Result<()> {
        match target {
            VarRef::Int(n) => self.set_int(n.wrapping_add(offset), value),
            VarRef::Array { n, indexes } => {
                let array = self.arrays.get_mut(n);
                let element = array.and_then(|a| {
                    let i = a.position(indexes, offset)?;
                    a.data.get_mut(i)
                });
                *element.ok_or(Error::BadArrayAccess(*n))? = value;
            }
            VarRef::Str(_) => {}
        }
        Ok(())
    }

    /// Value of a number variable or array element, or 0 for a string variable.
    pub fn number(&self, var: &VarRef) -> Result<i32> {
        match var {
            VarRef::Int(n) => Ok(self.int(*n)),
            VarRef::Array { n, indexes } => {
                self.array(*n, indexes).ok_or(Error::BadArrayAccess(*n))
            }
            VarRef::Str(_) => Ok(0),
        }
    }

    /// Number of elements from `target` to the end of the last dimension, or 1 for a variable.
    pub(crate) fn elements_from(&self, target: &VarRef) -> i32 {
        let VarRef::Array { n, indexes } = target else {
            return 1;
        };
        let dims = self.arrays.get(n).map_or(&[][..], |a| &a.dims);
        let Some((&length, outer)) = dims.split_last() else {
            // Writing to it then reports the error.
            return 1;
        };
        let first = indexes.get(outer.len()).copied().unwrap_or(0);
        i32::try_from(length)
            .unwrap_or(i32::MAX)
            .saturating_sub(first)
            .max(1)
    }

    pub fn set_limits(&mut self, n: i32, low: i32, high: i32) {
        self.numbers.entry(n).or_default().limits = Some((low, high));
    }

    /// Declares `?n`. `highest` holds the highest index of each dimension, as `dim` takes them.
    pub fn declare(&mut self, n: i32, highest: &[i32]) -> Result<()> {
        let too_large = Error::TooLarge("an array");
        let mut size = 1usize;
        let mut dims = Vec::new();
        for &index in highest {
            let dim = usize::try_from(index).map_err(|_| Error::BadArrayAccess(n))?;
            let dim = dim.checked_add(1).ok_or(too_large.clone())?;
            size = size.checked_mul(dim).ok_or(too_large.clone())?;
            dims.push(dim);
        }
        self.arrays.remove(&n);
        self.array_order.retain(|&other| other != n);
        let used: usize = self.arrays.values().map(|a| a.data.len()).sum();
        if size > MAX_ELEMENTS - used {
            return Err(too_large);
        }
        self.array_order.push(n);
        self.arrays.insert(
            n,
            Array {
                dims,
                data: vec![0; size],
            },
        );
        Ok(())
    }

    /// All elements of all arrays, in the order of their declarations.
    pub fn array_elements(&self) -> impl Iterator<Item = i32> {
        let arrays = self.array_order.iter().filter_map(|n| self.arrays.get(n));
        arrays.flat_map(|array| array.data.iter().copied())
    }

    /// Sets the elements that [`Memory::array_elements`] gives. Missing ones become 0.
    pub fn set_array_elements(&mut self, elements: &[i32]) {
        let mut elements = elements.iter().copied();
        for n in &self.array_order {
            if let Some(array) = self.arrays.get_mut(n) {
                array.data.fill_with(|| elements.next().unwrap_or(0));
            }
        }
    }

    pub fn logged_files(&self) -> impl Iterator<Item = &[u8]> {
        self.files.iter().map(Vec::as_slice)
    }

    pub fn logged_labels(&self) -> impl Iterator<Item = &[u8]> {
        self.labels.iter().map(Vec::as_slice)
    }

    /// Defines a number alias. The first definition of a name wins, as in ONScripter.
    pub fn add_num_alias(&mut self, name: Vec<u8>, value: i32) {
        self.num_aliases.entry(name).or_insert(value);
    }

    /// Defines a string alias. The first definition of a name wins, as in ONScripter.
    pub fn add_str_alias(&mut self, name: Vec<u8>, value: Vec<u8>) {
        self.str_aliases.entry(name).or_insert(value);
    }

    /// Adds a file to the file log. The host calls this when it opens a game file.
    pub fn log_file(&mut self, name: &[u8]) {
        self.files.insert(log_name(name));
    }

    pub fn log_label(&mut self, name: &[u8]) {
        self.labels.insert(log_name(name));
    }

    /// Forgets all variables, arrays and aliases. The logs stay.
    pub(crate) fn forget(&mut self) {
        *self = Self {
            files: std::mem::take(&mut self.files),
            labels: std::mem::take(&mut self.labels),
            ..Self::default()
        };
    }

    /// Clears the variables below `end`, as `reset` does. Limits, arrays and aliases stay.
    pub fn clear_below(&mut self, end: i32) {
        for (_, number) in self.numbers.range_mut(0..end.max(0)) {
            number.value = 0;
        }
        self.strings.retain(|n, _| !(0..end).contains(n));
    }
}

impl Array {
    fn position(&self, indexes: &[i32], offset: i32) -> Option<usize> {
        let mut position = 0;
        for (i, &dim) in self.dims.iter().enumerate() {
            let mut index = indexes.get(i).copied().unwrap_or(0);
            if i + 1 == self.dims.len() {
                index = index.checked_add(offset)?;
            }
            let index = usize::try_from(index).ok().filter(|&i| i < dim)?;
            position = position * dim + index;
        }
        Some(position)
    }
}

/// Logs hold names in upper case with `\` separators.
fn log_name(name: &[u8]) -> Vec<u8> {
    name.iter()
        .map(|b| {
            if *b == b'/' {
                b'\\'
            } else {
                b.to_ascii_uppercase()
            }
        })
        .collect()
}

impl Env for Memory {
    fn int(&self, n: i32) -> i32 {
        self.numbers.get(&n).map_or(0, |number| number.value)
    }
    fn str(&self, n: i32) -> &[u8] {
        self.strings.get(&n).map_or(&[], Vec::as_slice)
    }
    fn array(&self, n: i32, indexes: &[i32]) -> Option<i32> {
        let array = self.arrays.get(&n)?;
        array.data.get(array.position(indexes, 0)?).copied()
    }
    fn num_alias(&self, name: &[u8]) -> Option<i32> {
        self.num_aliases.get(name).copied()
    }
    fn str_alias(&self, name: &[u8]) -> Option<&[u8]> {
        self.str_aliases.get(name).map(Vec::as_slice)
    }
    fn file_viewed(&self, name: &[u8]) -> bool {
        self.files.contains(&log_name(name))
    }
    fn label_visited(&self, name: &[u8]) -> bool {
        self.labels.contains(&log_name(name))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limits_and_reset() {
        let mut m = Memory::default();
        m.set_limits(1, -5, 5);
        for (value, stored) in [(9, 5), (-9, -5), (3, 3)] {
            m.set_int(1, value);
            assert_eq!(m.int(1), stored);
        }
        m.set_int(200, 7);
        m.set_str(1, b"a".to_vec()).unwrap();
        m.clear_below(200);
        assert_eq!((m.int(1), m.int(200), m.str(1)), (0, 7, &b""[..]));
        m.set_int(1, 9);
        assert_eq!(m.int(1), 5);
    }

    #[test]
    fn arrays() {
        let mut m = Memory::default();
        m.declare(2, &[1, 2]).unwrap();
        let at = |i, j| VarRef::Array {
            n: 2,
            indexes: vec![i, j],
        };
        m.set_number(&at(1, 0), 2, 8).unwrap();
        assert_eq!(m.array(2, &[1, 2]), Some(8));
        assert_eq!(m.array(2, &[1]), Some(0));
        assert_eq!(m.set_number(&at(1, 1), 2, 8), Err(Error::BadArrayAccess(2)));
        assert_eq!(m.array(2, &[2, 0]), None);
        assert_eq!(m.array(2, &[-1, 0]), None);
        assert_eq!(m.array(3, &[]), None);
        assert!(m.declare(3, &[-1]).is_err());
        assert!(m.declare(3, &[i32::MAX, i32::MAX, i32::MAX]).is_err());
    }

    #[test]
    fn logs_ignore_case_and_separators() {
        let mut m = Memory::default();
        m.log_file(b"bmp/A.bmp");
        assert!(m.file_viewed(b"BMP\\a.BMP") && !m.label_visited(b"bmp/a.bmp"));
    }
}
