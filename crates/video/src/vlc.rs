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

//! The variable length codes of MPEG-1 video, as lookup tables.

use crate::bits::Bits;

/// A code, its length in bits and its value.
pub(crate) type Code = (u16, u8, i32);

#[derive(Clone, Copy)]
struct Entry {
    value: u16,
    /// 0 where no code matches.
    length: u8,
}

/// A table indexed by the next `bits` bits, or by the low ones of them if the table is
/// smaller than that. It only gets the codes that fit it.
const fn table<const N: usize>(codes: &[Code], bits: u32) -> [Entry; N] {
    let mut table = [Entry {
        value: 0,
        length: 0,
    }; N];
    let mut i = 0;
    while i < codes.len() {
        let (code, length, value) = codes[i];
        if length as u32 <= bits {
            let spare = bits - length as u32;
            let first = (code as usize) << spare;
            let mut at = first;
            while at < first + (1 << spare) && at < N {
                // Signed values keep their lower bits.
                table[at] = Entry {
                    value: value as u16,
                    length,
                };
                at += 1;
            }
        }
        i += 1;
    }
    table
}

pub(crate) struct Vlc<const N: usize> {
    entries: [Entry; N],
}

impl<const N: usize> Vlc<N> {
    const BITS: u32 = N.trailing_zeros();

    pub(crate) const fn new(codes: &[Code]) -> Self {
        Vlc {
            entries: table(codes, Self::BITS),
        }
    }

    /// `None` for bits that are no code.
    #[inline]
    pub(crate) fn read(&self, bits: &mut Bits) -> Option<u16> {
        let entry = self.entries[bits.peek(Self::BITS) as usize];
        bits.skip(u32::from(entry.length));
        (entry.length != 0).then_some(entry.value)
    }
}

/// Values 1 to 33 are steps to the next macroblock.
pub(crate) const STUFFING: u16 = 34;
pub(crate) const ESCAPE: u16 = 35;

pub(crate) static ADDRESS_INCREMENT: Vlc<2048> = Vlc::new(&INCREMENT);
pub(crate) static MACROBLOCK_I: Vlc<4> = Vlc::new(&TYPE_I);
pub(crate) static MACROBLOCK_P: Vlc<64> = Vlc::new(&TYPE_P);
pub(crate) static MACROBLOCK_B: Vlc<64> = Vlc::new(&TYPE_B);
pub(crate) static CODED_PATTERN: Vlc<512> = Vlc::new(&PATTERN);
/// The values are signed.
pub(crate) static MOTION_CODE: Vlc<2048> = Vlc::new(&MOTION);
pub(crate) static DC_SIZE_LUMA: Vlc<128> = Vlc::new(&DC_LUMA);
pub(crate) static DC_SIZE_CHROMA: Vlc<256> = Vlc::new(&DC_CHROMA);

/// The next coefficient is written out.
pub(crate) const COEFF_ESCAPE: u16 = 0xffff;
/// Codes of up to 10 bits, by the next 10 bits.
static COEFF_SHORT: [Entry; 1024] = table(&COEFF, 10);
/// Codes that start with seven zeros, by the next 16 bits.
static COEFF_LONG: [Entry; 512] = table(&COEFF, 16);

/// The next run of zeros and level, as `run << 8 | level`, or [`COEFF_ESCAPE`].
#[inline]
pub(crate) fn read_coefficient(bits: &mut Bits) -> Option<u16> {
    let next = bits.peek(16) as usize;
    let entry = if next < COEFF_LONG.len() {
        COEFF_LONG[next]
    } else {
        COEFF_SHORT[next >> 6]
    };
    bits.skip(u32::from(entry.length));
    (entry.length != 0).then_some(entry.value)
}

