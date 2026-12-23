// SPDX-License-Identifier: GPL-2.0-or-later

//! MPEG-1 movies: the pictures of an MPEG-1 video stream and the sound beside it,
//! from a program stream or a bare video stream.
//!
//! There is no clock and no thread here. The host asks for the next picture when it
//! wants one, and can leave out the conversion to RGB when it is late.

mod bits;
mod convert;
mod demux;
mod idct;
mod motion;
mod video;
mod vlc;

use std::fmt;

use nscript_audio::{SoundError, Source};
use nscript_render::Surface;

use bits::next_start_code;
use video::{Decoder, PICTURE, Planes, SEQUENCE, Sequence, Shown};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum MovieError {
    /// Neither an MPEG program stream nor an MPEG video stream.
    Unknown,
    Mpeg2,
    /// There is no video in the program stream.
    NoVideo,
    BadHeader(&'static str),
}

impl fmt::Display for MovieError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MovieError::Unknown => f.write_str("not an MPEG-1 movie"),
            MovieError::Mpeg2 => f.write_str("MPEG-2 movies are not supported"),
            MovieError::NoVideo => f.write_str("movie without video"),
            MovieError::BadHeader(why) => write!(f, "broken video header: {why}"),
        }
    }
}

impl std::error::Error for MovieError {}

/// A movie and how far it has been decoded.
pub struct Movie {
    video: Vec<u8>,
    audio: Vec<u8>,
    audio_delay_ms: i64,
    /// The first sequence header, and where it is.
    sequence: Sequence,
    start: usize,
    /// The number of pictures in the data.
    pictures: u64,
    decoder: Decoder,
    at: usize,
    shown: u64,
}

impl Movie {
    /// Takes a whole file. The first video and the first sound stream are used.
    pub fn open(data: Vec<u8>) -> Result<Movie, MovieError> {
        let streams = demux::demux(data)?;
        let video = streams.video;

        let mut start = None;
        let mut pictures = 0;
        let mut at = 0;
        while let Some(code_at) = next_start_code(&video, at) {
            match video[code_at + 3] {
                SEQUENCE => {
                    start.get_or_insert(code_at);
                }
                PICTURE if start.is_some() => pictures += 1,
                _ => {}
            }
            at = code_at + 4;
        }
        let start = start.ok_or(MovieError::NoVideo)?;
        let sequence = Sequence::read(&video, start)?;
        // MPEG-2 has an extension right after the sequence header.
        if next_start_code(&video, start + 4).is_some_and(|next| video[next + 3] == 0xb5) {
            return Err(MovieError::Mpeg2);
        }

        Ok(Movie {
            video,
            audio: streams.audio,
            audio_delay_ms: streams.audio_delay_ms,
            sequence,
            start,
            pictures,
            decoder: Decoder::new(sequence),
            at: start,
            shown: 0,
        })
    }

    pub fn width(&self) -> u32 {
        self.sequence.width
    }

    pub fn height(&self) -> u32 {
        self.sequence.height
    }

    /// Pictures a second.
    pub fn picture_rate(&self) -> f64 {
        let (pictures, seconds) = self.sequence.rate;
        f64::from(pictures) / f64::from(seconds)
    }

    /// How long all the pictures take.
    pub fn duration_ms(&self) -> u64 {
        self.time_ms(self.pictures)
    }

    fn time_ms(&self, picture: u64) -> u64 {
        let (pictures, seconds) = self.sequence.rate;
        picture * 1000 * u64::from(seconds) / u64::from(pictures)
    }

    /// Decodes the next picture to show, or `None` at the end. Each one has to be
    /// decoded, because later ones build on it.
    pub fn next_frame(&mut self) -> Option<Frame<'_>> {
        let shown: Shown = self.decoder.next(&self.video, &mut self.at)?;
        let time_ms = self.time_ms(self.shown);
        self.shown += 1;
        Some(Frame {
            time_ms,
            width: self.sequence.width,
            height: self.sequence.height,
            stride: self.decoder.stride(),
            planes: self.decoder.planes(shown),
        })
    }

    /// Goes back to the first picture.
    pub fn rewind(&mut self) {
        self.decoder.reset(self.sequence);
        self.at = self.start;
        self.shown = 0;
    }

    /// The sound, from its start, at `rate` Hz. `None` if the movie has none.
    ///
    /// # Panics
    /// If `rate` is outside what [`nscript_audio::decode`] accepts.
    pub fn sound(&self, rate: u32) -> Option<Result<Box<dyn Source>, SoundError>> {
        (!self.audio.is_empty()).then(|| nscript_audio::decode(self.audio.clone(), rate))
    }

    /// How much later than the first picture the sound starts. Negative if it starts
    /// earlier.
    pub fn sound_delay_ms(&self) -> i64 {
        self.audio_delay_ms
    }
}

/// One plane of a picture. Row `y` starts at `y * stride` and may be longer than what
/// is visible.
#[derive(Debug, Clone, Copy)]
pub struct Plane<'a> {
    pub data: &'a [u8],
    pub stride: usize,
    pub width: u32,
    pub height: u32,
}

/// A decoded picture, with a chroma value for every 2x2 pixels.
pub struct Frame<'a> {
    time_ms: u64,
    width: u32,
    height: u32,
    stride: usize,
    planes: &'a Planes,
}

impl<'a> Frame<'a> {
    /// When to show it, counted from the first picture.
    pub fn time_ms(&self) -> u64 {
        self.time_ms
    }

    pub fn y(&self) -> Plane<'a> {
        Plane {
            data: &self.planes.y,
            stride: self.stride,
            width: self.width,
            height: self.height,
        }
    }

    pub fn cb(&self) -> Plane<'a> {
        self.chroma(&self.planes.cb)
    }

    pub fn cr(&self) -> Plane<'a> {
        self.chroma(&self.planes.cr)
    }

    fn chroma(&self, data: &'a [u8]) -> Plane<'a> {
        Plane {
            data,
            stride: self.stride / 2,
            width: self.width.div_ceil(2),
            height: self.height.div_ceil(2),
        }
    }

    /// The picture as opaque pixels.
    pub fn to_surface(&self) -> Surface {
        let width = self.width as usize;
        let mut pixels = vec![0; width * self.height as usize];
        let (cb, cr) = (self.cb(), self.cr());
        for (y, out) in pixels.chunks_exact_mut(width).enumerate() {
            let chroma = y / 2 * cb.stride;
            convert::row(
                &self.planes.y[y * self.stride..][..width],
                &cb.data[chroma..][..cb.width as usize],
                &cr.data[chroma..][..cr.width as usize],
                out,
            );
        }
        // A side has 12 bits in the header, far within what a surface can have.
        Surface::from_pixels(self.width, self.height, pixels).expect("size fits")
    }
}
