// SPDX-License-Identifier: GPL-2.0-or-later

//! MIDI playback with a SoundFont. The file is read here, and rustysynth makes the sound.

use std::sync::Arc;

use rustysynth::{LoopMode, SoundFont, Synthesizer, SynthesizerSettings};

use crate::decode::{Frames, Resampler};
use crate::{Frame, SoundError, Source};

/// How long notes may ring after the last event.
const TAIL_SECONDS: u64 = 1;
/// Longer songs are refused, so that no file can keep a seek busy for hours.
const MAX_SECONDS: f64 = 3600.0;
const BLOCK: usize = 64;

fn broken(why: impl ToString) -> SoundError {
    SoundError::Broken(why.to_string())
}

/// A SoundFont. Cheap to clone.
#[derive(Clone)]
pub struct SoundBank(Arc<SoundFont>);

impl SoundBank {
    pub fn new(sf2: &[u8]) -> Result<Self, SoundError> {
        check_sound_font(sf2).ok_or_else(|| broken("damaged SoundFont"))?;
        let font = SoundFont::new(&mut &sf2[..]).map_err(broken)?;
        // The synthesizer reads out of bounds if it can step over a whole loop.
        let tiny_loop = font
            .get_instruments()
            .iter()
            .flat_map(|i| i.get_regions())
            .any(|r| {
                let len = r
                    .get_sample_end_loop()
                    .saturating_sub(r.get_sample_start_loop());
                r.get_sample_modes() != LoopMode::NoLoop && (1..8).contains(&len)
            });
        if tiny_loop {
            return Err(broken("SoundFont with a loop shorter than 8 samples"));
        }
        Ok(SoundBank(Arc::new(font)))
    }
}

fn number(data: &[u8], at: usize, len: usize) -> Option<u32> {
    let bytes = data.get(at..at.checked_add(len)?)?;
    Some(bytes.iter().rev().fold(0, |n, &b| (n << 8) | u32::from(b)))
}

/// Splits off a RIFF chunk. Unlike in most RIFF readers, and like rustysynth, there
/// are no pad bytes.
fn chunk<'a>(data: &mut &'a [u8]) -> Option<(&'a [u8], &'a [u8])> {
    let len = number(data, 4, 4)? as usize;
    let body = data.get(8..len.checked_add(8)?)?;
    let id = &data[..4];
    *data = &data[8 + len..];
    Some((id, body))
}

/// Checks what rustysynth takes on trust: lengths, which it allocates, indices, which
/// it uses unchecked, and values that overflow its arithmetic.
fn check_sound_font(data: &[u8]) -> Option<()> {
    if data.get(..4)? != b"RIFF" || data.get(8..12)? != b"sfbk" {
        return None;
    }
    let mut rest = &data[12..];
    let mut tables: Vec<(&[u8], &[u8])> = Vec::new();
    for form in [b"INFO", b"sdta", b"pdta"] {
        let (id, mut list) = chunk(&mut rest)?;
        if id != b"LIST" || list.get(..4)? != form {
            return None;
        }
        list = &list[4..];
        while !list.is_empty() {
            let (id, body) = chunk(&mut list)?;
            if (id == b"ifil" || id == b"iver") && body.len() != 4 {
                return None;
            }
            if form == b"pdta" {
                if tables.iter().any(|t| t.0 == id) {
                    return None;
                }
                tables.push((id, body));
            }
        }
    }
    let table = |id: &[u8]| tables.iter().find(|t| t.0 == id).map(|t| t.1);

    for (headers, record, at, bags, generators) in [
        (b"phdr", 38, 24, b"pbag", b"pgen"),
        (b"inst", 22, 20, b"ibag", b"igen"),
    ] {
        let (headers, bags, generators) = (table(headers)?, table(bags)?, table(generators)?);
        let zones = (bags.len() / 4).checked_sub(1)?;
        let count = (generators.len() / 4).checked_sub(1)?;
        let mut previous = 0;
        for header in headers.chunks_exact(record) {
            let zone = number(header, at, 2)? as usize;
            if zone < previous || zone > zones {
                return None;
            }
            previous = zone;
        }
        if bags
            .chunks_exact(4)
            .any(|bag| number(bag, 0, 2).is_none_or(|g| g as usize > count))
        {
            return None;
        }
        for generator in generators.chunks_exact(4) {
            let value = i32::from(number(generator, 2, 2)? as u16 as i16);
            let allowed = match number(generator, 0, 2)? {
                // To pitch from the LFOs and the envelope.
                5..=7 => -12000..=12000,
                // Coarse tune, fine tune, scale tuning, root key.
                51 => -120..=120,
                52 => -1200..=1200,
                56 => 0..=1200,
                58 => -1..=127,
                _ => continue,
            };
            if !allowed.contains(&value) {
                return None;
            }
        }
    }

    let samples = table(b"shdr")?;
    let used = (samples.len() / 46).checked_sub(1)?;
    for sample in samples.chunks_exact(46).take(used) {
        // Start, end, and the loop must leave room for the offsets added to them.
        for at in [20, 24, 28, 32] {
            if number(sample, at, 4)? > 1 << 29 {
                return None;
            }
        }
        if !(1..=1_000_000).contains(&number(sample, 36, 4)?) {
            return None;
        }
    }
    Some(())
}

