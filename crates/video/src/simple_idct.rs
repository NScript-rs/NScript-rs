// SPDX-License-Identifier: GPL-2.0-or-later
// Ported from FFmpeg (simple_idct_template.c), Copyright (c) 2001 Michael Niedermayer, under
// the GNU Lesser General Public License, version 2.1 or later.

//! An inverse cosine transform with small errors. In MPEG-4 movies hundreds of pictures build
//! on each other, so errors would add up.

use std::num::Wrapping;

/// Damaged data must not overflow, so the arithmetic wraps.
type N = Wrapping<i32>;

/// `cos(i * pi / 16) * sqrt(2) * 2^14`
const W: [N; 8] = [
    Wrapping(0),
    Wrapping(22725),
    Wrapping(21407),
    Wrapping(19266),
    Wrapping(16383),
    Wrapping(12873),
    Wrapping(8867),
    Wrapping(4520),
];
const ROW_SHIFT: usize = 11;
const COLUMN_SHIFT: usize = 20;

#[inline(always)]
fn transform(v: [N; 8], round: N, shift: usize) -> [i32; 8] {
    let base = W[4] * v[0] + round;
    let (half, near, far) = (
        W[4] * v[4],
        W[2] * v[2] + W[6] * v[6],
        W[6] * v[2] - W[2] * v[6],
    );
    let a = [
        base + half + near,
        base - half + far,
        base - half - far,
        base + half - near,
    ];
    let b = [
        W[1] * v[1] + W[3] * v[3] + W[5] * v[5] + W[7] * v[7],
        W[3] * v[1] - W[7] * v[3] - W[1] * v[5] - W[5] * v[7],
        W[5] * v[1] - W[1] * v[3] + W[7] * v[5] + W[3] * v[7],
        W[7] * v[1] - W[5] * v[3] + W[3] * v[5] - W[1] * v[7],
    ];
    std::array::from_fn(|i| match i {
        0..4 => (a[i] + b[i]) >> shift,
        _ => (a[7 - i] - b[7 - i]) >> shift,
    })
    .map(|v: N| v.0)
}

/// Transforms a block in place.
pub(crate) fn idct(block: &mut [i32; 64]) {
    for row in block.as_chunks_mut::<8>().0 {
        if row[1..].iter().fold(0, |all, &v| all | v) == 0 {
            *row = [row[0] * 8; 8];
        } else {
            *row = transform(row.map(Wrapping), Wrapping(1 << (ROW_SHIFT - 1)), ROW_SHIFT);
        }
    }
    // Rounded as part of the first value.
    let round = Wrapping((1 << (COLUMN_SHIFT - 1)) / W[4].0) * W[4];
    // All columns at once, which the compiler turns into vector instructions.
    let rows = block.as_chunks::<8>().0;
    let columns: [[i32; 8]; 8] = std::array::from_fn(|column| {
        let input = std::array::from_fn(|row| Wrapping(rows[row][column]));
        transform(input, round, COLUMN_SHIFT)
    });
    for (row, out) in block.as_chunks_mut::<8>().0.iter_mut().enumerate() {
        *out = std::array::from_fn(|column| columns[column][row]);
    }
}
