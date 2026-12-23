// SPDX-License-Identifier: GPL-2.0-or-later
// Ported from pl_mpeg (pl_mpeg.h), Copyright (c) Dominic Szablewski, under the MIT licence:
//
// Permission is hereby granted, free of charge, to any person obtaining a copy of this
// software and associated documentation files (the "Software"), to deal in the Software
// without restriction, including without limitation the rights to use, copy, modify, merge,
// publish, distribute, sublicense, and/or sell copies of the Software, and to permit persons
// to whom the Software is furnished to do so, subject to the following conditions:
//
// The above copyright notice and this permission notice shall be included in all copies or
// substantial portions of the Software.
//
// THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED,
// INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR
// PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE
// FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR
// OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
// DEALINGS IN THE SOFTWARE.

//! Decodes pictures: sequence headers, slices, macroblocks and blocks.

use crate::MovieError;
use crate::bits::{Bits, next_start_code};
use crate::idct::idct;
use crate::motion::{Mode, Reference, predict};
use crate::vlc;

pub(crate) const PICTURE: u8 = 0x00;
const USER_DATA: u8 = 0xb2;
pub(crate) const SEQUENCE: u8 = 0xb3;
const EXTENSION: u8 = 0xb5;
const SLICES: std::ops::RangeInclusive<u8> = 0x01..=0xaf;

/// Pictures a second, as a fraction, by their code in the sequence header.
const RATES: [(u32, u32); 8] = [
    (24000, 1001),
    (24, 1),
    (25, 1),
    (30000, 1001),
    (30, 1),
    (50, 1),
    (60000, 1001),
    (60, 1),
];

/// Where each coefficient of the stream lies in a block.
#[rustfmt::skip]
pub(crate) const ZIG_ZAG: [u8; 64] = [
     0,  1,  8, 16,  9,  2,  3, 10,
    17, 24, 32, 25, 18, 11,  4,  5,
    12, 19, 26, 33, 40, 48, 41, 34,
    27, 20, 13,  6,  7, 14, 21, 28,
    35, 42, 49, 56, 57, 50, 43, 36,
    29, 22, 15, 23, 30, 37, 44, 51,
    58, 59, 52, 45, 38, 31, 39, 46,
    53, 60, 61, 54, 47, 55, 62, 63,
];

#[rustfmt::skip]
const INTRA_MATRIX: [u8; 64] = [
     8, 16, 19, 22, 26, 27, 29, 34,
    16, 16, 22, 24, 27, 29, 34, 37,
    19, 22, 26, 27, 29, 34, 34, 38,
    22, 22, 26, 27, 29, 34, 37, 40,
    22, 26, 27, 29, 32, 35, 40, 48,
    26, 27, 29, 32, 35, 40, 48, 58,
    26, 27, 29, 34, 38, 46, 56, 69,
    27, 29, 35, 38, 46, 56, 69, 83,
];

#[rustfmt::skip]
const PREMULTIPLIER: [u8; 64] = [
    32, 44, 42, 38, 32, 25, 17,  9,
    44, 62, 58, 52, 44, 35, 24, 12,
    42, 58, 55, 49, 42, 33, 23, 12,
    38, 52, 49, 44, 38, 30, 20, 10,
    32, 44, 42, 38, 32, 25, 17,  9,
    25, 35, 33, 30, 25, 20, 14,  7,
    17, 24, 23, 20, 17, 14,  9,  5,
     9, 12, 12, 10,  9,  7,  5,  2,
];

// The bits of a macroblock type.
const QUANT: u16 = 0x10;
const FORWARD: u16 = 0x08;
const BACKWARD: u16 = 0x04;
const PATTERN: u16 = 0x02;
const INTRA: u16 = 0x01;

#[derive(Clone, Copy)]
pub(crate) struct Sequence {
    pub(crate) width: u32,
    pub(crate) height: u32,
    /// Pictures a second, as a fraction.
    pub(crate) rate: (u32, u32),
    intra: [u8; 64],
    non_intra: [u8; 64],
}