#[derive(Clone, Copy)]
enum Event {
    /// Microseconds per quarter note.
    Tempo(u32),
    Message([u8; 3]),
    End,
}

/// A variable-length quantity of at most 4 bytes.
fn variable(data: &mut &[u8]) -> Option<u32> {
    let mut value = 0;
    for _ in 0..4 {
        let byte = take(data, 1)?[0];
        value = (value << 7) | u32::from(byte & 0x7f);
        if byte < 0x80 {
            return Some(value);
        }
    }
    None
}

fn take<'a>(data: &mut &'a [u8], len: usize) -> Option<&'a [u8]> {
    let (head, tail) = data.split_at_checked(len)?;
    *data = tail;
    Some(head)
}

/// Appends the events of a track, up to the first damaged one.
fn read_track(mut data: &[u8], events: &mut Vec<(u64, Event)>) -> Option<()> {
    let mut tick = 0u64;
    let mut running = 0;
    while !data.is_empty() {
        tick = tick.saturating_add(u64::from(variable(&mut data)?));
        let mut status = *data.first()?;
        if status >= 0x80 {
            take(&mut data, 1)?;
        } else {
            status = running;
        }
        match status {
            0x80..=0xef => {
                running = status;
                let len = if matches!(status & 0xf0, 0xc0 | 0xd0) {
                    1
                } else {
                    2
                };
                let bytes = take(&mut data, len)?;
                let second = bytes.get(1).copied().unwrap_or(0);
                events.push((
                    tick,
                    Event::Message([status, bytes[0] & 0x7f, second & 0x7f]),
                ));
            }
            0xf0 | 0xf7 => {
                let len = variable(&mut data)?;
                take(&mut data, len as usize)?;
            }
            0xff => {
                let kind = take(&mut data, 1)?[0];
                let len = variable(&mut data)?;
                let body = take(&mut data, len as usize)?;
                match (kind, body) {
                    (0x2f, _) => break,
                    (0x51, &[a, b, c]) => {
                        events.push((tick, Event::Tempo(u32::from_be_bytes([0, a, b, c]))));
                    }
                    _ => {}
                }
            }
            _ => return None,
        }
    }
    events.push((tick, Event::End));
    Some(())
}

struct Score {
    /// Channel messages, each with the frame at which it happens.
    messages: Vec<(u64, [u8; 3])>,
    last_event: u64,
}

fn read_score(mut data: &[u8], rate: u32) -> Result<Score, SoundError> {
    if data.starts_with(b"RIFF") && data.get(8..12) == Some(b"RMID") {
        let mut at = 12;
        data = loop {
            let len = number(data, at + 4, 4).ok_or_else(|| broken("RMID without data"))? as usize;
            let end = data.len().min((at + 8).saturating_add(len));
            if &data[at..at + 4] == b"data" {
                break &data[at + 8..end];
            }
            at = end + (end & 1);
        };
    }
    let header = data
        .get(..14)
        .filter(|h| h.starts_with(b"MThd"))
        .ok_or(SoundError::Unknown)?;
    let big = |at: usize| {
        u32::from_be_bytes([header[at], header[at + 1], header[at + 2], header[at + 3]])
    };
    let header_len = big(4) as usize;
    let division = u16::from_be_bytes([header[12], header[13]]);
    // Negative in the high byte means SMPTE: frames per second and ticks per frame.
    let smpte = division >= 0x8000;
    let per_tick = if smpte {
        let frames = match (division >> 8) as u8 as i8 {
            -29 => 30_000.0 / 1001.0,
            n => -f64::from(n),
        };
        1.0 / (frames * f64::from(division & 0xff))
    } else {
        1.0 / f64::from(division)
    };
    if header_len < 6 || !per_tick.is_finite() {
        return Err(broken("bad MIDI header"));
    }

    let mut events = Vec::new();
    let mut at = header_len.saturating_add(8);
    while let Some(head) = data.get(at..).and_then(|d| d.get(..8)) {
        let len = u32::from_be_bytes([head[4], head[5], head[6], head[7]]) as usize;
        let end = data.len().min((at + 8).saturating_add(len));
        if &head[..4] == b"MTrk" {
            // A damaged track still plays up to the damage.
            let _ = read_track(&data[at + 8..end], &mut events);
        }
        at = end;
    }
    if events.is_empty() {
        return Err(broken("MIDI file without events"));
    }
    events.sort_by_key(|e| e.0);

    let mut messages = Vec::new();
    let (mut tick, mut seconds, mut tempo) = (0, 0.0, 500_000);
    for (next, event) in events {
        let unit = if smpte { 1.0 } else { f64::from(tempo) / 1e6 };
        seconds += (next - tick) as f64 * per_tick * unit;
        tick = next;
        if seconds > MAX_SECONDS {
            return Err(broken("MIDI file longer than an hour"));
        }
        match event {
            Event::Tempo(t) => tempo = t,
            Event::Message(m) => messages.push(((seconds * f64::from(rate)) as u64, m)),
            Event::End => {}
        }
    }
    Ok(Score {
        messages,
        last_event: (seconds * f64::from(rate)) as u64,
    })
}