#[rustfmt::skip]
const INCREMENT: [Code; 35] = [
    (0b1, 1, 1), (0b010, 3, 3), (0b011, 3, 2), (0b0010, 4, 5), (0b0011, 4, 4), (0b00010, 5, 7),
    (0b00011, 5, 6), (0b0000110, 7, 9), (0b0000111, 7, 8), (0b00000110, 8, 15), (0b00000111, 8, 14), (0b00001000, 8, 13),
    (0b00001001, 8, 12), (0b00001010, 8, 11), (0b00001011, 8, 10), (0b0000010010, 10, 21), (0b0000010011, 10, 20), (0b0000010100, 10, 19),
    (0b0000010101, 10, 18), (0b0000010110, 10, 17), (0b0000010111, 10, 16), (0b00000001000, 11, 35), (0b00000001111, 11, 34), (0b00000011000, 11, 33),
    (0b00000011001, 11, 32), (0b00000011010, 11, 31), (0b00000011011, 11, 30), (0b00000011100, 11, 29), (0b00000011101, 11, 28), (0b00000011110, 11, 27),
    (0b00000011111, 11, 26), (0b00000100000, 11, 25), (0b00000100001, 11, 24), (0b00000100010, 11, 23), (0b00000100011, 11, 22),
];
#[rustfmt::skip]
const TYPE_I: [Code; 2] = [
    (0b1, 1, 0x1), (0b01, 2, 0x11),
];
#[rustfmt::skip]
const TYPE_P: [Code; 7] = [
    (0b1, 1, 0xa), (0b01, 2, 0x2), (0b001, 3, 0x8), (0b00001, 5, 0x12), (0b00010, 5, 0x1a), (0b00011, 5, 0x1),
    (0b000001, 6, 0x11),
];
#[rustfmt::skip]
const TYPE_B: [Code; 11] = [
    (0b10, 2, 0xc), (0b11, 2, 0xe), (0b010, 3, 0x4), (0b011, 3, 0x6), (0b0010, 4, 0x8), (0b0011, 4, 0xa),
    (0b00010, 5, 0x1e), (0b00011, 5, 0x1), (0b000001, 6, 0x11), (0b000010, 6, 0x16), (0b000011, 6, 0x1a),
];
#[rustfmt::skip]
const PATTERN: [Code; 63] = [
    (0b111, 3, 60), (0b1010, 4, 32), (0b1011, 4, 16), (0b1100, 4, 8), (0b1101, 4, 4), (0b01000, 5, 62),
    (0b01001, 5, 2), (0b01010, 5, 61), (0b01011, 5, 1), (0b01100, 5, 56), (0b01101, 5, 52), (0b01110, 5, 44),
    (0b01111, 5, 28), (0b10000, 5, 40), (0b10001, 5, 20), (0b10010, 5, 48), (0b10011, 5, 12), (0b001100, 6, 63),
    (0b001101, 6, 3), (0b001110, 6, 36), (0b001111, 6, 24), (0b0010000, 7, 34), (0b0010001, 7, 18), (0b0010010, 7, 10),
    (0b0010011, 7, 6), (0b0010100, 7, 33), (0b0010101, 7, 17), (0b0010110, 7, 9), (0b0010111, 7, 5), (0b00000100, 8, 58),
    (0b00000101, 8, 54), (0b00000110, 8, 46), (0b00000111, 8, 30), (0b00001000, 8, 57), (0b00001001, 8, 53), (0b00001010, 8, 45),
    (0b00001011, 8, 29), (0b00001100, 8, 38), (0b00001101, 8, 26), (0b00001110, 8, 37), (0b00001111, 8, 25), (0b00010000, 8, 43),
    (0b00010001, 8, 23), (0b00010010, 8, 51), (0b00010011, 8, 15), (0b00010100, 8, 42), (0b00010101, 8, 22), (0b00010110, 8, 50),
    (0b00010111, 8, 14), (0b00011000, 8, 41), (0b00011001, 8, 21), (0b00011010, 8, 49), (0b00011011, 8, 13), (0b00011100, 8, 35),
    (0b00011101, 8, 19), (0b00011110, 8, 11), (0b00011111, 8, 7), (0b000000010, 9, 39), (0b000000011, 9, 27), (0b000000100, 9, 59),
    (0b000000101, 9, 55), (0b000000110, 9, 47), (0b000000111, 9, 31),
];
#[rustfmt::skip]
const MOTION: [Code; 33] = [
    (0b1, 1, 0), (0b010, 3, 1), (0b011, 3, -1), (0b0010, 4, 2), (0b0011, 4, -2), (0b00010, 5, 3),
    (0b00011, 5, -3), (0b0000110, 7, 4), (0b0000111, 7, -4), (0b00000110, 8, 7), (0b00000111, 8, -7), (0b00001000, 8, 6),
    (0b00001001, 8, -6), (0b00001010, 8, 5), (0b00001011, 8, -5), (0b0000010010, 10, 10), (0b0000010011, 10, -10), (0b0000010100, 10, 9),
    (0b0000010101, 10, -9), (0b0000010110, 10, 8), (0b0000010111, 10, -8), (0b00000011000, 11, 16), (0b00000011001, 11, -16), (0b00000011010, 11, 15),
    (0b00000011011, 11, -15), (0b00000011100, 11, 14), (0b00000011101, 11, -14), (0b00000011110, 11, 13), (0b00000011111, 11, -13), (0b00000100000, 11, 12),
    (0b00000100001, 11, -12), (0b00000100010, 11, 11), (0b00000100011, 11, -11),
];
#[rustfmt::skip]
const DC_LUMA: [Code; 9] = [
    (0b00, 2, 1), (0b01, 2, 2), (0b100, 3, 0), (0b101, 3, 3), (0b110, 3, 4), (0b1110, 4, 5),
    (0b11110, 5, 6), (0b111110, 6, 7), (0b1111110, 7, 8),
];
#[rustfmt::skip]
const DC_CHROMA: [Code; 9] = [
    (0b00, 2, 0), (0b01, 2, 1), (0b10, 2, 2), (0b110, 3, 3), (0b1110, 4, 4), (0b11110, 5, 5),
    (0b111110, 6, 6), (0b1111110, 7, 7), (0b11111110, 8, 8),
];
#[rustfmt::skip]
const COEFF: [Code; 112] = [
    (0b1, 1, 0x0001), (0b011, 3, 0x0101), (0b0100, 4, 0x0002), (0b0101, 4, 0x0201),
    (0b00101, 5, 0x0003), (0b00110, 5, 0x0401), (0b00111, 5, 0x0301), (0b000001, 6, 0xffff),
    (0b000100, 6, 0x0701), (0b000101, 6, 0x0601), (0b000110, 6, 0x0102), (0b000111, 6, 0x0501),
    (0b0000100, 7, 0x0202), (0b0000101, 7, 0x0901), (0b0000110, 7, 0x0004), (0b0000111, 7, 0x0801),
    (0b00100000, 8, 0x0d01), (0b00100001, 8, 0x0006), (0b00100010, 8, 0x0c01), (0b00100011, 8, 0x0b01),
    (0b00100100, 8, 0x0302), (0b00100101, 8, 0x0103), (0b00100110, 8, 0x0005), (0b00100111, 8, 0x0a01),
    (0b0000001000, 10, 0x1001), (0b0000001001, 10, 0x0502), (0b0000001010, 10, 0x0007), (0b0000001011, 10, 0x0203),
    (0b0000001100, 10, 0x0104), (0b0000001101, 10, 0x0f01), (0b0000001110, 10, 0x0e01), (0b0000001111, 10, 0x0402),
    (0b000000010000, 12, 0x000b), (0b000000010001, 12, 0x0802), (0b000000010010, 12, 0x0403), (0b000000010011, 12, 0x000a),
    (0b000000010100, 12, 0x0204), (0b000000010101, 12, 0x0702), (0b000000010110, 12, 0x1501), (0b000000010111, 12, 0x1401),
    (0b000000011000, 12, 0x0009), (0b000000011001, 12, 0x1301), (0b000000011010, 12, 0x1201), (0b000000011011, 12, 0x0105),
    (0b000000011100, 12, 0x0303), (0b000000011101, 12, 0x0008), (0b000000011110, 12, 0x0602), (0b000000011111, 12, 0x1101),
    (0b0000000010000, 13, 0x0a02), (0b0000000010001, 13, 0x0902), (0b0000000010010, 13, 0x0503), (0b0000000010011, 13, 0x0304),
    (0b0000000010100, 13, 0x0205), (0b0000000010101, 13, 0x0107), (0b0000000010110, 13, 0x0106), (0b0000000010111, 13, 0x000f),
    (0b0000000011000, 13, 0x000e), (0b0000000011001, 13, 0x000d), (0b0000000011010, 13, 0x000c), (0b0000000011011, 13, 0x1a01),
    (0b0000000011100, 13, 0x1901), (0b0000000011101, 13, 0x1801), (0b0000000011110, 13, 0x1701), (0b0000000011111, 13, 0x1601),
    (0b00000000010000, 14, 0x001f), (0b00000000010001, 14, 0x001e), (0b00000000010010, 14, 0x001d), (0b00000000010011, 14, 0x001c),
    (0b00000000010100, 14, 0x001b), (0b00000000010101, 14, 0x001a), (0b00000000010110, 14, 0x0019), (0b00000000010111, 14, 0x0018),
    (0b00000000011000, 14, 0x0017), (0b00000000011001, 14, 0x0016), (0b00000000011010, 14, 0x0015), (0b00000000011011, 14, 0x0014),
    (0b00000000011100, 14, 0x0013), (0b00000000011101, 14, 0x0012), (0b00000000011110, 14, 0x0011), (0b00000000011111, 14, 0x0010),
    (0b000000000010000, 15, 0x0028), (0b000000000010001, 15, 0x0027), (0b000000000010010, 15, 0x0026), (0b000000000010011, 15, 0x0025),
    (0b000000000010100, 15, 0x0024), (0b000000000010101, 15, 0x0023), (0b000000000010110, 15, 0x0022), (0b000000000010111, 15, 0x0021),
    (0b000000000011000, 15, 0x0020), (0b000000000011001, 15, 0x010e), (0b000000000011010, 15, 0x010d), (0b000000000011011, 15, 0x010c),
    (0b000000000011100, 15, 0x010b), (0b000000000011101, 15, 0x010a), (0b000000000011110, 15, 0x0109), (0b000000000011111, 15, 0x0108),
    (0b0000000000010000, 16, 0x0112), (0b0000000000010001, 16, 0x0111), (0b0000000000010010, 16, 0x0110), (0b0000000000010011, 16, 0x010f),
    (0b0000000000010100, 16, 0x0603), (0b0000000000010101, 16, 0x1002), (0b0000000000010110, 16, 0x0f02), (0b0000000000010111, 16, 0x0e02),
    (0b0000000000011000, 16, 0x0d02), (0b0000000000011001, 16, 0x0c02), (0b0000000000011010, 16, 0x0b02), (0b0000000000011011, 16, 0x1f01),
    (0b0000000000011100, 16, 0x1e01), (0b0000000000011101, 16, 0x1d01), (0b0000000000011110, 16, 0x1c01), (0b0000000000011111, 16, 0x1b01),
];