impl Sequence {
    /// Reads the header whose start code is at `at`.
    pub(crate) fn read(data: &[u8], at: usize) -> Result<Sequence, MovieError> {
        let body = &data[(at + 4).min(data.len())..];
        // The fixed fields; the matrices may follow.
        if body.len() < 8 {
            return Err(MovieError::BadHeader("cut off"));
        }
        let mut bits = Bits::new(body);
        let width = bits.read(12);
        let height = bits.read(12);
        if width == 0 || height == 0 {
            return Err(MovieError::BadHeader("no size"));
        }
        bits.skip(4); // shape of the pixels
        let rate = (bits.read(4) as usize)
            .checked_sub(1)
            .and_then(|code| RATES.get(code))
            .ok_or(MovieError::BadHeader("unknown picture rate"))?;
        bits.skip(18 + 1 + 10 + 1); // bit rate, marker, buffer size, constrained
        let mut matrix = |default: [u8; 64]| {
            if !bits.flag() {
                return default;
            }
            let mut matrix = [0; 64];
            for at in ZIG_ZAG {
                matrix[usize::from(at)] = bits.read(8) as u8;
            }
            matrix
        };
        Ok(Sequence {
            width,
            height,
            rate: *rate,
            intra: matrix(INTRA_MATRIX),
            non_intra: matrix([16; 64]),
        })
    }
}

/// The three planes of a picture, in whole macroblocks.
pub(crate) struct Planes {
    pub(crate) y: Vec<u8>,
    pub(crate) cb: Vec<u8>,
    pub(crate) cr: Vec<u8>,
}

impl Planes {
    pub(crate) fn black(macroblocks: usize) -> Self {
        Planes {
            y: vec![16; macroblocks * 256],
            cb: vec![128; macroblocks * 64],
            cr: vec![128; macroblocks * 64],
        }
    }

    pub(crate) fn clear(&mut self) {
        self.y.fill(16);
        self.cb.fill(128);
        self.cr.fill(128);
    }

    /// Both must have the same size.
    pub(crate) fn copy_from(&mut self, other: &Planes) {
        self.y.copy_from_slice(&other.y);
        self.cb.copy_from_slice(&other.cb);
        self.cr.copy_from_slice(&other.cr);
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Intra,
    Predicted,
    Between,
}

/// How the motion vectors of one direction are coded.
#[derive(Clone, Copy, Default)]
struct Coding {
    whole_pixels: bool,
    size: u32,
}

#[derive(Clone, Copy)]
struct Picture {
    kind: Kind,
    forward: Coding,
    backward: Coding,
}

#[derive(Clone, Copy, Default)]
struct Motion {
    used: bool,
    x: i32,
    y: i32,
}

/// What one macroblock of a slice leaves to the next.
struct Slice {
    quantizer: i32,
    dc: [i32; 3],
    forward: Motion,
    backward: Motion,
}

impl Slice {
    fn reset_dc(&mut self) {
        self.dc = [128; 3];
    }

    fn reset_motion(&mut self) {
        (self.forward.x, self.forward.y) = (0, 0);
        (self.backward.x, self.backward.y) = (0, 0);
    }
}

pub(crate) struct Decoder {
    /// In macroblocks.
    width: usize,
    height: usize,
    sequence: Sequence,
    /// The picture being decoded.
    current: Planes,
    /// The older and the newer of the pictures that others are predicted from.
    forward: Planes,
    backward: Planes,
    /// The newer one has not been shown yet.
    pending: bool,
    /// Macroblocks the current picture may still decode, so that slices which repeat
    /// cannot take for ever.
    budget: usize,
}

/// What [`Decoder::next`] found.
#[derive(Clone, Copy)]
pub(crate) enum Shown {
    Current,
    Forward,
    Backward,
}

impl Decoder {
    pub(crate) fn new(sequence: Sequence) -> Self {
        let width = sequence.width.div_ceil(16) as usize;
        let height = sequence.height.div_ceil(16) as usize;
        let black = || Planes::black(width * height);
        Decoder {
            width,
            height,
            sequence,
            current: black(),
            forward: black(),
            backward: black(),
            pending: false,
            budget: 0,
        }
    }

    pub(crate) fn reset(&mut self, sequence: Sequence) {
        self.sequence = sequence;
        self.pending = false;
        for planes in [&mut self.current, &mut self.forward, &mut self.backward] {
            planes.clear();
        }
    }

