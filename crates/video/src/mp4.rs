// SPDX-License-Identifier: GPL-2.0-or-later

//! The parts of an MP4 file that a movie needs: where each sample of the first video track
//! and of the first sound track lies, when it is due, and the setup of the decoders.

use std::ops::Range;

use crate::MovieError;

pub(crate) struct Mp4 {
    pub(crate) video: Track,
    pub(crate) sound: Option<Track>,
}

pub(crate) struct Track {
    /// Four letters that name the codec.
    format: [u8; 4],
    /// `objectTypeIndication` of the MPEG-4 systems standard.
    object_type: u8,
    pub(crate) setup: Vec<u8>,
    /// Ticks a second.
    scale: u32,
    /// The place in the file and the ticks from the start of the track.
    pub(crate) samples: Vec<(Range<usize>, u64)>,
    /// All samples together.
    ticks: u64,
    /// When the first tick is shown.
    start_ms: i64,
}

/// A look at the content, not at the name.
pub(crate) fn is_mp4(data: &[u8]) -> bool {
    matches!(
        data.get(4..8),
        Some(b"ftyp" | b"moov" | b"mdat" | b"free" | b"skip" | b"wide")
    )
}

pub(crate) fn read(data: &[u8]) -> Result<Mp4, MovieError> {
    let movie = find(data, b"moov").ok_or(MovieError::BadHeader("no index"))?;
    let scale = find(movie, b"mvhd").and_then(timescale).unwrap_or(0);
    let mut video = None;
    let mut sound = None;
    for (kind, track) in boxes(movie) {
        let media = (kind == *b"trak").then(|| find(track, b"mdia")).flatten();
        let Some(media) = media else { continue };
        let handler = find(media, b"hdlr").and_then(|h| h.get(8..12));
        let slot = match handler {
            Some(b"vide") => &mut video,
            Some(b"soun") => &mut sound,
            _ => continue,
        };
        if slot.is_none() {
            *slot = read_track(data, track, media, scale);
        }
    }
    let video: Track = video.ok_or(MovieError::NoVideo)?;
    if video.samples.is_empty() {
        return Err(MovieError::NoVideo);
    }
    Ok(Mp4 { video, sound })
}

impl Track {
    pub(crate) fn is_mpeg4_video(&self) -> bool {
        self.format == *b"mp4v" && self.object_type == 0x20
    }

    pub(crate) fn start_ms(&self) -> i64 {
        self.start_ms
    }

    pub(crate) fn duration_ms(&self) -> u64 {
        self.ms(self.ticks)
    }

    /// The start of a sample, or the end of the track after the last one.
    pub(crate) fn time_ms(&self, sample: usize) -> u64 {
        self.ms(self.samples.get(sample).map_or(self.ticks, |s| s.1))
    }

    /// Samples a second.
    pub(crate) fn rate(&self) -> f64 {
        self.samples.len() as f64 * f64::from(self.scale) / self.ticks.max(1) as f64
    }

    fn ms(&self, ticks: u64) -> u64 {
        (u128::from(ticks) * 1000 / u128::from(self.scale)) as u64
    }

    /// The sound as a stream that needs no container. Empty if the codec is unknown.
    pub(crate) fn sound_stream(&self, data: &[u8]) -> Vec<u8> {
        let header = match (&self.format, self.object_type) {
            // MP3 and its relatives have headers of their own.
            (b"mp4a", 0x69 | 0x6b) | (b".mp3", _) => None,
            (b"mp4a", 0x40 | 0x66..=0x68) => match AdtsHeader::read(&self.setup) {
                Some(header) => Some(header),
                None => return Vec::new(),
            },
            _ => return Vec::new(),
        };
        let mut stream = Vec::new();
        for (place, _) in &self.samples {
            if let Some(header) = &header {
                // The length has 13 bits.
                let Ok(length @ ..0x2000) = u16::try_from(place.len() + 7) else {
                    continue;
                };
                stream.extend(header.bytes(length));
            }
            stream.extend(&data[place.clone()]);
        }
        stream
    }
}

