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

//! The inverse cosine transform. Its input is already multiplied by the premultiplier
//! matrix.

use std::num::Wrapping;

/// Damaged data must not overflow, so the arithmetic wraps.
type N = Wrapping<i32>;

#[inline(always)]
fn scale(value: N, factor: i32) -> N {
    value * Wrapping(factor)
}

#[inline(always)]
fn transform([m0, a1, a2, a3, b1, a5, a6, a7]: [N; 8]) -> [N; 8] {
    let half = Wrapping(128);
    let b3 = a2 + a6;
    let b4 = a5 - a3;
    let tmp1 = a1 + a7;
    let tmp2 = a3 + a5;
    let b6 = a1 - a7;
    let b7 = tmp1 + tmp2;
    let x4 = ((scale(b6, 473) - scale(b4, 196) + half) >> 8) - b7;
    let x0 = x4 - ((scale(tmp1 - tmp2, 362) + half) >> 8);
    let x1 = m0 - b1;
    let x2 = ((scale(a2 - a6, 362) + half) >> 8) - b3;
    let x3 = m0 + b1;
    let y3 = x1 + x2;
    let y4 = x3 + b3;
    let y5 = x1 - x2;
    let y6 = x3 - b3;
    let y7 = -x0 - ((scale(b4, 473) + scale(b6, 196) + half) >> 8);
    [
        b7 + y4,
        x4 + y3,
        y5 - x0,
        y6 - y7,
        y6 + y7,
        x0 + y5,
        y3 - x4,
        y4 - b7,
    ]
}

/// Transforms a block in place. Columns and rows that only have a first value, which
/// are common, are filled with it directly.
pub(crate) fn idct(block: &mut [i32; 64]) {
    for column in 0..8 {
        let input: [i32; 8] = std::array::from_fn(|row| block[row * 8 + column]);
        if input[1..].iter().fold(0, |all, &v| all | v) == 0 {
            for row in 1..8 {
                block[row * 8 + column] = input[0];
            }
        } else {
            let output = transform(input.map(Wrapping));
            for row in 0..8 {
                block[row * 8 + column] = output[row].0;
            }
        }
    }
    let round = |v: N| ((v + Wrapping(128)) >> 8).0;
    for row in block.as_chunks_mut::<8>().0 {
        if row[1..].iter().fold(0, |all, &v| all | v) == 0 {
            *row = [round(Wrapping(row[0])); 8];
        } else {
            *row = transform(row.map(Wrapping)).map(round);
        }
    }
}
