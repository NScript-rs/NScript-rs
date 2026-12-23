// SPDX-License-Identifier: GPL-2.0-or-later

//! The index of the `*name` labels and of the line starts.
//!
//! Ported from ScriptHandler.cpp in ogapee's ONScripter, Copyright (c) 2001-2020 Ogapee.
//!
//! The input is the same decoded script that the reader walks. A newline byte is never part
//! of a Shift-JIS or UTF-8 character, so no encoding is needed.

use std::collections::HashMap;

use crate::encoding::{is_name_byte, skip_space};

/// One label of a script.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Label {
    /// The name in lower case, without the `*`. It may be empty.
    pub name: Box<[u8]>,
    /// Offset of its `*`. Of several `*` in a row, the last one.
    pub header: usize,
    /// Offset where execution begins.
    pub start: usize,
    /// Line of the label, counted from 0.
    pub line: usize,
}

/// The labels of a script, in the order they appear.
#[derive(Clone, Debug)]
pub struct Labels {
    labels: Vec<Label>,
    by_name: HashMap<Box<[u8]>, usize>,
    line_starts: Vec<usize>,
}

impl Labels {
    /// Finds every label and line start.
    ///
    /// A label is a `*` that is the first thing on a line, apart from spaces. The text after
    /// the name is executable, and another `*` directly there is a label too.
    ///
    /// Of labels with the same name, [`Labels::find`] returns the first if `first_wins` is
    /// set, and otherwise the last. See
    /// [`Dialect::first_label_wins`](crate::Dialect::first_label_wins).
    pub fn index(bytes: &[u8], first_wins: bool) -> Self {
        let mut line_starts = vec![0];
        line_starts.extend(
            bytes
                .iter()
                .enumerate()
                .filter(|&(_, &b)| b == b'\n')
                .map(|(i, _)| i + 1),
        );

        let mut labels = Vec::new();
        let mut by_name = HashMap::new();
        let mut line = 0;
        let mut pos = 0;
        while pos < bytes.len() {
            pos = skip_space(bytes, pos);
            if bytes.get(pos) != Some(&b'*') {
                while bytes.get(pos).is_some_and(|&b| b != b'\n') {
                    pos += 1;
                }
                pos += 1;
                line += 1;
                continue;
            }
            while bytes.get(pos + 1) == Some(&b'*') {
                pos += 1;
            }
            let header = pos;
            let label_line = line;
            pos = skip_space(bytes, pos + 1);
            let mut name = Vec::new();
            while let Some(&b) = bytes.get(pos)
                && is_name_byte(b)
            {
                name.push(b.to_ascii_lowercase());
                pos += 1;
            }
            pos = skip_space(bytes, pos);
            if bytes.get(pos) == Some(&b',') {
                pos = skip_space(bytes, pos + 1);
            }
            if bytes.get(pos) == Some(&b'\n') {
                pos = skip_space(bytes, pos + 1);
                line += 1;
            }
            let name = name.into_boxed_slice();
            by_name
                .entry(name.clone())
                .and_modify(|i| {
                    if !first_wins {
                        *i = labels.len();
                    }
                })
                .or_insert(labels.len());
            labels.push(Label {
                name,
                header,
                start: pos,
                line: label_line,
            });
        }

        Self {
            labels,
            by_name,
            line_starts,
        }
    }

    /// Every label, in script order.
    pub fn all(&self) -> &[Label] {
        &self.labels
    }

    /// The label with this name, given without `*`, in any case.
    pub fn find(&self, name: &[u8]) -> Option<&Label> {
        self.labels.get(self.position(name)?)
    }

    /// The label that follows the one that [`Labels::find`] returns.
    pub fn after(&self, name: &[u8]) -> Option<&Label> {
        self.labels.get(self.position(name)? + 1)
    }

    fn position(&self, name: &[u8]) -> Option<usize> {
        self.by_name
            .get(name.to_ascii_lowercase().as_slice())
            .copied()
    }

    /// The label whose section holds `offset`, or `None` before the first label.
    ///
    /// A section begins at the `*` of its label. ogapee goes by where execution begins
    /// instead, so it gives the text of a label line itself to the label before.
    pub fn at(&self, offset: usize) -> Option<&Label> {
        let count = self.labels.partition_point(|l| l.header <= offset);
        self.labels.get(count.checked_sub(1)?)
    }

