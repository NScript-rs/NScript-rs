// SPDX-License-Identifier: GPL-2.0-or-later

//! Sound in a web page. The page opens the audio device and asks for each piece of sound with
//! [`SoundPlayer::render`], so there is nothing to open here.

use std::{
    error::Error,
    sync::atomic::{AtomicU32, Ordering::Relaxed},
};

use nscript_audio::SoundBank;

use crate::SoundPlayer;

static RATE: AtomicU32 = AtomicU32::new(0);

/// Sets the sample rate of the page. 0 is for a page without sound.
pub fn set_page_rate(rate: u32) {
    RATE.store(rate, Relaxed);
}

/// Stands for the device of the page, which stops and goes on by itself.
pub struct Stream;

impl Stream {
    pub fn play(&self) -> Result<(), Box<dyn Error>> {
        Ok(())
    }

    pub fn pause(&self) -> Result<(), Box<dyn Error>> {
        Ok(())
    }
}

impl SoundPlayer {
    pub fn reopen(&self) -> Result<Stream, Box<dyn Error>> {
        Ok(Stream)
    }
}

pub fn open_device(bank: Option<SoundBank>) -> Result<(SoundPlayer, Stream), Box<dyn Error>> {
    match RATE.load(Relaxed) {
        0 => Err("no audio device".into()),
        rate => Ok((SoundPlayer::new(rate, bank), Stream)),
    }
}
