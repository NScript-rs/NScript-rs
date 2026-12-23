// SPDX-License-Identifier: GPL-2.0-or-later

//! Splitting large pictures over threads by rows.

use std::{num::NonZero, sync::LazyLock, thread};

/// The least work, in pixels, that each thread should have.
const PIXELS_PER_THREAD: usize = 1 << 17;

static CORES: LazyLock<usize> =
    LazyLock::new(|| thread::available_parallelism().map_or(1, NonZero::get));

/// Calls `draw` on runs of whole rows that together make up `pixels`, with the number of the
/// first row of each. `work` is how many pixels will be drawn: small amounts stay on this
/// thread.
pub(crate) fn in_bands(
    pixels: &mut [u32],
    stride: usize,
    work: usize,
    draw: impl Fn(usize, &mut [u32]) + Sync,
) {
    let rows = pixels.len() / stride.max(1);
    let threads = (work / PIXELS_PER_THREAD).min(*CORES).min(rows);
    if threads <= 1 {
        return draw(0, pixels);
    }
    let height = rows.div_ceil(threads);
    thread::scope(|scope| {
        let draw = &draw;
        let mut bands = pixels.chunks_mut(height * stride).enumerate();
        let own = bands.next();
        for (i, band) in bands {
            scope.spawn(move || draw(i * height, band));
        }
        if let Some((_, band)) = own {
            draw(0, band);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_row_once() {
        for (stride, rows) in [(1, 0), (7, 1), (1000, 3), (1024, 1025), (1, 1 << 19)] {
            let mut pixels = vec![0; stride * rows];
            in_bands(&mut pixels, stride, stride * rows, |first, band| {
                for (y, row) in (first..).zip(band.chunks_exact_mut(stride)) {
                    row.iter_mut().for_each(|p| *p += y as u32 + 1);
                }
            });
            let want = (0..rows).flat_map(|y| std::iter::repeat_n(y as u32 + 1, stride));
            assert!(pixels.into_iter().eq(want));
        }
    }
}
