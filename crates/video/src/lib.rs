// SPDX-License-Identifier: GPL-2.0-or-later

//! Movies: the pictures of an MPEG-1 video stream and the sound beside it, from a program
//! stream or a bare video stream, and MPEG-4 video of the Simple Profile from an MP4 file.
//!
//! There is no clock and no thread here. The host asks for the next picture when it
//! wants one, and can leave out the conversion to RGB when it is late.

mod bits;
mod convert;
mod demux;
mod idct;
mod motion;
mod mp4;
mod mpeg4;
mod mpeg4_vlc;
mod simple_idct;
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
    /// None of the formats that can be decoded.
    Unknown,
    Mpeg2,
    /// MPEG-4 video that needs something beyond the Simple Profile, or another codec.
    Unsupported(&'static str),
    /// There is no video in the file.
    NoVideo,
    BadHeader(&'static str),
}

impl fmt::Display for MovieError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MovieError::Unknown => f.write_str("neither an MPEG-1 movie nor an MP4 file"),
            MovieError::Mpeg2 => f.write_str("MPEG-2 movies are not supported"),
            MovieError::Unsupported(what) => write!(f, "movies with {what} are not supported"),
            MovieError::NoVideo => f.write_str("movie without video"),
            MovieError::BadHeader(why) => write!(f, "broken video header: {why}"),
        }
    }
}

impl std::error::Error for MovieError {}

/// A movie and how far it has been decoded.
pub struct Movie {
    video: Video,
    audio: Vec<u8>,
    audio_delay_ms: i64,
    shown: u64,
}

enum Video {
    Mpeg1 {
        data: Vec<u8>,
        /// The first sequence header, and where it is.
        sequence: Sequence,
        start: usize,
        /// The number of pictures in the data.
        pictures: u64,
        decoder: Box<Decoder>,
        at: usize,
    },
    Mpeg4 {
        data: Vec<u8>,
        layer: mpeg4::Layer,
        track: mp4::Track,
        decoder: mpeg4::Decoder,
    },
}

impl Movie {
    /// Takes a whole file. The first video and the first sound stream are used.
    pub fn open(data: Vec<u8>) -> Result<Movie, MovieError> {
        if mp4::is_mp4(&data) {
            Self::open_mp4(data)
        } else {
            Self::open_mpeg1(data)
        }
    }

    fn open_mpeg1(data: Vec<u8>) -> Result<Movie, MovieError> {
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
            video: Video::Mpeg1 {
                data: video,
                sequence,
                start,
                pictures,
                decoder: Box::new(Decoder::new(sequence)),
                at: start,
            },
            audio: streams.audio,
            audio_delay_ms: streams.audio_delay_ms,
            shown: 0,
        })
    }

    fn open_mp4(data: Vec<u8>) -> Result<Movie, MovieError> {
        let mp4::Mp4 { video, sound } = mp4::read(&data)?;
        if !video.is_mpeg4_video() {
            return Err(MovieError::Unsupported("another codec than MPEG-4 Part 2"));
        }
        let samples = || video.samples.iter().map(|(place, _)| &data[place.clone()]);
        // The setup belongs into the index, but it can also stand before the first picture.
        let layer = mpeg4::Layer::find(&video.setup)
            .or_else(|| samples().next().and_then(mpeg4::Layer::find))
            .ok_or(MovieError::BadHeader("no size"))??;
        if samples().any(mpeg4::is_unsupported) {
            return Err(MovieError::Unsupported("pictures between two others"));
        }
        Ok(Movie {
            audio: sound.as_ref().map_or(Vec::new(), |s| s.sound_stream(&data)),
            audio_delay_ms: sound.map_or(0, |sound| sound.start_ms() - video.start_ms()),
            video: Video::Mpeg4 {
                decoder: mpeg4::Decoder::new(layer),
                layer,
                track: video,
                data,
            },
            shown: 0,
        })
    }

    pub fn width(&self) -> u32 {
        match &self.video {
            Video::Mpeg1 { sequence, .. } => sequence.width,
            Video::Mpeg4 { layer, .. } => layer.width,
        }
    }

    pub fn height(&self) -> u32 {
        match &self.video {
            Video::Mpeg1 { sequence, .. } => sequence.height,
            Video::Mpeg4 { layer, .. } => layer.height,
        }
    }

    /// Whether the shape of the picture is that of its width and height. MPEG-1 movies often
    /// have wide or narrow pixels, and rely on filling the screen.
    pub fn has_square_pixels(&self) -> bool {
        matches!(self.video, Video::Mpeg4 { .. })
    }

    /// Pictures a second, on average.
    pub fn picture_rate(&self) -> f64 {
        match &self.video {
            Video::Mpeg1 { sequence, .. } => {
                let (pictures, seconds) = sequence.rate;
                f64::from(pictures) / f64::from(seconds)
            }
            Video::Mpeg4 { track, .. } => track.rate(),
        }
    }

    /// How long all the pictures take.
    pub fn duration_ms(&self) -> u64 {
        match &self.video {
            Video::Mpeg1 { pictures, .. } => self.time_ms(*pictures),
            Video::Mpeg4 { track, .. } => track.duration_ms(),
        }
    }

    fn time_ms(&self, picture: u64) -> u64 {
        match &self.video {
            Video::Mpeg1 { sequence, .. } => {
                let (pictures, seconds) = sequence.rate;
                picture * 1000 * u64::from(seconds) / u64::from(pictures)
            }
            Video::Mpeg4 { track, .. } => track.time_ms(picture as usize),
        }
    }

    /// Decodes the next picture to show, or `None` at the end. Each one has to be
    /// decoded, because later ones build on it.
    pub fn next_frame(&mut self) -> Option<Frame<'_>> {
        let (time_ms, end_ms) = (self.time_ms(self.shown), self.time_ms(self.shown + 1));
        let (width, height) = (self.width(), self.height());
        let (stride, planes) = match &mut self.video {
            Video::Mpeg1 {
                data, decoder, at, ..
            } => {
                let shown: Shown = decoder.next(data, at)?;
                (decoder.stride(), decoder.planes(shown))
            }
            Video::Mpeg4 {
                data,
                track,
                decoder,
                ..
            } => {
                let (place, _) = track.samples.get(self.shown as usize)?;
                decoder.decode(&data[place.clone()]);
                (decoder.stride(), decoder.planes())
            }
        };
        self.shown += 1;
        Some(Frame {
            time_ms,
            end_ms,
            width,
            height,
            stride,
            planes,
        })
    }

    /// Goes back to the first picture.
    pub fn rewind(&mut self) {
        match &mut self.video {
            Video::Mpeg1 {
                sequence,
                start,
                decoder,
                at,
                ..
            } => {
                decoder.reset(*sequence);
                *at = *start;
            }
            Video::Mpeg4 { decoder, .. } => decoder.reset(),
        }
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
    end_ms: u64,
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

    /// When the next picture is due, or the movie ends.
    pub fn end_ms(&self) -> u64 {
        self.end_ms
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
        // A side has at most 13 bits in the header, far within what a surface can have.
        Surface::from_pixels(self.width, self.height, pixels).expect("size fits")
    }
}
