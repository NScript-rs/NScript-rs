// SPDX-License-Identifier: GPL-2.0-or-later
// Ported from FFmpeg (mpeg4videodec.c, mpeg4video.h, h263.c, ituh263dec.c and h263dec.c),
// Copyright (c) 2000, 2001 Fabrice Bellard and 2002-2010 Michael Niedermayer, under the GNU
// Lesser General Public License, version 2.1 or later.

//! Decodes the pictures of MPEG-4 Part 2 video of the Simple Profile.

use crate::MovieError;
use crate::bits::{Bits, next_start_code};
use crate::motion::{Mode, Reference, predict};
use crate::mpeg4_vlc::{self as vlc, Coefficients};
use crate::simple_idct::idct;
use crate::video::{Planes, ZIG_ZAG, put};

/// The start codes of a layer, which holds the fixed settings of a movie.
const LAYERS: std::ops::RangeInclusive<u8> = 0x20..=0x2f;
const PICTURE: u8 = 0xb6;

/// The orders of coefficients when a block continues the one to its left, or above it.
#[rustfmt::skip]
const VERTICAL_SCAN: [u8; 64] = [
     0,  8, 16, 24,  1,  9,  2, 10,
    17, 25, 32, 40, 48, 56, 57, 49,
    41, 33, 26, 18,  3, 11,  4, 12,
    19, 27, 34, 42, 50, 58, 35, 43,
    51, 59, 20, 28,  5, 13,  6, 14,
    21, 29, 36, 44, 52, 60, 37, 45,
    53, 61, 22, 30,  7, 15, 23, 31,
    38, 46, 54, 62, 39, 47, 55, 63,
];
#[rustfmt::skip]
const HORIZONTAL_SCAN: [u8; 64] = [
     0,  1,  2,  3,  8,  9, 16, 17,
    10, 11,  4,  5,  6,  7, 15, 14,
    13, 12, 19, 18, 24, 25, 32, 33,
    26, 27, 20, 21, 22, 23, 28, 29,
    30, 31, 34, 35, 40, 41, 48, 49,
    42, 43, 36, 37, 38, 39, 44, 45,
    46, 47, 50, 51, 56, 57, 58, 59,
    52, 53, 54, 55, 60, 61, 62, 63,
];

/// What the first value of a block is multiplied with, by the quantizer.
const LUMA_DC_SCALE: [i32; 32] = [
    0, 8, 8, 8, 8, 10, 12, 14, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32,
    34, 36, 38, 40, 42, 44, 46,
];
const CHROMA_DC_SCALE: [i32; 32] = [
    0, 8, 8, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13, 14, 14, 15, 15, 16, 16, 17, 17, 18, 18,
    19, 20, 21, 22, 23, 24, 25,
];
/// From this quantizer on, the first value of an intra block is coded like the others.
const DC_THRESHOLD: [i32; 8] = [99, 13, 15, 17, 19, 21, 23, 0];
/// The first value where there is no block to continue.
const DEFAULT_DC: i32 = 1024;

/// The settings that hold for all pictures.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Layer {
    pub(crate) width: u32,
    pub(crate) height: u32,
    /// The size of the times in the picture headers.
    time_bits: u32,
    has_packets: bool,
}

impl Layer {
    /// Reads the first layer header in `data`.
    pub(crate) fn find(data: &[u8]) -> Option<Result<Layer, MovieError>> {
        let mut at = 0;
        while let Some(start) = next_start_code(data, at) {
            if LAYERS.contains(&data[start + 3]) {
                return Some(Layer::read(&data[start + 4..]));
            }
            at = start + 4;
        }
        None
    }