/// What stands before each frame of AAC outside a container.
struct AdtsHeader {
    profile: u8,
    rate: u8,
    channels: u8,
}

impl AdtsHeader {
    /// Reads an `AudioSpecificConfig`.
    fn read(setup: &[u8]) -> Option<Self> {
        let &[first, second, ..] = setup else {
            return None;
        };
        let (object, rate) = (first >> 3, (first & 7) << 1 | second >> 7);
        let channels = second >> 3 & 15;
        // The four plain profiles, with a rate from the table.
        let fits = (1..=4).contains(&object) && rate < 13 && (1..=7).contains(&channels);
        fits.then_some(AdtsHeader {
            profile: object - 1,
            rate,
            channels,
        })
    }

    fn bytes(&self, length: u16) -> [u8; 7] {
        let [high, low] = length.to_be_bytes();
        [
            0xff,
            0xf1,
            self.profile << 6 | self.rate << 2 | self.channels >> 2,
            self.channels << 6 | high >> 3,
            high << 5 | low >> 3,
            low << 5 | 0x1f,
            0xfc,
        ]
    }
}

fn read_track(data: &[u8], track: &[u8], media: &[u8], movie_scale: u32) -> Option<Track> {
    let scale = timescale(find(media, b"mdhd")?).filter(|&scale| scale > 0)?;
    let table = find(find(media, b"minf")?, b"stbl")?;
    let is_video = find(media, b"hdlr")?.get(8..12)? == b"vide";

    let (format, entry) = boxes(find(table, b"stsd")?.get(8..)?).next()?;
    // The fixed fields of the entry come before the boxes in it.
    let inner = entry.get(if is_video { 78 } else { 28 }..).unwrap_or(&[]);
    let (object_type, setup) = find(inner, b"esds")
        .and_then(decoder_setup)
        .unwrap_or((0, &[]));

    let places = sample_places(data, table)?;
    let mut samples = Vec::with_capacity(places.len());
    let mut places = places.into_iter();
    let mut ticks = 0;
    for run in list(find(table, b"stts")?, 8) {
        let duration = u64::from(word(run, 4)?);
        for place in places.by_ref().take(word(run, 0)? as usize) {
            samples.push((place, ticks));
            ticks += duration;
        }
    }

    Some(Track {
        format,
        object_type,
        setup: setup.to_vec(),
        scale,
        samples,
        ticks,
        start_ms: start_ms(track, scale, movie_scale).unwrap_or(0),
    })
}

/// Where each sample is. Those outside the file are left out.
fn sample_places(data: &[u8], table: &[u8]) -> Option<Vec<Range<usize>>> {
    let sizes = find(table, b"stsz")?;
    let (same_size, count) = (word(sizes, 4)?, word(sizes, 8)? as usize);
    // No file has more samples than bytes.
    let count = count.min(data.len());
    let size = |sample: usize| match same_size {
        0 => word(sizes, 12 + 4 * sample),
        size => Some(size),
    };
    let chunks: Vec<u64> = match find(table, b"stco") {
        Some(chunks) => list(chunks, 4)
            .filter_map(|c| word(c, 0).map(u64::from))
            .collect(),
        None => {
            let chunks = list(find(table, b"co64")?, 8);
            chunks
                .filter_map(|c| Some(u64::from(word(c, 0)?) << 32 | u64::from(word(c, 4)?)))
                .collect()
        }
    };
    let runs: Vec<(u32, u32)> = list(find(table, b"stsc")?, 12)
        .filter_map(|run| Some((word(run, 0)?, word(run, 4)?)))
        .collect();

    let mut places = Vec::new();
    let mut run = 0;
    let mut sample = 0;
    for (number, &chunk) in (1..).zip(&chunks) {
        while runs.get(run + 1).is_some_and(|next| next.0 <= number) {
            run += 1;
        }
        let mut at = usize::try_from(chunk).ok()?;
        for _ in 0..runs.get(run)?.1 {
            if sample >= count {
                return Some(places);
            }
            let end = at.checked_add(size(sample)? as usize)?;
            if end > data.len() {
                return Some(places);
            }
            places.push(at..end);
            at = end;
            sample += 1;
        }
    }
    Some(places)
}

