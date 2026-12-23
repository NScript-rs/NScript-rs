// SPDX-License-Identifier: GPL-2.0-or-later

//! Where the script stands, in the form that save files keep.

use std::sync::Arc;

use crate::{
    Error, Result, Vm,
    vm::{Frame, LineStart},
};

/// A position that a script can go on from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Place {
    /// Line, counted from 0.
    pub line: usize,
    /// How many `:` stand before it on that line.
    pub command: usize,
}

/// An open call or loop. Offsets count the bytes of the script without carriage returns, as
/// in the original engines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SavedFrame {
    /// Where `return` goes.
    Call { offset: usize },
    Loop {
        variable: i32,
        to: i32,
        step: i32,
        /// Start of the loop body.
        offset: usize,
    },
}

/// Turns offsets with carriage returns into offsets without, and back.
#[derive(Clone, Debug)]
pub(crate) struct Returns(Arc<[usize]>);

impl Returns {
    pub fn new(text: &[u8]) -> Self {
        let returns = text.iter().enumerate().filter(|(_, b)| **b == b'\r');
        Self(returns.map(|(i, _)| i).collect())
    }

    fn remove(&self, offset: usize) -> usize {
        offset - self.0.partition_point(|&at| at < offset)
    }

    fn add(&self, offset: usize) -> usize {
        // The n-th return stands at its place without returns plus n.
        let (mut low, mut high) = (0, self.0.len());
        while low < high {
            let middle = low + (high - low) / 2;
            if self.0[middle] - middle < offset {
                low = middle + 1;
            } else {
                high = middle;
            }
        }
        offset + low
    }
}

impl Vm {
    /// Where the last command stands. For text it is the start of its line, so that the whole
    /// line is shown again.
    pub fn place(&self) -> Place {
        let line = self.labels.line_of(self.start);
        let start = self.labels.line_start(line).unwrap_or(0);
        let before = self.text.get(start..self.start).unwrap_or_default();
        let command = match self.after_text {
            true => 0,
            false => before.iter().filter(|b| **b == b':').count(),
        };
        Place { line, command }
    }

    /// Where the last command or text starts in the script, without counting carriage returns.
    pub fn text_offset(&self) -> usize {
        self.returns.remove(self.start)
    }

    /// The open calls and loops, the outermost first.
    pub fn saved_frames(&self) -> Vec<SavedFrame> {
        let frames = self.frames.iter().map(|frame| match *frame {
            Frame::Call { next, .. } => SavedFrame::Call {
                offset: self.returns.remove(next),
            },
            Frame::Loop {
                body,
                var,
                to,
                step,
            } => SavedFrame::Loop {
                variable: var,
                to,
                step,
                offset: self.returns.remove(body),
            },
        });
        frames.collect()
    }

    /// Goes on from a saved position. Variables stay as they are.
    ///
    /// Nothing changes if the position does not fit this script.
    pub fn restore(&mut self, place: Place, frames: &[SavedFrame]) -> Result<()> {
        let mut pos = self
            .labels
            .line_start(place.line)
            .ok_or(Error::BadPosition)?;
        for _ in 0..place.command {
            let rest = &self.text[pos..];
            let colon = rest.iter().position(|&b| b == b':');
            pos += colon.ok_or(Error::BadPosition)? + 1;
        }
        let position = |offset: usize| {
            let pos = self.returns.add(offset);
            (pos <= self.text.len())
                .then_some(pos)
                .ok_or(Error::BadPosition)
        };
        let frames: Result<Vec<_>> = frames
            .iter()
            .map(|frame| {
                Ok(match *frame {
                    SavedFrame::Call { offset } => Frame::Call {
                        next: position(offset)?,
                        after_text: false,
                        // If text stands right there, the call was about its start.
                        line_start: LineStart::Told,
                        for_tag: false,
                    },
                    SavedFrame::Loop {
                        variable,
                        to,
                        step,
                        offset,
                    } => Frame::Loop {
                        body: position(offset)?,
                        var: variable,
                        to,
                        step,
                    },
                })
            })
            .collect();
        self.frames = frames?;
        (self.pos, self.start) = (pos, pos);
        self.last_tilde = None;
        self.leaving_loop = false;
        self.after_text = false;
        self.line_start = LineStart::Unknown;
        self.defining = false;
        self.ended = false;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offsets_without_returns() {
        let text = b"ab\r\ncd\r\r\ne\r\n";
        let returns = Returns::new(text);
        let plain: Vec<_> = text.iter().filter(|b| **b != b'\r').collect();
        for (offset, byte) in text.iter().enumerate().filter(|(_, b)| **b != b'\r') {
            let short = returns.remove(offset);
            assert_eq!(plain[short], byte);
            let back = returns.add(short);
            // It may stop in front of the returns, which is the same place to the script.
            assert!(text[back..offset].iter().all(|b| *b == b'\r'), "{offset}");
        }
        assert_eq!(returns.remove(text.len()), plain.len());
    }
}