    fn read(data: &[u8]) -> Result<Layer, MovieError> {
        let refuse = |is_used: bool, what| match is_used {
            true => Err(MovieError::Unsupported(what)),
            false => Ok(()),
        };
        let mut bits = Bits::new(data);
        bits.skip(1 + 8); // random access, kind of object
        let mut version = 1;
        if bits.flag() {
            version = bits.read(4);
            bits.skip(3); // priority
        }
        if bits.read(4) == 15 {
            bits.skip(16); // shape of the pixels
        }
        if bits.flag() {
            bits.skip(2 + 1); // chroma format, no pictures between others
            if bits.flag() {
                bits.skip(79); // rates and sizes of buffers
            }
        }
        refuse(bits.read(2) != 0, "a shape other than a rectangle")?;
        bits.skip(1);
        let resolution = bits.read(16);
        if resolution == 0 {
            return Err(MovieError::BadHeader("no resolution of times"));
        }
        let time_bits = (resolution - 1).checked_ilog2().unwrap_or(0) + 1;
        bits.skip(1);
        if bits.flag() {
            bits.skip(time_bits); // the time between pictures
        }
        bits.skip(1);
        let width = bits.read(13);
        bits.skip(1);
        let height = bits.read(13);
        bits.skip(1);
        if width == 0 || height == 0 {
            return Err(MovieError::BadHeader("no size"));
        }
        refuse(bits.flag(), "interlaced pictures")?;
        refuse(!bits.flag(), "overlapped motion")?;
        let sprites = bits.read(if version == 1 { 1 } else { 2 });
        refuse(sprites != 0, "sprites")?;
        refuse(bits.flag(), "samples of other than 8 bits")?;
        refuse(bits.flag(), "MPEG quantization")?;
        refuse(version != 1 && bits.flag(), "quarter pixel motion")?;
        refuse(!bits.flag(), "complexity estimation")?;
        let has_packets = !bits.flag();
        refuse(bits.flag(), "data partitioning")?;
        if version != 1 {
            refuse(bits.flag(), "NEWPRED")?;
            refuse(bits.flag(), "reduced resolution")?;
        }
        refuse(bits.flag(), "scalability")?;
        if bits.position() > data.len() * 8 {
            return Err(MovieError::BadHeader("cut off"));
        }
        Ok(Layer {
            width,
            height,
            time_bits,
            has_packets,
        })
    }
}

/// Whether a sample holds a picture of a kind that the Simple Profile does not have.
pub(crate) fn is_unsupported(sample: &[u8]) -> bool {
    picture_start(sample).is_some_and(|start| sample.get(start).is_some_and(|b| b >> 6 > 1))
}

/// Where the picture in a sample starts, after its start code.
fn picture_start(sample: &[u8]) -> Option<usize> {
    let mut at = 0;
    while let Some(start) = next_start_code(sample, at) {
        at = start + 4;
        if sample[start + 3] == PICTURE {
            return Some(at);
        }
    }
    None
}

/// The header of a picture.
#[derive(Clone, Copy)]
struct Header {
    is_intra: bool,
    /// Halves of pixels are rounded down.
    rounds_down: bool,
    dc_threshold: i32,
    /// How many extra bits the vectors have.
    motion_bits: u32,
}

/// What the macroblocks after it need to know of a macroblock.
#[derive(Clone, Copy)]
struct Macroblock {
    is_intra: bool,
    quantizer: i32,
    /// One vector for each luma block, in half pixels.
    motion: [[i32; 2]; 4],
    dc: [i32; 6],
    /// The first column and the first row of each block, without their first value.
    left: [[i32; 7]; 6],
    top: [[i32; 7]; 6],
}

const EMPTY: Macroblock = Macroblock {
    is_intra: false,
    quantizer: 1,
    motion: [[0; 2]; 4],
    dc: [DEFAULT_DC; 6],
    left: [[0; 7]; 6],
    top: [[0; 7]; 6],
};

pub(crate) struct Decoder {
    layer: Layer,
    /// In macroblocks.
    width: usize,
    current: Planes,
    previous: Planes,
    macroblocks: Vec<Macroblock>,
    /// The first macroblock of the present packet. Those before it may be lost, so nothing
    /// refers to them.
    first: usize,
    quantizer: i32,
}

impl Decoder {
    pub(crate) fn new(layer: Layer) -> Self {
        let width = layer.width.div_ceil(16) as usize;
        let height = layer.height.div_ceil(16) as usize;
        Decoder {
            layer,
            width,
            current: Planes::black(width * height),
            previous: Planes::black(width * height),
            macroblocks: vec![EMPTY; width * height],
            first: 0,
            quantizer: 1,
        }
    }

    pub(crate) fn reset(&mut self) {
        self.current.clear();
    }

    pub(crate) fn planes(&self) -> &Planes {
        &self.current
    }

    /// The width of the luma planes.
    pub(crate) fn stride(&self) -> usize {
        self.width * 16
    }

