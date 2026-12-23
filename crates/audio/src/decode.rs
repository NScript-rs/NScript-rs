// SPDX-License-Identifier: GPL-2.0-or-later

//! Turns a sound file into a [`Source`]. The content alone decides the format.

use std::fmt;
use std::io::{self, Read, Seek, SeekFrom};
use std::sync::Arc;

use symphonia::core::codecs::audio::well_known::CODEC_ID_VORBIS;
use symphonia::core::codecs::audio::{AudioCodecParameters, AudioDecoder, AudioDecoderOptions};
use symphonia::core::errors::Error;
use symphonia::core::formats::{FormatOptions, FormatReader, TrackType};
use symphonia::core::io::{MediaSource, MediaSourceStream};
use symphonia::core::packet::Packet;
use symphonia::core::units::{Duration, Timestamp};
use symphonia::default::formats::{AdtsReader, MpaReader};

use crate::{Frame, Source};

const RATES: std::ops::RangeInclusive<u32> = 1000..=384_000;

#[derive(Debug)]
#[non_exhaustive]
pub enum SoundError {
    Unknown,
    /// It is a MIDI file: use `MidiPlayer`.
    Midi,
    Broken(String),
}

impl fmt::Display for SoundError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SoundError::Unknown => f.write_str("unknown sound format"),
            SoundError::Midi => f.write_str("MIDI file, which needs a SoundFont"),
            SoundError::Broken(why) => write!(f, "broken sound: {why}"),
        }
    }
}

impl std::error::Error for SoundError {}

fn broken(why: impl ToString) -> SoundError {
    SoundError::Broken(why.to_string())
}

/// Detects the format from the content and streams it at `rate` Hz.
pub fn decode(data: Vec<u8>, rate: u32) -> Result<Box<dyn Source>, SoundError> {
    assert!(RATES.contains(&rate), "output rate out of range");
    if data.starts_with(b"MThd") {
        return Err(SoundError::Midi);
    }
    if data.starts_with(b"RIFF") {
        return match data.get(8..12) {
            Some(b"RMID") => Err(SoundError::Midi),
            Some(b"WAVE") => wave(data, rate),
            _ => Err(SoundError::Unknown),
        };
    }
    if data.starts_with(b"OggS") {
        boxed(Stream::new(Input::ogg(&data)?)?, rate)
    } else if is_aac(&data) {
        let input = Input::Aac(Arc::new(data));
        boxed(Stream::new(input)?, rate)
    } else {
        let len = data.len();
        mpeg_audio(data, 0, len, rate)
    }
}

fn boxed(stream: impl Frames + 'static, rate: u32) -> Result<Box<dyn Source>, SoundError> {
    let source_rate = stream.rate();
    if !RATES.contains(&source_rate) {
        return Err(broken("sample rate out of range"));
    }
    let sound = Resampler::new(stream, rate);
    if sound.now.is_none() {
        return Err(broken("no audio data"));
    }
    Ok(Box::new(sound))
}

/// Frames at the rate of the file.
pub(crate) trait Frames: Send {
    fn rate(&self) -> u32;
    fn next(&mut self) -> Option<Frame>;
    /// Makes `next` return the frame with this index.
    fn seek(&mut self, frame: u64);
}

/// Linear interpolation from the rate of the frames to the output rate.
pub(crate) struct Resampler<F> {
    frames: F,
    rate: u32,
    now: Option<Frame>,
    after: Option<Frame>,
    /// Distance from `now` to the next output frame, in units of 1/`rate` source frames.
    phase: u64,
}

impl<F: Frames> Resampler<F> {
    pub(crate) fn new(frames: F, rate: u32) -> Self {
        let mut this = Resampler {
            frames,
            rate,
            now: None,
            after: None,
            phase: 0,
        };
        this.prime();
        this
    }

    fn prime(&mut self) {
        self.now = self.pull();
        self.after = self.now.and_then(|_| self.pull());
    }

    fn pull(&mut self) -> Option<Frame> {
        self.frames.next().map(|frame| frame.map(clean))
    }
}

/// Damaged files must not send infinities or NaN to the mixer.
fn clean(sample: f32) -> f32 {
    if sample.is_finite() {
        sample.clamp(-16.0, 16.0)
    } else {
        0.0
    }
}

