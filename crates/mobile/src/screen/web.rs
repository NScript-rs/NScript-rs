// SPDX-License-Identifier: GPL-2.0-or-later

//! Hands the picture to the web page, whose canvas enlarges it.

use std::error::Error;

use nscript_render::Surface;

use super::Target;

pub struct Window;

#[derive(Default)]
pub struct Screen {
    /// Red, green, blue and alpha of each pixel, as a canvas wants them.
    bytes: Vec<[u8; 4]>,
}

impl Screen {
    pub fn open(_: Target, _smooth: bool) -> Result<Self, Box<dyn Error>> {
        Ok(Self::default())
    }

    /// The style of the canvas decides this.
    pub fn set_smooth(&mut self, _: bool) {}

    pub fn show(&mut self, picture: &Surface) -> Result<bool, Box<dyn Error>> {
        self.bytes.resize(picture.pixels().len(), [0; 4]);
        for (out, pixel) in self.bytes.iter_mut().zip(picture.pixels()) {
            // `0xAARRGGBB`; the screen has nothing behind it.
            *out = (pixel.rotate_left(8) | 0xff).to_be_bytes();
        }
        crate::web::show(self.bytes.as_flattened(), picture.width(), picture.height());
        Ok(true)
    }
}