    /// Decodes the picture of a sample. Where it is missing or damaged, the picture before it
    /// stays.
    pub(crate) fn decode(&mut self, sample: &[u8]) {
        let Some(start) = picture_start(sample) else {
            return;
        };
        let data = &sample[start..];
        let mut bits = Bits::new(data);
        let Some(header) = self.header(&mut bits) else {
            return;
        };
        std::mem::swap(&mut self.current, &mut self.previous);
        self.current.copy_from(&self.previous);

        let mut next = Some(0);
        while let Some(first) = next {
            self.first = first;
            next = match self.packet(header, data, &mut bits) {
                Some(end) => end,
                None if self.layer.has_packets => {
                    let end = find_packet(data, bits.position().div_ceil(8));
                    end.map(|at| {
                        bits = Bits::new(data);
                        bits.skip(at as u32 * 8);
                    })
                    .and_then(|()| self.packet_header(header, &mut bits))
                }
                None => None,
            };
        }
    }

    /// `None` if there is no picture in it.
    fn header(&mut self, bits: &mut Bits) -> Option<Header> {
        let kind = bits.read(2);
        if kind > 1 {
            return None;
        }
        self.skip_time(bits)?;
        let is_coded = bits.flag();
        if !is_coded {
            return None;
        }
        let is_intra = kind == 0;
        let rounds_down = !is_intra && bits.flag();
        let dc_threshold = DC_THRESHOLD[bits.read(3) as usize];
        self.quantizer = bits.read(5) as i32;
        let motion_bits = if is_intra { 1 } else { bits.read(3) };
        (self.quantizer != 0 && motion_bits != 0).then(|| Header {
            is_intra,
            rounds_down,
            dc_threshold,
            motion_bits: motion_bits - 1,
        })
    }

    /// The container knows the times better.
    fn skip_time(&self, bits: &mut Bits) -> Option<()> {
        let mut seconds = 0;
        while bits.flag() {
            seconds += 1;
            if seconds > 3600 {
                return None;
            }
        }
        bits.skip(1 + self.layer.time_bits + 1);
        Some(())
    }

    /// Decodes macroblocks from `self.first` on. The answer is the start of the next packet,
    /// if there is one, or `None` when the data is damaged.
    fn packet(&mut self, header: Header, data: &[u8], bits: &mut Bits) -> Option<Option<usize>> {
        for address in self.first..self.macroblocks.len() {
            self.macroblock(header, address, bits)?;
            if bits.position() > data.len() * 8 {
                return None;
            }
            if self.layer.has_packets {
                skip_stuffing(header, bits);
                if is_packet_end(bits) {
                    if bits.position() / 8 + 1 >= data.len() {
                        return Some(None);
                    }
                    bits.skip(8 - (bits.position() % 8) as u32);
                    let next = self.packet_header(header, bits);
                    return Some(next);
                }
            }
        }
        Some(None)
    }

    /// Reads the header at the start of a packet and returns its first macroblock.
    fn packet_header(&mut self, header: Header, bits: &mut Bits) -> Option<usize> {
        let mut zeros = 0;
        while !bits.flag() {
            zeros += 1;
            if zeros > 32 {
                return None;
            }
        }
        let count = self.macroblocks.len();
        let size = (count - 1).checked_ilog2().unwrap_or(0) + 1;
        let first = bits.read(size) as usize;
        if first == 0 || first >= count {
            return None;
        }
        let quantizer = bits.read(5) as i32;
        if quantizer != 0 {
            self.quantizer = quantizer;
        }
        if bits.flag() {
            // A copy of the picture header, in case that is lost.
            self.skip_time(bits)?;
            bits.skip(2 + 3 + if header.is_intra { 0 } else { 3 });
        }
        Some(first)
    }