impl<F: Frames> Source for Resampler<F> {
    fn read(&mut self, out: &mut [Frame]) -> usize {
        for (written, slot) in out.iter_mut().enumerate() {
            let Some(now) = self.now else {
                return written;
            };
            let after = self.after.unwrap_or(now);
            let t = self.phase as f32 / self.rate as f32;
            *slot = std::array::from_fn(|ear| now[ear] + (after[ear] - now[ear]) * t);

            self.phase += u64::from(self.frames.rate());
            while self.phase >= u64::from(self.rate) && self.now.is_some() {
                self.phase -= u64::from(self.rate);
                self.now = self.after;
                self.after = self.now.and_then(|_| self.pull());
            }
        }
        out.len()
    }

    fn seek(&mut self, seconds: f64) {
        let seconds = if seconds.is_finite() {
            seconds.max(0.0)
        } else {
            0.0
        };
        let output_frame = (seconds * f64::from(self.rate)).round() as u64;
        let position = u128::from(output_frame) * u128::from(self.frames.rate());
        let frame = position / u128::from(self.rate);
        self.phase = (position % u128::from(self.rate)) as u64;
        self.frames.seek(u64::try_from(frame).unwrap_or(u64::MAX));
        self.prime();
    }
}

// WAV. Parsed here because lengths in game files are often wrong, and so that damaged
// ADPCM blocks cannot overflow.

fn le16(data: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(
        data.get(at..at.checked_add(2)?)?.try_into().ok()?,
    ))
}

fn le32(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(
        data.get(at..at.checked_add(4)?)?.try_into().ok()?,
    ))
}

/// Whether a chunk that ends at `end` is followed by nothing or by another chunk.
fn ends_cleanly(data: &[u8], end: usize) -> bool {
    let next = end + (end & 1);
    if next >= data.len() {
        return true;
    }
    data.get(next..next + 4)
        .is_some_and(|id| id.iter().all(|b| (0x20..0x7f).contains(b)))
        && le32(data, next + 4).is_some_and(|n| n as usize <= data.len() - next - 8)
}

fn wave(data: Vec<u8>, rate: u32) -> Result<Box<dyn Source>, SoundError> {
    let mut format = None;
    let mut samples = None;
    let mut at = 12;
    while at + 8 <= data.len() && (format.is_none() || samples.is_none()) {
        let declared = le32(&data, at + 4).unwrap_or(0) as usize;
        let start = at + 8;
        let end = start + declared.min(data.len() - start);
        match &data[at..at + 4] {
            b"fmt " => format = Some(start..end),
            b"data" => samples = Some((start, end, end - start == declared)),
            _ => {}
        }
        at = end + ((end - start) & 1);
    }
    let format = &data[format.ok_or_else(|| broken("no fmt chunk"))?];
    let (start, end, whole) = samples.ok_or_else(|| broken("no data chunk"))?;
    if format.len() < 16 {
        return Err(broken("short fmt chunk"));
    }
    let word = |at| le16(format, at).unwrap_or(0);
    let mut tag = word(0);
    if tag == 0x0055 {
        let end = if whole && ends_cleanly(&data, end) {
            end
        } else {
            data.len()
        };
        return mpeg_audio(data, start, end, rate);
    }
    if tag == 0xfffe {
        tag = word(24);
    }

    let channels = usize::from(word(2));
    let source_rate = le32(format, 4).unwrap_or(0);
    let align = usize::from(word(12));
    let bits = usize::from(word(14));
    if channels == 0 || !RATES.contains(&source_rate) {
        return Err(broken("bad channel count or sample rate"));
    }

    let (codec, block_len, block_frames) = match tag {
        1 | 3 => {
            let mut width = bits.div_ceil(8);
            let supported = if tag == 1 {
                (1..=4).contains(&width)
            } else {
                width == 4 || width == 8
            };
            if !supported {
                return Err(broken("unsupported sample size"));
            }
            // Some files pad each sample, for example 24 bits in 4 bytes.
            if align % channels == 0 && (width..=4).contains(&(align / channels)) {
                width = align / channels;
            }
            let codec = if tag == 1 { Codec::Int } else { Codec::Float };
            (codec, width * channels, 1)
        }
        2 | 0x11 => {
            let header = if tag == 2 { 7 } else { 4 } * channels;
            if channels > 2 || bits != 4 || align <= header {
                return Err(broken("unsupported ADPCM layout"));
            }
            if tag == 2 {
                (
                    Codec::Ms(ms_coefficients(format)),
                    align,
                    (align - header) * 2 / channels + 2,
                )
            } else {
                (Codec::Ima, align, (align - header) / header * 8 + 1)
            }
        }
        _ => return Err(broken(format!("unsupported WAV format {tag:#06x}"))),
    };

    let wav = Wav {
        data,
        start,
        end,
        rate: source_rate,
        channels,
        codec,
        block_len,
        block_frames,
        position: 0,
        block: Vec::new(),
        cached: None,
    };
    boxed(wav, rate)
}