    /// The line that holds `offset`, counted from 0. An offset past the end gives the last
    /// line.
    pub fn line_of(&self, offset: usize) -> usize {
        self.line_starts
            .partition_point(|&start| start <= offset)
            .saturating_sub(1)
    }

    /// The offset where a line begins. A script that ends with a newline has an empty last
    /// line, which begins at its length.
    pub fn line_start(&self, line: usize) -> Option<usize> {
        self.line_starts.get(line).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(labels: &Labels) -> Vec<&[u8]> {
        labels.all().iter().map(|l| &*l.name).collect()
    }

    fn starts_with(text: &str, expected: &str) {
        let labels = Labels::index(text.as_bytes(), false);
        let start = labels.all()[0].start;
        assert_eq!(&text[start..], expected, "{text:?}");
    }

    #[test]
    fn what_is_a_label() {
        let labels = Labels::index(b" \t*Define\nmov %0,*no\n***  Two_2\n*\n;*no\n", false);
        assert_eq!(names(&labels), [&b"define"[..], b"two_2", b""]);
        let two = &labels.all()[1];
        assert_eq!((two.header, two.line), (23, 2));
    }

    #[test]
    fn where_execution_begins() {
        starts_with("*a\n  mov", "mov");
        starts_with("*a \t, \n\tmov", "mov");
        starts_with("*a\n\nmov", "\nmov");
        starts_with("*a:mov %0,1", ":mov %0,1");
        starts_with("*a mov", "mov");
        starts_with("*a,mov", "mov");
        starts_with("*a,,mov", ",mov");
        starts_with("*a", "");
    }

    #[test]
    fn labels_on_one_line_and_in_a_row() {
        let labels = Labels::index(b"*a *b\n*c\n*d:*no\n", false);
        assert_eq!(names(&labels), [b"a", b"b", b"c", b"d"]);
        let lines: Vec<_> = labels.all().iter().map(|l| l.line).collect();
        assert_eq!(lines, [0, 0, 1, 2]);
    }

    #[test]
    fn find_and_after() {
        let labels = Labels::index(b"*a\n*B\n*a\n*c\n", false);
        assert_eq!(labels.find(b"A").map(|l| l.line), Some(2));
        assert_eq!(labels.after(b"a").map(|l| l.line), Some(3));
        assert_eq!(labels.after(b"b").map(|l| l.line), Some(2));
        assert_eq!(labels.after(b"c"), None);
        assert_eq!(labels.find(b"d"), None);
        assert_eq!(labels.find(b"*a"), None);
        let labels = Labels::index(b"*a\n*B\n*a\n", true);
        assert_eq!(labels.find(b"a").map(|l| l.line), Some(0));
    }

    #[test]
    fn section_at_offset() {
        let labels = Labels::index(b"x\n*a\ny\n  *b\n", false);
        let name = |offset| labels.at(offset).map(|l| l.name.to_vec());
        assert_eq!(name(0), None);
        assert_eq!(name(2), Some(b"a".to_vec()));
        assert_eq!(name(8), Some(b"a".to_vec()));
        assert_eq!(name(9), Some(b"b".to_vec()));
        assert_eq!(name(usize::MAX), Some(b"b".to_vec()));
    }

    #[test]
    fn lines() {
        let labels = Labels::index(b"ab\n\ncd", false);
        let found = [0, 2, 3, 4, 5, 100].map(|o| labels.line_of(o));
        assert_eq!(found, [0, 0, 1, 2, 2, 2]);
        assert_eq!(labels.line_start(2), Some(4));
        assert_eq!(labels.line_start(3), None);
        assert_eq!(Labels::index(b"a\n", false).line_start(1), Some(2));
        assert_eq!(Labels::index(b"", false).line_of(9), 0);
    }

    #[test]
    fn every_prefix_indexes() {
        let sample = b"; x\n \t** Start ,\n  mov:*no\n*\x82\xa0\n*b *c\r\n*";
        for end in 0..=sample.len() {
            let labels = Labels::index(&sample[..end], false);
            for label in labels.all() {
                assert!(label.header < label.start && label.start <= end);
                assert_eq!(labels.line_of(label.header), label.line);
            }
        }
    }
}