    fn macroblock(&mut self, header: Header, address: usize, bits: &mut Bits) -> Option<()> {
        self.macroblocks[address] = EMPTY;
        let kind = loop {
            if header.is_intra {
                let kind = vlc::TYPE_I.read(bits)?;
                if kind != vlc::INTRA_STUFFING {
                    break kind;
                }
            } else {
                if bits.flag() {
                    // Nothing changes, and the picture before is already here.
                    return Some(());
                }
                let kind = vlc::TYPE_P.read(bits)?;
                if kind != vlc::INTER_STUFFING {
                    break kind;
                }
            }
        };
        let chroma = kind & 3;
        if header.is_intra {
            return self.intra(header, address, chroma, kind & vlc::INTRA_QUANT != 0, bits);
        }
        let changes = kind & vlc::INTER_QUANT != 0;
        if kind & vlc::INTER_INTRA != 0 {
            return self.intra(header, address, chroma, changes, bits);
        }

        let coded = (vlc::CODED_LUMA.read(bits)? ^ 15) << 2 | chroma;
        if changes {
            self.change_quantizer(bits);
        }
        let has_four = kind & vlc::INTER_FOUR != 0;
        for block in 0..if has_four { 4 } else { 1 } {
            let near = self.predict_motion(address, block);
            let mut vector = [0; 2];
            for (to, near) in vector.iter_mut().zip(near) {
                *to = read_motion(near, header.motion_bits, bits)?;
            }
            let motion = &mut self.macroblocks[address].motion;
            match has_four {
                true => motion[block] = vector,
                false => *motion = [vector; 4],
            }
        }
        self.move_macroblock(header, address, has_four);

        for block in 0..6 {
            if coded & 32 >> block == 0 {
                continue;
            }
            let mut values = [0; 64];
            self.coefficients(&vlc::INTER, &ZIG_ZAG, 0, &mut values, bits)?;
            for value in &mut values {
                *value = self.scale(*value);
            }
            self.write(address, block, false, &mut values);
        }
        Some(())
    }

    fn change_quantizer(&mut self, bits: &mut Bits) {
        let change = [-1, -2, 1, 2][bits.read(2) as usize];
        self.quantizer = (self.quantizer + change).clamp(1, 31);
    }

    fn intra(
        &mut self,
        header: Header,
        address: usize,
        chroma: u16,
        changes_quantizer: bool,
        bits: &mut Bits,
    ) -> Option<()> {
        let continues = bits.flag();
        let coded = vlc::CODED_LUMA.read(bits)? << 2 | chroma;
        // This goes by the quantizer before the change.
        let has_dc = self.quantizer < header.dc_threshold;
        if changes_quantizer {
            self.change_quantizer(bits);
        }
        self.macroblocks[address].is_intra = true;
        self.macroblocks[address].quantizer = self.quantizer;
        for block in 0..6 {
            let mut values = [0; 64];
            if has_dc {
                values[0] = read_dc(block, bits)?;
            }
            let scale = match block {
                0..4 => LUMA_DC_SCALE,
                _ => CHROMA_DC_SCALE,
            }[self.quantizer as usize];
            let from = self.neighbours(address, block);
            let (left, corner, above) = (from.dc[0], from.dc[1], from.dc[2]);
            let is_from_above = (left - corner).abs() < (corner - above).abs();

            if coded & 32 >> block != 0 {
                let scan = match (continues, is_from_above) {
                    (false, _) => &ZIG_ZAG,
                    (true, false) => &VERTICAL_SCAN,
                    (true, true) => &HORIZONTAL_SCAN,
                };
                let start = usize::from(has_dc);
                self.coefficients(&vlc::INTRA, scan, start, &mut values, bits)?;
            }

            let near = if is_from_above { above } else { left };
            values[0] += (near + scale / 2) / scale;
            let dc = (values[0] * scale).clamp(0, 2047);
            if continues {
                let quantizer = self.quantizer;
                let rescale = |value: i32, from: i32| match from == quantizer {
                    true => value,
                    false => {
                        let half = quantizer / 2 * value.signum();
                        (value * from + half) / quantizer
                    }
                };
                for i in 1..8 {
                    if is_from_above {
                        values[i] += rescale(from.top[i - 1], from.top_quantizer);
                    } else {
                        values[i * 8] += rescale(from.left[i - 1], from.left_quantizer);
                    }
                }
            }
            let this = &mut self.macroblocks[address];
            this.dc[block] = dc;
            // More than any real value, so that damage does not add up.
            let keep = |value: i32| value.clamp(-0x8000, 0x7fff);
            this.left[block] = std::array::from_fn(|i| keep(values[i * 8 + 8]));
            this.top[block] = std::array::from_fn(|i| keep(values[i + 1]));

            for value in &mut values[1..] {
                *value = self.scale(*value);
            }
            values[0] = dc;
            self.write(address, block, true, &mut values);
        }
        Some(())
    }