fn ms_coefficients(format: &[u8]) -> Vec<[i32; 2]> {
    let count = usize::from(le16(format, 20).unwrap_or(0)).min(256);
    let own: Vec<[i32; 2]> = (0..count)
        .map_while(|i| {
            let pair = |at| le16(format, at).map(|v| i32::from(v as i16));
            Some([pair(22 + i * 4)?, pair(24 + i * 4)?])
        })
        .collect();
    if own.is_empty() {
        vec![
            [256, 0],
            [512, -256],
            [0, 0],
            [192, 64],
            [240, 0],
            [460, -208],
            [392, -232],
        ]
    } else {
        own
    }
}

enum Codec {
    Int,
    Float,
    Ms(Vec<[i32; 2]>),
    Ima,
}

struct Wav {
    data: Vec<u8>,
    start: usize,
    end: usize,
    rate: u32,
    channels: usize,
    codec: Codec,
    block_len: usize,
    block_frames: usize,
    position: u64,
    block: Vec<Frame>,
    cached: Option<u64>,
}

impl Frames for Wav {
    fn rate(&self) -> u32 {
        self.rate
    }

    fn next(&mut self) -> Option<Frame> {
        let index = self.position / self.block_frames as u64;
        let at = usize::try_from(index)
            .ok()?
            .checked_mul(self.block_len)?
            .checked_add(self.start)?;
        if at >= self.end {
            return None;
        }
        let bytes = &self.data[at..self.end.min(at + self.block_len)];
        let frame = match &self.codec {
            Codec::Int | Codec::Float => {
                if bytes.len() < self.block_len {
                    return None;
                }
                let width = self.block_len / self.channels;
                let float = matches!(self.codec, Codec::Float);
                let sample = |channel: usize| {
                    pcm_sample(&bytes[channel * width..(channel + 1) * width], float)
                };
                [sample(0), sample(1.min(self.channels - 1))]
            }
            codec => {
                if self.cached != Some(index) {
                    self.block.clear();
                    match codec {
                        Codec::Ms(table) => ms_block(bytes, self.channels, table, &mut self.block),
                        _ => ima_block(bytes, self.channels, &mut self.block),
                    }
                    self.cached = Some(index);
                }
                *self
                    .block
                    .get((self.position % self.block_frames as u64) as usize)?
            }
        };
        self.position += 1;
        Some(frame)
    }

    fn seek(&mut self, frame: u64) {
        self.position = frame;
    }
}

fn pcm_sample(bytes: &[u8], float: bool) -> f32 {
    if float {
        let value = match *bytes {
            [a, b, c, d] => f32::from_le_bytes([a, b, c, d]),
            _ => bytes.try_into().map_or(0.0, f64::from_le_bytes) as f32,
        };
        return clean(value);
    }
    if bytes.len() == 1 {
        return (f32::from(bytes[0]) - 128.0) / 128.0;
    }
    let mut wide = [0; 4];
    wide[4 - bytes.len()..].copy_from_slice(bytes);
    i32::from_le_bytes(wide) as f32 / 2_147_483_648.0
}

/// Appends interleaved samples of one or two channels as frames.
fn push_frames(samples: &[i16], channels: usize, out: &mut Vec<Frame>) {
    let scale = |v: i16| f32::from(v) / 32768.0;
    out.extend(
        samples
            .chunks_exact(channels)
            .map(|c| [scale(c[0]), scale(c[channels - 1])]),
    );
}

