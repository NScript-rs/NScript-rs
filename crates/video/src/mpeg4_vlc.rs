// SPDX-License-Identifier: GPL-2.0-or-later
// Ported from FFmpeg (mpeg4data.h and h263data.c), Copyright (c) 2000, 2001 Fabrice Bellard and
// 2002-2004 Michael Niedermayer, under
// the GNU Lesser General Public License, version 2.1 or later.

//! The variable length codes of MPEG-4 video, as lookup tables.

use crate::bits::Bits;
use crate::vlc::{Code, Vlc};

// The bits of a macroblock type. The two lowest ones say which chroma blocks are coded.
pub(crate) const INTRA_QUANT: u16 = 4;
pub(crate) const INTRA_STUFFING: u16 = 8;
pub(crate) const INTER_INTRA: u16 = 4;
pub(crate) const INTER_QUANT: u16 = 8;
pub(crate) const INTER_FOUR: u16 = 16;
pub(crate) const INTER_STUFFING: u16 = 20;

pub(crate) static TYPE_I: Vlc<512> = Vlc::new(&INTRA_TYPE);
pub(crate) static TYPE_P: Vlc<8192> = Vlc::new(&INTER_TYPE);
/// Which luma blocks of an intra macroblock are coded. For others the bits are inverted.
pub(crate) static CODED_LUMA: Vlc<64> = Vlc::new(&LUMA_PATTERN);
/// The size of a difference between vectors.
pub(crate) static MOTION_SIZE: Vlc<4096> = Vlc::new(&MOTION);
pub(crate) static DC_SIZE_LUMA: Vlc<256> = Vlc::new(&DC_LUMA);
pub(crate) static DC_SIZE_CHROMA: Vlc<512> = Vlc::new(&DC_CHROMA);

/// The codes of coefficients, and the largest run and level that they reach. The escapes
/// count from there.
pub(crate) struct Coefficients {
    codes: Vlc<4096>,
    max_level: [[u8; 64]; 2],
    max_run: [[u8; 32]; 2],
}

pub(crate) static INTRA: Coefficients = Coefficients::new(&INTRA_COEFFICIENTS);
pub(crate) static INTER: Coefficients = Coefficients::new(&INTER_COEFFICIENTS);

const ESCAPE: i32 = 0xffff;

/// One coefficient of a block.
#[derive(Clone, Copy)]
pub(crate) struct Coefficient {
    pub(crate) is_last: bool,
    /// The zeros before it.
    pub(crate) run: usize,
    pub(crate) level: i32,
}

const fn coefficient(last: i32, run: i32, level: i32) -> i32 {
    last << 11 | run << 5 | level
}

fn unpack(value: u16) -> Coefficient {
    Coefficient {
        is_last: value >> 11 != 0,
        run: usize::from(value >> 5 & 63),
        level: i32::from(value & 31),
    }
}

impl Coefficients {
    const fn new(codes: &[Code]) -> Self {
        let mut max_level = [[0; 64]; 2];
        let mut max_run = [[0; 32]; 2];
        let mut i = 0;
        while i < codes.len() {
            let value = codes[i].2;
            if value != ESCAPE {
                let last = (value >> 11) as usize;
                let (run, level) = ((value >> 5 & 63) as usize, (value & 31) as usize);
                if max_level[last][run] < level as u8 {
                    max_level[last][run] = level as u8;
                }
                if max_run[last][level] < run as u8 {
                    max_run[last][level] = run as u8;
                }
            }
            i += 1;
        }
        Coefficients {
            codes: Vlc::new(codes),
            max_level,
            max_run,
        }
    }

