// SPDX-License-Identifier: GPL-2.0-or-later

//! Decodes and mixes the sounds of a game.
//!
//! There is no audio device and no thread here. The host asks [`Mixer::render`] for the
//! next samples whenever its device needs them, so results can be tested exactly.

mod decode;
mod midi;
mod mixer;

pub use decode::{SoundError, decode};
pub use midi::{MidiPlayer, SoundBank};
pub use mixer::{Finished, Mixer, Playback, Slot};

/// One sample for the left and one for the right ear. Full scale is 1.0.
pub type Frame = [f32; 2];

/// Something that produces sound at the output rate it was created with.
pub trait Source: Send {
    /// Writes the next frames and returns how many. Fewer than asked for, including 0,
    /// means the sound has ended.
    fn read(&mut self, out: &mut [Frame]) -> usize;

    /// Continues from this many seconds after the start. A position past the end behaves
    /// like the end.
    fn seek(&mut self, seconds: f64);
}