fn clamp16(value: i32) -> i32 {
    value.clamp(i32::from(i16::MIN), i32::from(i16::MAX))
}

/// A damaged block header leaves the block silent, so that later blocks keep their place.
fn ms_block(bytes: &[u8], channels: usize, table: &[[i32; 2]], out: &mut Vec<Frame>) {
    const ADAPT: [i32; 16] = [
        230, 230, 230, 230, 307, 409, 512, 614, 768, 614, 512, 409, 307, 230, 230, 230,
    ];
    let header = 7 * channels;
    if bytes.len() < header {
        return;
    }
    let value = |at: usize| i32::from(le16(bytes, at).unwrap_or(0) as i16);
    let mut coefficients = [[0; 2]; 2];
    let mut delta = [0; 2];
    let mut last = [[0; 2]; 2];
    let mut silent = false;
    for c in 0..channels {
        match table.get(usize::from(bytes[c])) {
            Some(&pair) => coefficients[c] = pair,
            None => silent = true,
        }
        delta[c] = value(channels + 2 * c);
        last[c] = [value(3 * channels + 2 * c), value(5 * channels + 2 * c)];
    }
    let mut samples = Vec::with_capacity((bytes.len() - header) * 2 + 2 * channels);
    for age in [1, 0] {
        samples.extend(last[..channels].iter().map(|l| l[age] as i16));
    }
    let nibbles = bytes[header..].iter().flat_map(|&b| [b >> 4, b & 15]);
    for (i, nibble) in nibbles.enumerate() {
        let c = i % channels;
        let predicted = (i64::from(last[c][0]) * i64::from(coefficients[c][0])
            + i64::from(last[c][1]) * i64::from(coefficients[c][1]))
            / 256;
        let signed = i32::from(nibble) - if nibble >= 8 { 16 } else { 0 };
        let sample = (predicted + i64::from(signed) * i64::from(delta[c]))
            .clamp(i64::from(i16::MIN), i64::from(i16::MAX)) as i32;
        last[c] = [sample, last[c][0]];
        delta[c] = (ADAPT[usize::from(nibble)].saturating_mul(delta[c]) / 256).max(16);
        samples.push(sample as i16);
    }
    if silent {
        samples.fill(0);
    }
    push_frames(&samples, channels, out);
}

fn ima_block(bytes: &[u8], channels: usize, out: &mut Vec<Frame>) {
    const INDEX: [i32; 8] = [-1, -1, -1, -1, 2, 4, 6, 8];
    const STEP: [i32; 89] = [
        7, 8, 9, 10, 11, 12, 13, 14, 16, 17, 19, 21, 23, 25, 28, 31, 34, 37, 41, 45, 50, 55, 60,
        66, 73, 80, 88, 97, 107, 118, 130, 143, 157, 173, 190, 209, 230, 253, 279, 307, 337, 371,
        408, 449, 494, 544, 598, 658, 724, 796, 876, 963, 1060, 1166, 1282, 1411, 1552, 1707, 1878,
        2066, 2272, 2499, 2749, 3024, 3327, 3660, 4026, 4428, 4871, 5358, 5894, 6484, 7132, 7845,
        8630, 9493, 10442, 11487, 12635, 13899, 15289, 16818, 18500, 20350, 22385, 24623, 27086,
        29794, 32767,
    ];
    let header = 4 * channels;
    if bytes.len() < header {
        return;
    }
    let mut predictor = [0; 2];
    let mut index = [0; 2];
    for c in 0..channels {
        predictor[c] = i32::from(le16(bytes, 4 * c).unwrap_or(0) as i16);
        index[c] = i32::from(bytes[4 * c + 2]).min(88);
    }
    let groups = (bytes.len() - header) / header;
    let mut samples = vec![0; (groups * 8 + 1) * channels];
    for c in 0..channels {
        samples[c] = predictor[c] as i16;
    }
    // Each channel has 4 bytes, which are 8 samples, in turn.
    for (word, four) in bytes[header..]
        .chunks_exact(4)
        .take(groups * channels)
        .enumerate()
    {
        let (group, c) = (word / channels, word % channels);
        let nibbles = four.iter().flat_map(|&b| [b & 15, b >> 4]);
        for (i, nibble) in nibbles.enumerate() {
            let magnitude = i32::from(nibble & 7);
            let difference = ((2 * magnitude + 1) * STEP[index[c] as usize]) >> 3;
            let sign = if nibble & 8 == 0 { 1 } else { -1 };
            predictor[c] = clamp16(predictor[c] + sign * difference);
            index[c] = (index[c] + INDEX[usize::from(nibble & 7)]).clamp(0, 88);
            samples[(group * 8 + i + 1) * channels + c] = predictor[c] as i16;
        }
    }
    push_frames(&samples, channels, out);
}

