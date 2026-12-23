// SPDX-License-Identifier: GPL-2.0-or-later
// Ported from pl_mpeg (pl_mpeg.h), Copyright (c) Dominic Szablewski, under the MIT licence:
//
// Permission is hereby granted, free of charge, to any person obtaining a copy of this
// software and associated documentation files (the "Software"), to deal in the Software
// without restriction, including without limitation the rights to use, copy, modify, merge,
// publish, distribute, sublicense, and/or sell copies of the Software, and to permit persons
// to whom the Software is furnished to do so, subject to the following conditions:
//
// The above copyright notice and this permission notice shall be included in all copies or
// substantial portions of the Software.
//
// THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED,
// INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR
// PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE
// FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR
// OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
// DEALINGS IN THE SOFTWARE.

//! Takes the first video and audio stream out of an MPEG-1 program stream.

use crate::MovieError;
use crate::bits::next_start_code;

const PACK: u8 = 0xba;
/// Times in the stream count this many ticks a second.
pub(crate) const CLOCK: i64 = 90_000;
/// The first pictures are stored out of order, so their earliest time is looked for.
const FIRST_TIMES: u32 = 16;

pub(crate) struct Streams {
    pub(crate) video: Vec<u8>,
    pub(crate) audio: Vec<u8>,
    /// How much later than the first picture the sound starts.
    pub(crate) audio_delay_ms: i64,
}

/// Splits the data. The video stays in the same buffer, so that it needs no second one.
pub(crate) fn demux(mut data: Vec<u8>) -> Result<Streams, MovieError> {
    let zeros = data.iter().take_while(|&&b| b == 0).count();
    let code = match data.get(zeros..zeros + 2) {
        Some(&[1, code]) if zeros >= 2 => code,
        _ => return Err(MovieError::Unknown),
    };
    match code {
        PACK => {}
        // A video stream by itself.
        0xb3 => {
            return Ok(Streams {
                video: data,
                audio: Vec::new(),
                audio_delay_ms: 0,
            });
        }
        _ => return Err(MovieError::Unknown),
    }

    let mut audio = Vec::new();
    let mut written = 0;
    let (mut video_id, mut audio_id) = (None, None);
    let (mut video_time, mut audio_time) = (None::<u64>, None::<u64>);
    let mut video_times = 0;
    let mut at = 0;
    while let Some(start) = next_start_code(&data, at) {
        let code = data[start + 3];
        at = start + 4;
        if code == PACK {
            // MPEG-2 starts the pack header with the bits 01, MPEG-1 with 0010.
            if data.get(at).is_some_and(|&b| b >> 6 == 1) {
                return Err(MovieError::Mpeg2);
            }
            continue;
        }
        // Everything from here has a length. Lower codes are not of the program stream.
        if code < 0xbb {
            continue;
        }
        let Some(&[high, low]) = data.get(at..at + 2) else {
            break;
        };
        let end = (at + 2 + usize::from(u16::from_be_bytes([high, low]))).min(data.len());
        let body = at + 2;
        at = end;

        let video = (0xe0..=0xef).contains(&code) && *video_id.get_or_insert(code) == code;
        let sound = (0xc0..=0xdf).contains(&code) && *audio_id.get_or_insert(code) == code;
        if !video && !sound {
            continue;
        }
        let Some((payload, time)) = packet_header(&data[body..end])? else {
            continue;
        };
        let payload = body + payload;
        if video {
            if let Some(time) = time.filter(|_| video_times < FIRST_TIMES) {
                video_time = Some(video_time.map_or(time, |first| first.min(time)));
                video_times += 1;
            }
            // Never past `payload`, because headers only make the video shorter.
            data.copy_within(payload..end, written);
            written += end - payload;
        } else {
            audio_time = audio_time.or(time);
            audio.extend_from_slice(&data[payload..end]);
        }
    }
    data.truncate(written);
    data.shrink_to_fit();

    let audio_delay_ms = match (video_time, audio_time) {
        (Some(video), Some(audio)) => (audio as i64 - video as i64) * 1000 / CLOCK,
        _ => 0,
    };
    Ok(Streams {
        video: data,
        audio,
        audio_delay_ms,
    })
}

/// Where the data of a packet starts, and the time at which it is to be shown. `None`
/// for a damaged header.
fn packet_header(body: &[u8]) -> Result<Option<(usize, Option<u64>)>, MovieError> {
    let mut at = body.iter().take_while(|&&b| b == 0xff).count();
    let byte = |at: usize| body.get(at).copied();
    // The size of the buffer a player should have.
    if byte(at).is_some_and(|b| b >> 6 == 1) {
        at += 2;
    }
    let Some(marker) = byte(at) else {
        return Ok(None);
    };
    let (length, has_time) = match marker >> 4 {
        2 => (5, true),
        3 => (10, true),
        0 if marker == 0x0f => (1, false),
        8..=11 => return Err(MovieError::Mpeg2),
        _ => return Ok(None),
    };
    if at + length > body.len() {
        return Ok(None);
    }
    let time = has_time.then(|| {
        let part = |i: usize| u64::from(body[at + i]);
        (part(0) >> 1 & 7) << 30
            | part(1) << 22
            | (part(2) >> 1) << 15
            | part(3) << 7
            | part(4) >> 1
    });
    Ok(Some((at + length, time)))
}
