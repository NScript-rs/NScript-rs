// SPDX-License-Identifier: GPL-2.0-or-later

//! Copies pictures into the buffers of a `Surface`. The system enlarges them when it puts the
//! screen together.

use std::{error::Error, mem::MaybeUninit};

use ndk::{hardware_buffer_format::HardwareBufferFormat, native_window::NativeWindow};
use nscript_render::Surface;

use super::Target;

pub type Window = NativeWindow;

pub struct Screen {
    window: NativeWindow,
    /// Size of the place in pixels of the phone.
    size: (u32, u32),
    smooth: bool,
    /// Size of the buffers.
    buffers: (u32, u32),
}

impl Screen {
    pub fn open(target: Target, smooth: bool) -> Result<Self, Box<dyn Error>> {
        Ok(Self {
            window: target.window,
            size: (target.width, target.height),
            smooth,
            buffers: (0, 0),
        })
    }

    /// The system always enlarges smoothly, so for sharp pixels the buffers are as large as
    /// the place.
    pub fn set_smooth(&mut self, smooth: bool) {
        self.smooth = smooth;
    }

    /// Returns whether the picture was shown.
    pub fn show(&mut self, picture: &Surface) -> Result<bool, Box<dyn Error>> {
        let size = (picture.width(), picture.height());
        let is_enlarged = self.size.0 > size.0;
        let buffers = match self.smooth || !is_enlarged {
            true => size,
            false => self.size,
        };
        if buffers != self.buffers {
            let format = HardwareBufferFormat::R8G8B8X8_UNORM;
            self.window
                .set_buffers_geometry(buffers.0 as i32, buffers.1 as i32, Some(format))?;
            self.buffers = buffers;
        }
        let mut buffer = self.window.lock(None)?;
        let height = buffer.height();
        let lines = buffer.lines().ok_or("the screen has unknown colours")?;
        let rows = picture.pixels().chunks_exact(size.0 as usize);
        if buffers == size {
            lines.zip(rows).for_each(|(line, row)| copy(line, row));
        } else {
            let rows: Vec<_> = rows.collect();
            for (y, line) in lines.enumerate() {
                enlarge(line, rows[y * rows.len() / height]);
            }
        }
        Ok(true)
    }
}

/// `0xAARRGGBB` as red, green, blue and one unused byte.
fn bytes(pixel: u32) -> [MaybeUninit<u8>; 4] {
    let [_, r, g, b] = pixel.to_be_bytes();
    [r, g, b, 255].map(MaybeUninit::new)
}

fn copy(line: &mut [MaybeUninit<u8>], row: &[u32]) {
    let (line, _) = line.as_chunks_mut();
    for (out, &pixel) in line.iter_mut().zip(row) {
        *out = bytes(pixel);
    }
}

/// Repeats pixels to fill the line.
fn enlarge(line: &mut [MaybeUninit<u8>], row: &[u32]) {
    let (line, _) = line.as_chunks_mut();
    let width = line.len();
    for (x, out) in line.iter_mut().enumerate() {
        *out = bytes(row[x * row.len() / width]);
    }
}