// MPEG audio and Vorbis, decoded by symphonia.

/// The length of an MPEG audio frame with this header, if it is one.
fn mpeg_frame_len(header: u32) -> Option<usize> {
    let version = (header >> 19) & 3;
    let bitrate = ((header >> 12) & 15) as usize;
    let rate = ((header >> 10) & 3) as usize;
    // 1 is layer III (MP3), 2 is layer II (MP2) and 3 is layer I.
    let layer = (header >> 17) & 3;
    let valid = header >> 21 == 0x7ff
        && version != 1
        && layer != 0
        && (1..15).contains(&bitrate)
        && rate < 3;
    if !valid {
        return None;
    }
    let first = version == 3;
    #[rustfmt::skip]
    let kbps: [usize; 14] = match (first, layer) {
        (true, 3) => [32, 64, 96, 128, 160, 192, 224, 256, 288, 320, 352, 384, 416, 448],
        (true, 2) => [32, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 384],
        (true, _) => [32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320],
        (false, 3) => [32, 48, 56, 64, 80, 96, 112, 128, 144, 160, 176, 192, 224, 256],
        (false, _) => [8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160],
    };
    let shift = match version {
        3 => 0,
        2 => 1,
        _ => 2,
    };
    let hz = [44100, 48000, 32000][rate] >> shift;
    let kbps = kbps[bitrate - 1];
    let padding = ((header >> 9) & 1) as usize;
    if layer == 3 {
        // Counted in units of four bytes.
        return Some((12_000 * kbps / hz + padding) * 4);
    }
    let slots = if first || layer == 2 { 144_000 } else { 72_000 };
    Some(slots * kbps / hz + padding)
}

/// AAC with ADTS headers, as this project makes it from MP4 files. They look like MPEG audio
/// of the layer that does not exist.
fn is_aac(data: &[u8]) -> bool {
    matches!(data, [0xff, second, ..] if second & 0xf6 == 0xf0)
}

/// Finds the first frame: one that is followed by a matching frame or by the end.
fn find_mpeg(data: &[u8]) -> Option<usize> {
    let header = |at: usize| {
        data.get(at..at + 4)
            .and_then(|b| b.try_into().ok())
            .map(u32::from_be_bytes)
    };
    // Version, layer, sample rate, and whether it is mono must agree.
    let kind = |h: u32| (h & 0xfffe_0c00, (h >> 6) & 3 == 3);

    let mut at = 0;
    while data[at..].starts_with(b"ID3") && data.len() - at >= 10 {
        let size = data[at + 6..at + 10]
            .iter()
            .fold(0, |n, &b| (n << 7) | usize::from(b & 0x7f));
        let footer = if data[at + 5] & 0x10 != 0 { 10 } else { 0 };
        let next = at + 10 + size + footer;
        if next >= data.len() {
            break;
        }
        at = next;
    }

    let limit = data.len().min(at + (1 << 20));
    (at..limit).find(|&start| {
        let Some(first) = header(start) else {
            return false;
        };
        let Some(len) = mpeg_frame_len(first) else {
            return false;
        };
        let end = start + len;
        match header(end) {
            Some(next) => {
                data[end..].starts_with(b"TAG")
                    || mpeg_frame_len(next).is_some() && kind(next) == kind(first)
            }
            None => end <= data.len(),
        }
    })
}

/// Decodes `data[start..end]` as MPEG audio of any layer.
fn mpeg_audio(
    data: Vec<u8>,
    start: usize,
    end: usize,
    rate: u32,
) -> Result<Box<dyn Source>, SoundError> {
    let first = find_mpeg(&data[start..end]).ok_or(SoundError::Unknown)?;
    let input = Input::Mpeg {
        data: Arc::new(data),
        start: start + first,
        end,
    };
    boxed(Stream::new(input)?, rate)
}