    pub(crate) fn planes(&self, shown: Shown) -> &Planes {
        match shown {
            Shown::Current => &self.current,
            Shown::Forward => &self.forward,
            Shown::Backward => &self.backward,
        }
    }

    /// The width of the luma planes.
    pub(crate) fn stride(&self) -> usize {
        self.width * 16
    }

    /// Decodes from `at` up to the next picture to show, in the order of showing.
    pub(crate) fn next(&mut self, data: &[u8], at: &mut usize) -> Option<Shown> {
        while let Some(start) = next_start_code(data, *at) {
            *at = start + 4;
            match data[start + 3] {
                SEQUENCE => {
                    // A repeated header may change the matrices, but not the size.
                    if let Ok(new) = Sequence::read(data, start)
                        && (new.width, new.height) == (self.sequence.width, self.sequence.height)
                    {
                        (self.sequence.intra, self.sequence.non_intra) = (new.intra, new.non_intra);
                    }
                }
                PICTURE => {
                    let Some(picture) = picture_header(&data[*at..]) else {
                        continue;
                    };
                    if let Some(shown) = self.picture(picture, data, at) {
                        return Some(shown);
                    }
                }
                _ => {}
            }
        }
        *at = data.len();
        std::mem::take(&mut self.pending).then_some(Shown::Backward)
    }

    fn picture(&mut self, picture: Picture, data: &[u8], at: &mut usize) -> Option<Shown> {
        let reference = picture.kind != Kind::Between;
        if reference {
            std::mem::swap(&mut self.forward, &mut self.backward);
        }
        self.budget = 2 * self.width * self.height;
        while let Some(start) = next_start_code(data, *at) {
            let code = data[start + 3];
            if !SLICES.contains(&code) && code != EXTENSION && code != USER_DATA {
                *at = start;
                break;
            }
            // A slice ends at the next start code.
            let end = next_start_code(data, start + 4).unwrap_or(data.len());
            if SLICES.contains(&code) {
                // A damaged slice ends early and keeps what it got.
                self.slice(picture, usize::from(code) - 1, &data[start + 4..end]);
            }
            *at = end;
        }
        if !reference {
            return Some(Shown::Current);
        }
        std::mem::swap(&mut self.backward, &mut self.current);
        // The reference before this one is now due.
        std::mem::replace(&mut self.pending, true).then_some(Shown::Forward)
    }

    /// `None` when the data is damaged.
    fn slice(&mut self, picture: Picture, row: usize, data: &[u8]) -> Option<()> {
        if row >= self.height {
            return None;
        }
        let count = self.width * self.height;
        let mut bits = Bits::new(data);
        let mut slice = Slice {
            quantizer: bits.read(5) as i32,
            dc: [128; 3],
            forward: Motion::default(),
            backward: Motion::default(),
        };
        while bits.flag() {
            bits.skip(8);
        }

        // The number of the macroblock that comes next if none is skipped.
        let mut address = row * self.width;
        let mut first = true;
        loop {
            let mut increment = 0;
            loop {
                match vlc::ADDRESS_INCREMENT.read(&mut bits)? {
                    vlc::STUFFING => {}
                    vlc::ESCAPE => increment += 33,
                    step => {
                        increment += usize::from(step);
                        break;
                    }
                }
                if increment > count {
                    return None;
                }
            }
            let skipped = increment - 1;
            if address + skipped >= count {
                return None;
            }
            // The first increment only sets the column.
            if first {
                address += skipped;
                first = false;
            } else if skipped > 0 {
                slice.reset_dc();
                if picture.kind == Kind::Predicted {
                    slice.reset_motion();
                }
                for _ in 0..skipped {
                    self.budget = self.budget.checked_sub(1)?;
                    self.predict(picture, &slice, address);
                    address += 1;
                }
            }
            self.budget = self.budget.checked_sub(1)?;
            self.macroblock(picture, &mut slice, address, &mut bits)?;
            address += 1;
            if address >= count || bits.peek(23) == 0 {
                return Some(());
            }
        }
    }

