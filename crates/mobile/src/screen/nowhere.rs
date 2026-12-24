// SPDX-License-Identifier: GPL-2.0-or-later

//! For tests on a computer, which show nothing.

use std::error::Error;

use nscript_render::Surface;

use super::Target;

pub struct Window;

pub struct Screen;

impl Screen {
    pub fn open(_: Target, _smooth: bool) -> Result<Self, Box<dyn Error>> {
        Ok(Self)
    }

    pub fn set_smooth(&mut self, _: bool) {}

    pub fn show(&mut self, _: &Surface) -> Result<bool, Box<dyn Error>> {
        Ok(true)
    }
}
