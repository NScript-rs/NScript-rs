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

//! YCbCr to RGB, by BT.601 with the limited range.

/// The high half of the product.
#[inline(always)]
fn high(a: i16, b: i16) -> i16 {
    ((i32::from(a) * i32::from(b)) >> 16) as i16
}

/// What the two chroma values of a pair of pixels add to red, green and blue.
#[inline(always)]
fn chroma(cb: u8, cr: u8) -> [i16; 3] {
    let cb = i16::from(cb) - 128;
    let cr = i16::from(cr) - 128;
    [
        // cr * 104597 >> 16
        2 * cr + high(cr, -26475),
        // (cb * 25674 + cr * 53278) >> 16
        ((i32::from(cb) * 25674 + i32::from(cr) * 53278) >> 16) as i16,
        // cb * 132201 >> 16
        2 * cb + high(cb, 1129),
    ]
}

#[inline(always)]
fn pixel(y: u8, [r, g, b]: [i16; 3]) -> u32 {
    let y = i16::from(y) - 16;
    // y * 76309 >> 16
    let y = y + high(y, 10773);
    let clamp = |v: i16| v.clamp(0, 255) as u32;
    0xff00_0000 | clamp(y + r) << 16 | clamp(y - g) << 8 | clamp(y + b)
}

/// Converts one row. `cb` and `cr` hold a value for every two pixels.
pub(crate) fn row(y: &[u8], cb: &[u8], cr: &[u8], out: &mut [u32]) {
    let (out_blocks, out_rest) = out.as_chunks_mut::<16>();
    let (y_blocks, y_rest) = y.as_chunks::<16>();
    let (cb_blocks, _) = cb.as_chunks::<8>();
    let (cr_blocks, _) = cr.as_chunks::<8>();
    let done = out_blocks.len().min(y_blocks.len());
    for (((out, y), cb), cr) in out_blocks
        .iter_mut()
        .zip(y_blocks)
        .zip(cb_blocks)
        .zip(cr_blocks)
    {
        let mut add = [[0; 16]; 3];
        for i in 0..8 {
            let [r, g, b] = chroma(cb[i], cr[i]);
            (add[0][2 * i], add[0][2 * i + 1]) = (r, r);
            (add[1][2 * i], add[1][2 * i + 1]) = (g, g);
            (add[2][2 * i], add[2][2 * i + 1]) = (b, b);
        }
        for i in 0..16 {
            out[i] = pixel(y[i], [add[0][i], add[1][i], add[2][i]]);
        }
    }
    for (x, (out, &y)) in out_rest.iter_mut().zip(y_rest).enumerate() {
        let at = done * 8 + x / 2;
        *out = pixel(y, chroma(cb[at], cr[at]));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The shortened products give what pl_mpeg computes.
    #[test]
    fn matches_the_full_products() {
        for y in 0..=255u8 {
            let y = i32::from(y) - 16;
            let short = i16::try_from(y).unwrap() + high(y as i16, 10773);
            assert_eq!(i32::from(short), (y * 76309) >> 16);
        }
        for c in 0..=255u8 {
            let [r, _, b] = chroma(c, c);
            let c = i32::from(c) - 128;
            assert_eq!(i32::from(r), (c * 104_597) >> 16);
            assert_eq!(i32::from(b), (c * 132_201) >> 16);
        }
    }
}