    fn macroblock(
        &mut self,
        picture: Picture,
        slice: &mut Slice,
        address: usize,
        bits: &mut Bits,
    ) -> Option<()> {
        let types = match picture.kind {
            Kind::Intra => vlc::MACROBLOCK_I.read(bits),
            Kind::Predicted => vlc::MACROBLOCK_P.read(bits),
            Kind::Between => vlc::MACROBLOCK_B.read(bits),
        }?;
        if types & QUANT != 0 {
            slice.quantizer = bits.read(5) as i32;
        }
        let intra = types & INTRA != 0;
        slice.forward.used = types & FORWARD != 0;
        slice.backward.used = types & BACKWARD != 0;
        if intra {
            slice.reset_motion();
        } else {
            slice.reset_dc();
            if slice.forward.used {
                motion_vector(bits, picture.forward, &mut slice.forward)?;
            } else if picture.kind == Kind::Predicted {
                (slice.forward.x, slice.forward.y) = (0, 0);
            }
            if slice.backward.used {
                motion_vector(bits, picture.backward, &mut slice.backward)?;
            }
            self.predict(picture, slice, address);
        }

        let coded = if types & PATTERN != 0 {
            vlc::CODED_PATTERN.read(bits)?
        } else if intra {
            0x3f
        } else {
            0
        };
        for block in 0..6 {
            if coded & (0x20 >> block) != 0 {
                self.block(slice, address, block, intra, bits)?;
            }
        }
        Some(())
    }

    /// Fills a macroblock of the current picture from the reference pictures.
    fn predict(&mut self, picture: Picture, slice: &Slice, address: usize) {
        let (column, row) = (address % self.width, address / self.width);
        let stride = self.width * 16;
        let current = &mut self.current;
        let mut apply = |from: &Planes, motion: &Motion, coding: Coding, mode: Mode| {
            let shift = u32::from(coding.whole_pixels);
            let (x, y) = (motion.x << shift, motion.y << shift);
            let luma = Reference {
                data: &from.y,
                stride,
            };
            predict::<16>(
                &luma,
                (column * 32) as isize + x as isize,
                (row * 32) as isize + y as isize,
                mode,
                &mut current.y[(row * stride + column) * 16..],
                stride,
            );
            // The chroma planes are half as large, and so are their vectors.
            let x = (column * 16) as isize + (x / 2) as isize;
            let y = (row * 16) as isize + (y / 2) as isize;
            let at = (row * stride / 2 + column) * 8;
            for (from, to) in [(&from.cb, &mut current.cb), (&from.cr, &mut current.cr)] {
                let chroma = Reference {
                    data: from,
                    stride: stride / 2,
                };
                predict::<8>(&chroma, x, y, mode, &mut to[at..], stride / 2);
            }
        };

        if picture.kind != Kind::Between {
            // The newest reference picture is in `forward` while another one is decoded.
            apply(&self.forward, &slice.forward, picture.forward, Mode::Copy);
            return;
        }
        if slice.forward.used {
            apply(&self.forward, &slice.forward, picture.forward, Mode::Copy);
        }
        if slice.backward.used || !slice.forward.used {
            let mode = match slice.forward.used {
                true => Mode::Average,
                false => Mode::Copy,
            };
            apply(&self.backward, &slice.backward, picture.backward, mode);
        }
    }