    /// Reads the coefficients of a block from the one with the number `at` on.
    #[inline]
    fn coefficients(
        &self,
        codes: &Coefficients,
        scan: &[u8; 64],
        mut at: usize,
        values: &mut [i32; 64],
        bits: &mut Bits,
    ) -> Option<()> {
        loop {
            let next = codes.read(bits)?;
            at += next.run;
            values[usize::from(*scan.get(at)?)] = next.level;
            at += 1;
            if next.is_last {
                return Some(());
            }
        }
    }

    #[inline]
    fn scale(&self, level: i32) -> i32 {
        let size = 2 * self.quantizer * level.abs() + ((self.quantizer - 1) | 1);
        // The sign of 0 makes 0 of it.
        (size * level.signum()).clamp(-2048, 2047)
    }

    /// The macroblock at a distance, if it is in the picture and in this packet.
    fn neighbour(&self, address: usize, right: isize, down: isize) -> Option<&Macroblock> {
        let column = (address % self.width).checked_add_signed(right)?;
        let row = (address / self.width).checked_add_signed(down)?;
        let other = row * self.width + column;
        (column < self.width && other >= self.first).then(|| &self.macroblocks[other])
    }

    fn neighbours(&self, address: usize, block: usize) -> Neighbours {
        let this = Some(&self.macroblocks[address]);
        let left = || self.neighbour(address, -1, 0);
        let above = || self.neighbour(address, 0, -1);
        let corner = || self.neighbour(address, -1, -1);
        // The macroblock and the block to the left, in the corner and above.
        let places = match block {
            0 => [(left(), 1), (corner(), 3), (above(), 2)],
            1 => [(this, 0), (above(), 2), (above(), 3)],
            2 => [(left(), 3), (left(), 1), (this, 0)],
            3 => [(this, 2), (this, 0), (this, 1)],
            _ => [(left(), block), (corner(), block), (above(), block)],
        };
        let [left, _, above] = places.map(|(from, block)| (from.unwrap_or(&EMPTY), block));
        Neighbours {
            dc: places.map(|(from, block)| from.map_or(DEFAULT_DC, |from| from.dc[block])),
            left: left.0.left[left.1],
            left_quantizer: left.0.quantizer,
            top: above.0.top[above.1],
            top_quantizer: above.0.quantizer,
        }
    }

    /// The middle of the vectors around a block.
    fn predict_motion(&self, address: usize, block: usize) -> [i32; 2] {
        let this = Some(&self.macroblocks[address]);
        let left = || self.neighbour(address, -1, 0);
        let above = || self.neighbour(address, 0, -1);
        let right = || self.neighbour(address, 1, -1);
        let places = match block {
            0 => [(left(), 1), (above(), 2), (right(), 2)],
            1 => [(this, 0), (above(), 3), (right(), 2)],
            2 => [(left(), 3), (this, 0), (this, 1)],
            _ => [(this, 2), (this, 0), (this, 1)],
        };
        let vectors = places.map(|(from, block)| from.map(|from| from.motion[block]));
        let mut known = vectors.iter().flatten();
        match (known.next(), known.next()) {
            (Some(only), None) => *only,
            _ => {
                let [a, b, c] = vectors.map(Option::unwrap_or_default);
                [0, 1].map(|i| a[i].max(b[i]).min(a[i].min(b[i]).max(c[i])))
            }
        }
    }