    /// `None` for damaged data.
    #[inline]
    pub(crate) fn read(&self, bits: &mut Bits) -> Option<Coefficient> {
        let value = self.codes.read(bits)?;
        let mut next = if i32::from(value) != ESCAPE {
            unpack(value)
        } else if !bits.flag() {
            let mut next = self.after_escape(bits)?;
            next.level += i32::from(self.max_level[usize::from(next.is_last)][next.run]);
            next
        } else if !bits.flag() {
            let mut next = self.after_escape(bits)?;
            let max_run = self.max_run[usize::from(next.is_last)][next.level as usize];
            next.run += usize::from(max_run) + 1;
            next
        } else {
            let (is_last, run) = (bits.flag(), bits.read(6) as usize);
            let marker = bits.flag();
            // 12 bits with a sign.
            let level = (bits.read(12) << 20) as i32 >> 20;
            let markers = marker && bits.flag();
            return markers.then_some(Coefficient {
                is_last,
                run,
                level,
            });
        };
        if bits.flag() {
            next.level = -next.level;
        }
        Some(next)
    }

    fn after_escape(&self, bits: &mut Bits) -> Option<Coefficient> {
        let value = self.codes.read(bits)?;
        (i32::from(value) != ESCAPE).then(|| unpack(value))
    }
}