    fn block(
        &mut self,
        slice: &mut Slice,
        address: usize,
        block: usize,
        intra: bool,
        bits: &mut Bits,
    ) -> Option<()> {
        let mut coefficients = [0; 64];
        // The position in the order of the stream.
        let mut n = 0;
        let matrix = if intra {
            let plane = block.saturating_sub(3);
            let size = u32::from(if plane == 0 {
                vlc::DC_SIZE_LUMA.read(bits)?
            } else {
                vlc::DC_SIZE_CHROMA.read(bits)?
            });
            if size > 0 {
                let mut difference = bits.read(size) as i32;
                if difference < 1 << (size - 1) {
                    difference -= (1 << size) - 1;
                }
                // Valid streams stay far inside these limits.
                slice.dc[plane] = (slice.dc[plane] + difference).clamp(-2048, 2047);
            }
            coefficients[0] = slice.dc[plane] << 8;
            n = 1;
            &self.sequence.intra
        } else {
            &self.sequence.non_intra
        };

        loop {
            let coefficient = vlc::read_coefficient(bits)?;
            // After the first coefficient, "10" ends the block and "11" is a one.
            if coefficient == 1 && n > 0 && !bits.flag() {
                break;
            }
            let (run, mut level) = if coefficient == vlc::COEFF_ESCAPE {
                let run = bits.read(6);
                let level = match bits.read(8) {
                    0 => bits.read(8) as i32,
                    128 => bits.read(8) as i32 - 256,
                    byte => i32::from(byte as u8 as i8),
                };
                (run, level)
            } else {
                let level = i32::from(coefficient & 0xff);
                let level = if bits.flag() { -level } else { level };
                (u32::from(coefficient >> 8), level)
            };
            n += run as usize;
            let at = usize::from(*ZIG_ZAG.get(n)?);
            n += 1;

            level *= 2;
            if !intra {
                level += if level < 0 { -1 } else { 1 };
            }
            // The standard rounds towards zero here, where pl_mpeg rounds down.
            level = level * slice.quantizer * i32::from(matrix[at]) / 16;
            // Made odd, towards zero.
            if level & 1 == 0 {
                level -= level.signum();
            }
            coefficients[at] = level.clamp(-2048, 2047) * i32::from(PREMULTIPLIER[at]);
        }

        let (column, row) = (address % self.width, address / self.width);
        let stride = self.width * 16;
        let (to, stride) = match block {
            0..4 => {
                let at = (row * stride + column) * 16 + (block / 2) * 8 * stride + (block % 2) * 8;
                (&mut self.current.y[at..], stride)
            }
            _ => {
                let at = (row * stride / 2 + column) * 8;
                let plane = if block == 4 {
                    &mut self.current.cb
                } else {
                    &mut self.current.cr
                };
                (&mut plane[at..], stride / 2)
            }
        };
        if n == 1 {
            // Only the first coefficient: the whole block has one value.
            let value = (coefficients[0] + 128) >> 8;
            put(to, stride, intra, |_| [value; 8]);
        } else {
            idct(&mut coefficients);
            let rows = coefficients.as_chunks::<8>().0;
            put(to, stride, intra, |y| rows[y]);
        }
        Some(())
    }
}

/// Writes an 8x8 block, or adds it to the prediction.
#[inline]
pub(crate) fn put(to: &mut [u8], stride: usize, intra: bool, values: impl Fn(usize) -> [i32; 8]) {
    for y in 0..8 {
        let out: &mut [u8; 8] = to[y * stride..].first_chunk_mut().expect("block inside");
        let values = values(y);
        if intra {
            *out = values.map(|v| v.clamp(0, 255) as u8);
        } else {
            for (out, value) in out.iter_mut().zip(values) {
                *out = (i32::from(*out) + value).clamp(0, 255) as u8;
            }
        }
    }
}

/// `None` for pictures that are not decoded: other kinds, or with impossible vectors.
fn picture_header(data: &[u8]) -> Option<Picture> {
    let mut bits = Bits::new(data);
    bits.skip(10); // number in its group
    let kind = match bits.read(3) {
        1 => Kind::Intra,
        2 => Kind::Predicted,
        3 => Kind::Between,
        _ => return None,
    };
    bits.skip(16); // buffer delay
    let mut coding = || {
        let whole_pixels = bits.flag();
        let size = bits.read(3).checked_sub(1)?;
        Some(Coding { whole_pixels, size })
    };
    let mut picture = Picture {
        kind,
        forward: Coding::default(),
        backward: Coding::default(),
    };
    if kind != Kind::Intra {
        picture.forward = coding()?;
    }
    if kind == Kind::Between {
        picture.backward = coding()?;
    }
    Some(picture)
}

fn motion_vector(bits: &mut Bits, coding: Coding, motion: &mut Motion) -> Option<()> {
    for value in [&mut motion.x, &mut motion.y] {
        let code = i32::from(vlc::MOTION_CODE.read(bits)? as i16);
        let mut difference = code;
        if code != 0 && coding.size > 0 {
            let rest = bits.read(coding.size) as i32;
            difference = ((code.abs() - 1) << coding.size) + rest + 1;
            if code < 0 {
                difference = -difference;
            }
        }
        // Vectors wrap around in their range.
        let limit = 16 << coding.size;
        *value += difference;
        if *value >= limit {
            *value -= 2 * limit;
        } else if *value < -limit {
            *value += 2 * limit;
        }
    }
    Some(())
}