struct Bytes {
    data: Arc<Vec<u8>>,
    start: usize,
    end: usize,
    at: usize,
}

impl Read for Bytes {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let mut rest = &self.data[(self.start + self.at).min(self.end)..self.end];
        let n = rest.read(buf)?;
        self.at += n;
        Ok(n)
    }
}

impl Seek for Bytes {
    fn seek(&mut self, _: SeekFrom) -> io::Result<u64> {
        Err(io::ErrorKind::Unsupported.into())
    }
}

/// Not seekable, because symphonia would then guess the length of an MP3 without a
/// header and cut off whatever lies past the guess.
impl MediaSource for Bytes {
    fn is_seekable(&self) -> bool {
        false
    }

    fn byte_len(&self) -> Option<u64> {
        None
    }
}

// Ogg is unpacked here: the Ogg reader of symphonia panics on some damaged headers.

const CRC: [u32; 256] = {
    let mut table = [0; 256];
    let mut i = 0;
    while i < 256 {
        let mut value = (i as u32) << 24;
        let mut bit = 0;
        while bit < 8 {
            value = (value << 1) ^ if value >> 31 == 1 { 0x04c1_1db7 } else { 0 };
            bit += 1;
        }
        table[i] = value;
        i += 1;
    }
    table
};

struct Page<'a> {
    flags: u8,
    granule: u64,
    serial: u32,
    sequence: u32,
    lacing: &'a [u8],
    body: &'a [u8],
}

/// The page at the start of `data`, if it is whole and its checksum is right.
fn ogg_page(data: &[u8]) -> Option<Page<'_>> {
    let header = data
        .get(..27)
        .filter(|h| h.starts_with(b"OggS\0") && h[5] < 8)?;
    let body_at = 27 + usize::from(header[26]);
    let lacing = data.get(27..body_at)?;
    let len = body_at + lacing.iter().map(|&n| usize::from(n)).sum::<usize>();
    let page = data.get(..len)?;
    let crc = page.iter().enumerate().fold(0u32, |crc, (at, &byte)| {
        // The checksum field counts as zero.
        let byte = if (22..26).contains(&at) { 0 } else { byte };
        (crc << 8) ^ CRC[usize::from((crc >> 24) as u8 ^ byte)]
    });
    if crc != le32(page, 22)? {
        return None;
    }
    Some(Page {
        flags: header[5],
        granule: u64::from(le32(header, 6)?) | u64::from(le32(header, 10)?) << 32,
        serial: le32(header, 14)?,
        sequence: le32(header, 18)?,
        lacing,
        body: &page[body_at..],
    })
}

const HEADER_PACKETS: usize = 3;

/// The first Vorbis stream of an Ogg file.
#[derive(Default)]
struct Vorbis {
    packets: Vec<Box<[u8]>>,
    /// Of the first page with audio: the number of packets up to its end, its
    /// position, and whether it is also the last page.
    first_page: Option<(usize, u64, bool)>,
    /// The position after the last page, which is the length of the sound.
    end: u64,
}

fn read_vorbis(data: &[u8]) -> Vorbis {
    let mut vorbis = Vorbis::default();
    let mut serial = None;
    let mut sequence = 0u32;
    let mut partial: Option<Vec<u8>> = None;
    let mut at = 0;
    while at < data.len() {
        let Some(page) = ogg_page(&data[at..]) else {
            let next = data[at + 1..].windows(4).position(|w| w == b"OggS");
            let Some(next) = next else { break };
            at += 1 + next;
            continue;
        };
        at += 27 + page.lacing.len() + page.body.len();
        if serial.is_none() && page.flags & 2 != 0 && page.body.starts_with(b"\x01vorbis") {
            serial = Some(page.serial);
            sequence = page.sequence;
        }
        if serial != Some(page.serial) {
            continue;
        }
        // A packet continued from a lost page is lost too.
        if page.sequence != sequence || page.flags & 1 == 0 {
            partial = (page.flags & 1 == 0).then(Vec::new);
        }
        sequence = page.sequence.wrapping_add(1);

        let mut body = page.body;
        let mut finished = false;
        for &n in page.lacing {
            let (segment, rest) = body.split_at(usize::from(n));
            body = rest;
            if let Some(packet) = &mut partial {
                packet.extend_from_slice(segment);
            }
            if n < 255
                && let Some(packet) = partial.replace(Vec::new())
            {
                vorbis.packets.push(packet.into_boxed_slice());
                finished = true;
            }
        }
        if page.lacing.last().is_some_and(|&n| n < 255) {
            partial = None;
        }
        if finished && vorbis.packets.len() > HEADER_PACKETS && page.granule != u64::MAX {
            let count = vorbis.packets.len();
            let last = page.flags & 4 != 0;
            vorbis.first_page.get_or_insert((count, page.granule, last));
            vorbis.end = page.granule;
        }
    }
    vorbis
}