#[rustfmt::skip]
const INTRA_TYPE: [Code; 9] = [
    (0b1, 1, 0), (0b1, 3, 1), (0b10, 3, 2), (0b11, 3, 3), (0b1, 4, 4), (0b1, 6, 5),
    (0b10, 6, 6), (0b11, 6, 7), (0b1, 9, 8),
];
#[rustfmt::skip]
const INTER_TYPE: [Code; 25] = [
    (0b1, 1, 0), (0b11, 4, 1), (0b10, 4, 2), (0b101, 6, 3), (0b11, 5, 4), (0b100, 8, 5),
    (0b11, 8, 6), (0b11, 7, 7), (0b11, 3, 8), (0b111, 7, 9), (0b110, 7, 10), (0b101, 9, 11),
    (0b100, 6, 12), (0b100, 9, 13), (0b11, 9, 14), (0b10, 9, 15), (0b10, 3, 16), (0b101, 7, 17),
    (0b100, 7, 18), (0b101, 8, 19), (0b1, 9, 20), (0b10, 11, 24), (0b1100, 13, 25), (0b1110, 13, 26),
    (0b1111, 13, 27),
];
#[rustfmt::skip]
const LUMA_PATTERN: [Code; 16] = [
    (0b11, 4, 0), (0b101, 5, 1), (0b100, 5, 2), (0b1001, 4, 3), (0b11, 5, 4), (0b111, 4, 5),
    (0b10, 6, 6), (0b1011, 4, 7), (0b10, 5, 8), (0b11, 6, 9), (0b101, 4, 10), (0b1010, 4, 11),
    (0b100, 4, 12), (0b1000, 4, 13), (0b110, 4, 14), (0b11, 2, 15),
];
#[rustfmt::skip]
const MOTION: [Code; 33] = [
    (0b1, 1, 0), (0b1, 2, 1), (0b1, 3, 2), (0b1, 4, 3), (0b11, 6, 4), (0b101, 7, 5),
    (0b100, 7, 6), (0b11, 7, 7), (0b1011, 9, 8), (0b1010, 9, 9), (0b1001, 9, 10), (0b10001, 10, 11),
    (0b10000, 10, 12), (0b1111, 10, 13), (0b1110, 10, 14), (0b1101, 10, 15), (0b1100, 10, 16), (0b1011, 10, 17),
    (0b1010, 10, 18), (0b1001, 10, 19), (0b1000, 10, 20), (0b111, 10, 21), (0b110, 10, 22), (0b101, 10, 23),
    (0b100, 10, 24), (0b111, 11, 25), (0b110, 11, 26), (0b101, 11, 27), (0b100, 11, 28), (0b11, 11, 29),
    (0b10, 11, 30), (0b11, 12, 31), (0b10, 12, 32),
];
#[rustfmt::skip]
const DC_LUMA: [Code; 10] = [
    (0b11, 3, 0), (0b11, 2, 1), (0b10, 2, 2), (0b10, 3, 3), (0b1, 3, 4), (0b1, 4, 5),
    (0b1, 5, 6), (0b1, 6, 7), (0b1, 7, 8), (0b1, 8, 9),
];
#[rustfmt::skip]
const DC_CHROMA: [Code; 10] = [
    (0b11, 2, 0), (0b10, 2, 1), (0b1, 2, 2), (0b1, 3, 3), (0b1, 4, 4), (0b1, 5, 5),
    (0b1, 6, 6), (0b1, 7, 7), (0b1, 8, 8), (0b1, 9, 9),
];
#[rustfmt::skip]
const INTRA_COEFFICIENTS: [Code; 103] = [
    (0x2, 2, coefficient(0, 0, 1)), (0x6, 3, coefficient(0, 0, 2)), (0xf, 4, coefficient(0, 0, 3)), (0xd, 5, coefficient(0, 0, 4)),
    (0xc, 5, coefficient(0, 0, 5)), (0x15, 6, coefficient(0, 0, 6)), (0x13, 6, coefficient(0, 0, 7)), (0x12, 6, coefficient(0, 0, 8)),
    (0x17, 7, coefficient(0, 0, 9)), (0x1f, 8, coefficient(0, 0, 10)), (0x1e, 8, coefficient(0, 0, 11)), (0x1d, 8, coefficient(0, 0, 12)),
    (0x25, 9, coefficient(0, 0, 13)), (0x24, 9, coefficient(0, 0, 14)), (0x23, 9, coefficient(0, 0, 15)), (0x21, 9, coefficient(0, 0, 16)),
    (0x21, 10, coefficient(0, 0, 17)), (0x20, 10, coefficient(0, 0, 18)), (0xf, 10, coefficient(0, 0, 19)), (0xe, 10, coefficient(0, 0, 20)),
    (0x7, 11, coefficient(0, 0, 21)), (0x6, 11, coefficient(0, 0, 22)), (0x20, 11, coefficient(0, 0, 23)), (0x21, 11, coefficient(0, 0, 24)),
    (0x50, 12, coefficient(0, 0, 25)), (0x51, 12, coefficient(0, 0, 26)), (0x52, 12, coefficient(0, 0, 27)), (0xe, 4, coefficient(0, 1, 1)),
    (0x14, 6, coefficient(0, 1, 2)), (0x16, 7, coefficient(0, 1, 3)), (0x1c, 8, coefficient(0, 1, 4)), (0x20, 9, coefficient(0, 1, 5)),
    (0x1f, 9, coefficient(0, 1, 6)), (0xd, 10, coefficient(0, 1, 7)), (0x22, 11, coefficient(0, 1, 8)), (0x53, 12, coefficient(0, 1, 9)),
    (0x55, 12, coefficient(0, 1, 10)), (0xb, 5, coefficient(0, 2, 1)), (0x15, 7, coefficient(0, 2, 2)), (0x1e, 9, coefficient(0, 2, 3)),
    (0xc, 10, coefficient(0, 2, 4)), (0x56, 12, coefficient(0, 2, 5)), (0x11, 6, coefficient(0, 3, 1)), (0x1b, 8, coefficient(0, 3, 2)),
    (0x1d, 9, coefficient(0, 3, 3)), (0xb, 10, coefficient(0, 3, 4)), (0x10, 6, coefficient(0, 4, 1)), (0x22, 9, coefficient(0, 4, 2)),
    (0xa, 10, coefficient(0, 4, 3)), (0xd, 6, coefficient(0, 5, 1)), (0x1c, 9, coefficient(0, 5, 2)), (0x8, 10, coefficient(0, 5, 3)),
    (0x12, 7, coefficient(0, 6, 1)), (0x1b, 9, coefficient(0, 6, 2)), (0x54, 12, coefficient(0, 6, 3)), (0x14, 7, coefficient(0, 7, 1)),
    (0x1a, 9, coefficient(0, 7, 2)), (0x57, 12, coefficient(0, 7, 3)), (0x19, 8, coefficient(0, 8, 1)), (0x9, 10, coefficient(0, 8, 2)),
    (0x18, 8, coefficient(0, 9, 1)), (0x23, 11, coefficient(0, 9, 2)), (0x17, 8, coefficient(0, 10, 1)), (0x19, 9, coefficient(0, 11, 1)),
    (0x18, 9, coefficient(0, 12, 1)), (0x7, 10, coefficient(0, 13, 1)), (0x58, 12, coefficient(0, 14, 1)), (0x7, 4, coefficient(1, 0, 1)),
    (0xc, 6, coefficient(1, 0, 2)), (0x16, 8, coefficient(1, 0, 3)), (0x17, 9, coefficient(1, 0, 4)), (0x6, 10, coefficient(1, 0, 5)),
    (0x5, 11, coefficient(1, 0, 6)), (0x4, 11, coefficient(1, 0, 7)), (0x59, 12, coefficient(1, 0, 8)), (0xf, 6, coefficient(1, 1, 1)),
    (0x16, 9, coefficient(1, 1, 2)), (0x5, 10, coefficient(1, 1, 3)), (0xe, 6, coefficient(1, 2, 1)), (0x4, 10, coefficient(1, 2, 2)),
    (0x11, 7, coefficient(1, 3, 1)), (0x24, 11, coefficient(1, 3, 2)), (0x10, 7, coefficient(1, 4, 1)), (0x25, 11, coefficient(1, 4, 2)),
    (0x13, 7, coefficient(1, 5, 1)), (0x5a, 12, coefficient(1, 5, 2)), (0x15, 8, coefficient(1, 6, 1)), (0x5b, 12, coefficient(1, 6, 2)),
    (0x14, 8, coefficient(1, 7, 1)), (0x13, 8, coefficient(1, 8, 1)), (0x1a, 8, coefficient(1, 9, 1)), (0x15, 9, coefficient(1, 10, 1)),
    (0x14, 9, coefficient(1, 11, 1)), (0x13, 9, coefficient(1, 12, 1)), (0x12, 9, coefficient(1, 13, 1)), (0x11, 9, coefficient(1, 14, 1)),
    (0x26, 11, coefficient(1, 15, 1)), (0x27, 11, coefficient(1, 16, 1)), (0x5c, 12, coefficient(1, 17, 1)), (0x5d, 12, coefficient(1, 18, 1)),
    (0x5e, 12, coefficient(1, 19, 1)), (0x5f, 12, coefficient(1, 20, 1)), (0x3, 7, ESCAPE),
];
#[rustfmt::skip]
const INTER_COEFFICIENTS: [Code; 103] = [
    (0x2, 2, coefficient(0, 0, 1)), (0xf, 4, coefficient(0, 0, 2)), (0x15, 6, coefficient(0, 0, 3)), (0x17, 7, coefficient(0, 0, 4)),
    (0x1f, 8, coefficient(0, 0, 5)), (0x25, 9, coefficient(0, 0, 6)), (0x24, 9, coefficient(0, 0, 7)), (0x21, 10, coefficient(0, 0, 8)),
    (0x20, 10, coefficient(0, 0, 9)), (0x7, 11, coefficient(0, 0, 10)), (0x6, 11, coefficient(0, 0, 11)), (0x20, 11, coefficient(0, 0, 12)),
    (0x6, 3, coefficient(0, 1, 1)), (0x14, 6, coefficient(0, 1, 2)), (0x1e, 8, coefficient(0, 1, 3)), (0xf, 10, coefficient(0, 1, 4)),
    (0x21, 11, coefficient(0, 1, 5)), (0x50, 12, coefficient(0, 1, 6)), (0xe, 4, coefficient(0, 2, 1)), (0x1d, 8, coefficient(0, 2, 2)),
    (0xe, 10, coefficient(0, 2, 3)), (0x51, 12, coefficient(0, 2, 4)), (0xd, 5, coefficient(0, 3, 1)), (0x23, 9, coefficient(0, 3, 2)),
    (0xd, 10, coefficient(0, 3, 3)), (0xc, 5, coefficient(0, 4, 1)), (0x22, 9, coefficient(0, 4, 2)), (0x52, 12, coefficient(0, 4, 3)),
    (0xb, 5, coefficient(0, 5, 1)), (0xc, 10, coefficient(0, 5, 2)), (0x53, 12, coefficient(0, 5, 3)), (0x13, 6, coefficient(0, 6, 1)),
    (0xb, 10, coefficient(0, 6, 2)), (0x54, 12, coefficient(0, 6, 3)), (0x12, 6, coefficient(0, 7, 1)), (0xa, 10, coefficient(0, 7, 2)),
    (0x11, 6, coefficient(0, 8, 1)), (0x9, 10, coefficient(0, 8, 2)), (0x10, 6, coefficient(0, 9, 1)), (0x8, 10, coefficient(0, 9, 2)),
    (0x16, 7, coefficient(0, 10, 1)), (0x55, 12, coefficient(0, 10, 2)), (0x15, 7, coefficient(0, 11, 1)), (0x14, 7, coefficient(0, 12, 1)),
    (0x1c, 8, coefficient(0, 13, 1)), (0x1b, 8, coefficient(0, 14, 1)), (0x21, 9, coefficient(0, 15, 1)), (0x20, 9, coefficient(0, 16, 1)),
    (0x1f, 9, coefficient(0, 17, 1)), (0x1e, 9, coefficient(0, 18, 1)), (0x1d, 9, coefficient(0, 19, 1)), (0x1c, 9, coefficient(0, 20, 1)),
    (0x1b, 9, coefficient(0, 21, 1)), (0x1a, 9, coefficient(0, 22, 1)), (0x22, 11, coefficient(0, 23, 1)), (0x23, 11, coefficient(0, 24, 1)),
    (0x56, 12, coefficient(0, 25, 1)), (0x57, 12, coefficient(0, 26, 1)), (0x7, 4, coefficient(1, 0, 1)), (0x19, 9, coefficient(1, 0, 2)),
    (0x5, 11, coefficient(1, 0, 3)), (0xf, 6, coefficient(1, 1, 1)), (0x4, 11, coefficient(1, 1, 2)), (0xe, 6, coefficient(1, 2, 1)),
    (0xd, 6, coefficient(1, 3, 1)), (0xc, 6, coefficient(1, 4, 1)), (0x13, 7, coefficient(1, 5, 1)), (0x12, 7, coefficient(1, 6, 1)),
    (0x11, 7, coefficient(1, 7, 1)), (0x10, 7, coefficient(1, 8, 1)), (0x1a, 8, coefficient(1, 9, 1)), (0x19, 8, coefficient(1, 10, 1)),
    (0x18, 8, coefficient(1, 11, 1)), (0x17, 8, coefficient(1, 12, 1)), (0x16, 8, coefficient(1, 13, 1)), (0x15, 8, coefficient(1, 14, 1)),
    (0x14, 8, coefficient(1, 15, 1)), (0x13, 8, coefficient(1, 16, 1)), (0x18, 9, coefficient(1, 17, 1)), (0x17, 9, coefficient(1, 18, 1)),
    (0x16, 9, coefficient(1, 19, 1)), (0x15, 9, coefficient(1, 20, 1)), (0x14, 9, coefficient(1, 21, 1)), (0x13, 9, coefficient(1, 22, 1)),
    (0x12, 9, coefficient(1, 23, 1)), (0x11, 9, coefficient(1, 24, 1)), (0x7, 10, coefficient(1, 25, 1)), (0x6, 10, coefficient(1, 26, 1)),
    (0x5, 10, coefficient(1, 27, 1)), (0x4, 10, coefficient(1, 28, 1)), (0x24, 11, coefficient(1, 29, 1)), (0x25, 11, coefficient(1, 30, 1)),
    (0x26, 11, coefficient(1, 31, 1)), (0x27, 11, coefficient(1, 32, 1)), (0x58, 12, coefficient(1, 33, 1)), (0x59, 12, coefficient(1, 34, 1)),
    (0x5a, 12, coefficient(1, 35, 1)), (0x5b, 12, coefficient(1, 36, 1)), (0x5c, 12, coefficient(1, 37, 1)), (0x5d, 12, coefficient(1, 38, 1)),
    (0x5e, 12, coefficient(1, 39, 1)), (0x5f, 12, coefficient(1, 40, 1)), (0x3, 7, ESCAPE),
];