fn synthesizer(bank: &SoundBank, rate: u32) -> Result<Synthesizer, SoundError> {
    Synthesizer::new(&bank.0, &SynthesizerSettings::new(rate as i32)).map_err(broken)
}

struct Song {
    bank: SoundBank,
    synth: Synthesizer,
    rate: u32,
    messages: Vec<(u64, [u8; 3])>,
    next_message: usize,
    last_event: u64,
    /// Frames rendered so far; `block` holds the last `BLOCK` of them.
    rendered: u64,
    position: u64,
    block: [Frame; BLOCK],
}

impl Song {
    fn end(&self) -> u64 {
        self.last_event + TAIL_SECONDS * u64::from(self.rate)
    }

    fn render_block(&mut self) {
        let before = self.rendered;
        while let Some(&(at, [status, a, b])) = self.messages.get(self.next_message) {
            if at > before {
                break;
            }
            self.synth.process_midi_message(
                i32::from(status & 0x0f),
                i32::from(status & 0xf0),
                i32::from(a),
                i32::from(b),
            );
            self.next_message += 1;
        }
        // Release the notes that the file never ends.
        if before >= self.last_event && before < self.last_event + BLOCK as u64 {
            self.synth.note_off_all(false);
        }
        let (mut left, mut right) = ([0.0; BLOCK], [0.0; BLOCK]);
        self.synth.render(&mut left, &mut right);
        self.block = std::array::from_fn(|i| [left[i], right[i]]);
        self.rendered += BLOCK as u64;
    }
}

impl Frames for Song {
    fn rate(&self) -> u32 {
        self.rate
    }

    fn next(&mut self) -> Option<Frame> {
        if self.position >= self.end() {
            return None;
        }
        while self.position >= self.rendered {
            self.render_block();
        }
        let frame = self.block[(self.position % BLOCK as u64) as usize];
        self.position += 1;
        Some(frame)
    }

    fn seek(&mut self, frame: u64) {
        if frame < self.position {
            // A fresh synthesizer, so that no echo or phase is left over. The settings
            // were accepted before.
            if let Ok(synth) = synthesizer(&self.bank, self.rate) {
                self.synth = synth;
            }
            (self.next_message, self.rendered, self.position) = (0, 0, 0);
        }
        let frame = frame.min(self.end());
        while self.rendered < frame {
            self.render_block();
        }
        self.position = frame;
    }
}

/// Plays a standard MIDI file, or one in an RMID wrapper. It ends one second after
/// the last event.
pub struct MidiPlayer(Resampler<Song>);

impl MidiPlayer {
    pub fn new(data: &[u8], bank: &SoundBank, rate: u32) -> Result<Self, SoundError> {
        assert!((1000..=384_000).contains(&rate), "output rate out of range");
        // The synthesizer works from 16 to 192 kHz only.
        let synth_rate = if (16_000..=192_000).contains(&rate) {
            rate
        } else {
            44_100
        };
        let Score {
            messages,
            last_event,
        } = read_score(data, synth_rate)?;
        let song = Song {
            bank: bank.clone(),
            synth: synthesizer(bank, synth_rate)?,
            rate: synth_rate,
            messages,
            next_message: 0,
            last_event,
            rendered: 0,
            position: 0,
            block: [[0.0; 2]; BLOCK],
        };
        Ok(MidiPlayer(Resampler::new(song, rate)))
    }
}

impl Source for MidiPlayer {
    fn read(&mut self, out: &mut [Frame]) -> usize {
        self.0.read(out)
    }

    fn seek(&mut self, seconds: f64) {
        self.0.seek(seconds);
    }
}