fn vorbis_decoder(packets: &[Box<[u8]>]) -> Result<Box<dyn AudioDecoder>, SoundError> {
    let [ident, _, setup, ..] = packets else {
        return Err(broken("missing Vorbis headers"));
    };
    let mut params = AudioCodecParameters::new();
    params
        .for_codec(CODEC_ID_VORBIS)
        .with_extra_data([&ident[..], &setup[..]].concat().into_boxed_slice());
    make_decoder(&params)
}

fn make_decoder(params: &AudioCodecParameters) -> Result<Box<dyn AudioDecoder>, SoundError> {
    symphonia::default::get_codecs()
        .make_audio_decoder(params, &AudioDecoderOptions::default())
        .map_err(broken)
}

fn packet(data: &[u8]) -> Packet {
    Packet::new(0, Timestamp::new(0), Duration::ZERO, data)
}

/// Where the compressed packets come from.
enum Input {
    Mpeg {
        data: Arc<Vec<u8>>,
        start: usize,
        end: usize,
    },
    Aac(Arc<Vec<u8>>),
    Ogg {
        packets: Vec<Box<[u8]>>,
        /// Frames to drop from the start, and the number to keep after that.
        skip: u64,
        length: u64,
    },
}

impl Input {
    fn ogg(data: &[u8]) -> Result<Input, SoundError> {
        let vorbis = read_vorbis(data);
        let (count, position, only) = vorbis.first_page.ok_or_else(|| broken("no Vorbis audio"))?;
        let mut decoder = vorbis_decoder(&vorbis.packets)?;
        let decoded: u64 = vorbis.packets[HEADER_PACKETS..count]
            .iter()
            .filter_map(|p| decoder.decode(&packet(p)).ok().map(|a| a.frames() as u64))
            .sum();
        // The position of a page counts the frames up to its end. If that is fewer than
        // were decoded, the difference is priming at the start, except in a stream of
        // one page, where it is padding at the end. If it is more, the stream does not
        // start at zero.
        let skip = if only {
            0
        } else {
            decoded.saturating_sub(position)
        };
        let offset = if only {
            0
        } else {
            position.saturating_sub(decoded)
        };
        Ok(Input::Ogg {
            length: vorbis.end.saturating_sub(offset),
            packets: vorbis.packets,
            skip,
        })
    }
}

/// A decoder and its place in the input.
struct Playing {
    reader: Option<(Box<dyn FormatReader>, u32)>,
    next_packet: usize,
    decoder: Box<dyn AudioDecoder>,
}

fn open(input: &Input) -> Result<Playing, SoundError> {
    let stream = |data: &Arc<Vec<u8>>, start: usize, end: usize| {
        let bytes = Bytes {
            data: Arc::clone(data),
            start,
            end,
            at: 0,
        };
        MediaSourceStream::new(Box::new(bytes), Default::default())
    };
    let options = FormatOptions::default();
    let reader: Box<dyn FormatReader> = match input {
        Input::Mpeg { data, start, end } => {
            let stream = stream(data, *start, *end);
            Box::new(MpaReader::try_new(stream, options).map_err(broken)?)
        }
        Input::Aac(data) => {
            let stream = stream(data, 0, data.len());
            Box::new(AdtsReader::try_new(stream, options).map_err(broken)?)
        }
        Input::Ogg { packets, .. } => {
            return Ok(Playing {
                reader: None,
                next_packet: HEADER_PACKETS,
                decoder: vorbis_decoder(packets)?,
            });
        }
    };
    let track = reader
        .default_track(TrackType::Audio)
        .ok_or_else(|| broken("no audio track"))?;
    let params = track
        .codec_params
        .as_ref()
        .and_then(|p| p.audio())
        .ok_or_else(|| broken("no audio track"))?;
    let (decoder, track) = (make_decoder(params)?, track.id);
    Ok(Playing {
        reader: Some((reader, track)),
        next_packet: HEADER_PACKETS,
        decoder,
    })
}

