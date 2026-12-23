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

//! Motion compensation: copies a block of a reference picture, moved by a number of
//! half pixels.

/// One plane of a picture.
pub(crate) struct Reference<'a> {
    pub(crate) data: &'a [u8],
    pub(crate) stride: usize,
}

/// What happens to values between two pixels, and to what is there already.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mode {
    Copy,
    /// Halves are rounded down, not up.
    CopyDown,
    /// The mean with what is there already.
    Average,
}

/// Puts the `N`x`N` block of `from` that lies at `(x, y)`, counted in half pixels,
/// into `to`, whose rows are `stride` apart. Pixels outside the reference repeat its edge.
#[inline]
pub(crate) fn predict<const N: usize>(
    from: &Reference,
    x: isize,
    y: isize,
    mode: Mode,
    to: &mut [u8],
    stride: usize,
) {
    let (half_x, half_y) = (x & 1 != 0, y & 1 != 0);
    let (x, y) = (x >> 1, y >> 1);
    let height = from.data.len() / from.stride;
    let wide = N + usize::from(half_x);
    let high = N + usize::from(half_y);
    let inside =
        x >= 0 && y >= 0 && x as usize + wide <= from.stride && y as usize + high <= height;

    let mut edge;
    let (data, data_stride) = if inside {
        let start = y as usize * from.stride + x as usize;
        (&from.data[start..], from.stride)
    } else {
        // A block of the largest size, built from the nearest pixels.
        edge = [0; 17 * 17];
        let clamp = |v: isize, size: usize| v.clamp(0, size as isize - 1) as usize;
        for row in 0..high {
            let line = clamp(y.saturating_add(row as isize), height) * from.stride;
            for column in 0..wide {
                let column_from = clamp(x.saturating_add(column as isize), from.stride);
                edge[row * 17 + column] = from.data[line + column_from];
            }
        }
        (&edge[..], 17)
    };

    let draw = match mode {
        Mode::Copy => interpolate::<N, false, false>,
        Mode::CopyDown => interpolate::<N, false, true>,
        Mode::Average => interpolate::<N, true, false>,
    };
    draw(data, data_stride, half_x, half_y, to, stride);
}

#[inline]
fn interpolate<const N: usize, const AVERAGE: bool, const DOWN: bool>(
    data: &[u8],
    data_stride: usize,
    half_x: bool,
    half_y: bool,
    to: &mut [u8],
    stride: usize,
) {
    let row = |at: usize| -> &[u8; N] { data[at..].first_chunk().expect("block inside") };
    let down = u16::from(DOWN);
    let mean = |a: u8, b: u8| ((u16::from(a) + u16::from(b) + 1 - down) / 2) as u8;
    for y in 0..N {
        let at = y * data_stride;
        let line: [u8; N] = match (half_x, half_y) {
            (false, false) => *row(at),
            (true, false) => {
                let (a, b) = (row(at), row(at + 1));
                std::array::from_fn(|i| mean(a[i], b[i]))
            }
            (false, true) => {
                let (a, b) = (row(at), row(at + data_stride));
                std::array::from_fn(|i| mean(a[i], b[i]))
            }
            (true, true) => {
                let (a, b) = (row(at), row(at + 1));
                let (c, d) = (row(at + data_stride), row(at + data_stride + 1));
                std::array::from_fn(|i| {
                    let sum = u16::from(a[i]) + u16::from(b[i]) + u16::from(c[i]) + u16::from(d[i]);
                    ((sum + 2 - down) / 4) as u8
                })
            }
        };
        let out: &mut [u8; N] = to[y * stride..].first_chunk_mut().expect("block inside");
        if AVERAGE {
            for (out, new) in out.iter_mut().zip(line) {
                *out = mean(*out, new);
            }
        } else {
            *out = line;
        }
    }
}