/// The edit list can start with a pause, or leave out the start of the track.
fn start_ms(track: &[u8], scale: u32, movie_scale: u32) -> Option<i64> {
    let list_box = find(find(track, b"edts")?, b"elst")?;
    let is_wide = *list_box.first()? == 1;
    let mut start = 0;
    for edit in list(list_box, if is_wide { 20 } else { 12 }) {
        let number = |at: usize| match is_wide {
            true => {
                Some((i64::from(word(edit, at * 2)?) << 32) | i64::from(word(edit, at * 2 + 4)?))
            }
            false => word(edit, at).map(|n| i64::from(n as i32)),
        };
        let from = number(4)?;
        if from >= 0 {
            return Some(start - from.checked_mul(1000)? / i64::from(scale));
        }
        start += number(0)?
            .checked_mul(1000)?
            .checked_div(movie_scale.into())?;
    }
    Some(start)
}

/// The kind of codec and its setup, from the descriptors in an `esds` box.
fn decoder_setup(esds: &[u8]) -> Option<(u8, &[u8])> {
    let (3, stream) = descriptor(esds.get(4..)?)? else {
        return None;
    };
    let flags = *stream.get(2)?;
    let optional = [
        (0x80, 2),
        (0x40, 1 + usize::from(*stream.get(3)?)),
        (0x20, 2),
    ];
    let skip: usize = optional
        .iter()
        .filter(|(flag, _)| flags & flag != 0)
        .map(|o| o.1)
        .sum();
    let (4, codec) = descriptor(stream.get(3 + skip..)?)? else {
        return None;
    };
    let setup = match descriptor(codec.get(13..)?) {
        Some((5, setup)) => setup,
        _ => &[],
    };
    Some((codec[0], setup))
}

/// The tag and the content of the descriptor at the start of `data`.
fn descriptor(data: &[u8]) -> Option<(u8, &[u8])> {
    let mut length = 0;
    for at in 1..5 {
        let byte = *data.get(at)?;
        length = length << 7 | usize::from(byte & 0x7f);
        if byte & 0x80 == 0 {
            let rest = &data[at + 1..];
            return Some((data[0], &rest[..length.min(rest.len())]));
        }
    }
    None
}

/// The boxes in `data` with their names. Stops where the data is damaged.
fn boxes(mut data: &[u8]) -> impl Iterator<Item = ([u8; 4], &[u8])> {
    std::iter::from_fn(move || {
        let name = *data.get(4..)?.first_chunk()?;
        let (header, size) = match word(data, 0)? {
            0 => (8, data.len()),
            1 => (
                16,
                usize::try_from(u64::from(word(data, 8)?) << 32 | u64::from(word(data, 12)?))
                    .ok()?,
            ),
            size => (8, size as usize),
        };
        let content = data.get(header..size.min(data.len()))?;
        data = &data[size.min(data.len())..];
        Some((name, content))
    })
}

fn find<'a>(data: &'a [u8], name: &[u8; 4]) -> Option<&'a [u8]> {
    boxes(data)
        .find(|(n, _)| n == name)
        .map(|(_, content)| content)
}

/// The entries of a table, each `size` bytes long. Before them are flags and their number.
fn list(table: &[u8], size: usize) -> impl Iterator<Item = &[u8]> {
    let count = word(table, 4).unwrap_or(0) as usize;
    table.get(8..).unwrap_or(&[]).chunks_exact(size).take(count)
}

/// The version decides how wide the times before the scale are.
fn timescale(header: &[u8]) -> Option<u32> {
    word(header, if *header.first()? == 1 { 20 } else { 12 })
}

fn word(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(*data.get(at..)?.first_chunk()?))
}