struct Stream {
    input: Input,
    /// `None` once the sound has ended.
    playing: Option<Playing>,
    rate: u32,
    /// The frames of the last packet, and how many of them are used up.
    packet: Vec<Frame>,
    used: usize,
    interleaved: Vec<f32>,
    /// The index of the frame that `next` returns.
    position: u64,
}

impl Stream {
    fn new(input: Input) -> Result<Self, SoundError> {
        let playing = open(&input)?;
        let mut stream = Stream {
            input,
            playing: Some(playing),
            rate: 0,
            packet: Vec::new(),
            used: 0,
            interleaved: Vec::new(),
            position: 0,
        };
        stream.rewind();
        if stream.used == stream.packet.len() && !stream.fill() {
            return Err(broken("no audio could be decoded"));
        }
        Ok(stream)
    }

    /// Goes to the first frame, with a fresh decoder.
    fn rewind(&mut self) {
        self.playing = open(&self.input).ok();
        self.packet.clear();
        self.used = 0;
        self.position = 0;
        if let Input::Ogg { skip, .. } = self.input {
            self.discard(skip);
        }
    }

    fn discard(&mut self, mut frames: u64) {
        while frames > 0 {
            if self.used == self.packet.len() && !self.fill() {
                break;
            }
            let step = ((self.packet.len() - self.used) as u64).min(frames);
            self.used += step as usize;
            frames -= step;
        }
    }

    /// Decodes the next packet that yields audio.
    fn fill(&mut self) -> bool {
        self.packet.clear();
        self.used = 0;
        while let Some(playing) = &mut self.playing {
            let next = match (&mut playing.reader, &self.input) {
                (Some((reader, track)), _) => match reader.next_packet() {
                    Ok(Some(p)) if p.track_id != *track => continue,
                    Ok(next) => next,
                    Err(_) => None,
                },
                (None, Input::Ogg { packets, .. }) => {
                    let next = packets.get(playing.next_packet);
                    playing.next_packet += 1;
                    next.map(|data| packet(data))
                }
                (None, Input::Mpeg { .. } | Input::Aac(_)) => None,
            };
            let Some(next) = next else { break };
            let audio = match playing.decoder.decode(&next) {
                Ok(audio) => audio,
                Err(Error::DecodeError(_) | Error::IoError(_)) => continue,
                Err(_) => break,
            };
            let channels = audio.spec().channels().count();
            if audio.frames() == 0 || channels == 0 {
                continue;
            }
            if self.rate == 0 {
                self.rate = audio.spec().rate();
            }
            audio.copy_to_vec_interleaved(&mut self.interleaved);
            self.packet.extend(
                self.interleaved
                    .chunks_exact(channels)
                    .map(|c| [c[0], c[1.min(channels - 1)]]),
            );
            return true;
        }
        self.playing = None;
        false
    }
}

impl Frames for Stream {
    fn rate(&self) -> u32 {
        self.rate
    }

    fn next(&mut self) -> Option<Frame> {
        if let Input::Ogg { length, .. } = self.input
            && self.position >= length
        {
            return None;
        }
        if self.used == self.packet.len() && !self.fill() {
            return None;
        }
        let frame = self.packet[self.used];
        self.used += 1;
        self.position += 1;
        Some(frame)
    }

    /// Decodes forward, from the start if need be: slower than the seek of symphonia
    /// but exact.
    fn seek(&mut self, frame: u64) {
        if frame < self.position {
            self.rewind();
        }
        let ahead = frame - self.position;
        self.discard(ahead);
        self.position = frame;
    }
}