    /// Fills a macroblock from the picture before.
    fn move_macroblock(&mut self, header: Header, address: usize, has_four: bool) {
        let mode = match header.rounds_down {
            true => Mode::CopyDown,
            false => Mode::Copy,
        };
        let stride = self.stride();
        let (column, row) = (address % self.width * 16, address / self.width * 16);
        let motion = &self.macroblocks[address].motion;
        let luma = Reference {
            data: &self.previous.y,
            stride,
        };
        let place = |at: usize, by: i32| (2 * at) as isize + by as isize;
        let [chroma_x, chroma_y] = if has_four {
            for (block, &[x, y]) in motion.iter().enumerate() {
                let (column, row) = (column + block % 2 * 8, row + block / 2 * 8);
                let to = &mut self.current.y[row * stride + column..];
                predict::<8>(&luma, place(column, x), place(row, y), mode, to, stride);
            }
            [0, 1].map(|axis| {
                let sum: i32 = motion.iter().map(|vector| vector[axis]).sum();
                let part = match sum & 15 {
                    0..=2 => 0,
                    3..=13 => 1,
                    _ => 2,
                };
                (sum >> 4) * 2 + part
            })
        } else {
            let [x, y] = motion[0];
            let to = &mut self.current.y[row * stride + column..];
            predict::<16>(&luma, place(column, x), place(row, y), mode, to, stride);
            // Quarters of a pixel become halves.
            motion[0].map(|v| (v >> 2) * 2 + i32::from(v & 3 != 0))
        };
        let at = row / 2 * (stride / 2) + column / 2;
        for (from, to) in [
            (&self.previous.cb, &mut self.current.cb),
            (&self.previous.cr, &mut self.current.cr),
        ] {
            let chroma = Reference {
                data: from,
                stride: stride / 2,
            };
            let (x, y) = (place(column / 2, chroma_x), place(row / 2, chroma_y));
            predict::<8>(&chroma, x, y, mode, &mut to[at..], stride / 2);
        }
    }

    /// Transforms a block and writes it, or adds it to what was there.
    fn write(&mut self, address: usize, block: usize, is_intra: bool, values: &mut [i32; 64]) {
        idct(values);
        let (column, row) = (address % self.width, address / self.width);
        let stride = self.width * 16;
        let (plane, at, stride) = match block {
            0..4 => {
                let (row, column) = (row * 16 + block / 2 * 8, column * 16 + block % 2 * 8);
                (&mut self.current.y, row * stride + column, stride)
            }
            4 => (
                &mut self.current.cb,
                (row * stride / 2 + column) * 8,
                stride / 2,
            ),
            _ => (
                &mut self.current.cr,
                (row * stride / 2 + column) * 8,
                stride / 2,
            ),
        };
        let rows = values.as_chunks::<8>().0;
        put(&mut plane[at..], stride, is_intra, |y| rows[y]);
    }
}

/// What an intra block continues: the blocks to the left, in the corner and above.
struct Neighbours {
    dc: [i32; 3],
    left: [i32; 7],
    left_quantizer: i32,
    top: [i32; 7],
    top_quantizer: i32,
}

/// The difference of the first value of a block.
fn read_dc(block: usize, bits: &mut Bits) -> Option<i32> {
    let size = match block {
        0..4 => vlc::DC_SIZE_LUMA.read(bits)?,
        _ => vlc::DC_SIZE_CHROMA.read(bits)?,
    };
    if size == 0 {
        return Some(0);
    }
    let value = bits.read(size.into()) as i32;
    if size > 8 {
        bits.skip(1);
    }
    // A leading zero means a negative value.
    let is_negative = value >> (size - 1) == 0;
    Some(if is_negative {
        value - (1 << size) + 1
    } else {
        value
    })
}

/// One part of a vector, near the one expected.
fn read_motion(near: i32, extra: u32, bits: &mut Bits) -> Option<i32> {
    let mut size = i32::from(vlc::MOTION_SIZE.read(bits)?);
    if size == 0 {
        return Some(near);
    }
    let is_negative = bits.flag();
    if extra > 0 {
        size = ((size - 1) << extra | bits.read(extra) as i32) + 1;
    }
    let value = near + if is_negative { -size } else { size };
    // It wraps around at the ends of its range.
    let unused = 32 - (6 + extra);
    Some(value << unused >> unused)
}

/// Skips macroblocks that only fill up space.
fn skip_stuffing(header: Header, bits: &mut Bits) {
    let size = if header.is_intra { 9 } else { 10 };
    while bits.peek(size) == 1 {
        bits.skip(size);
    }
}

/// Whether a packet ends here: a zero and ones up to a whole byte, then many zeros or the end.
fn is_packet_end(bits: &Bits) -> bool {
    let rest = 8 - (bits.position() % 8) as u32;
    let next = bits.peek(rest + 16);
    next == ((1 << (rest - 1)) - 1) << 16
}

/// The next place at or after `from` that looks like the start of a packet.
fn find_packet(data: &[u8], from: usize) -> Option<usize> {
    let rest = data.get(from..)?;
    let found = rest
        .windows(3)
        .position(|w| w[0] == 0 && w[1] == 0 && w[2] != 0);
    found.map(|at| from + at)
}
