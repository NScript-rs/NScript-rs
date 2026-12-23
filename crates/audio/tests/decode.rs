// SPDX-License-Identifier: GPL-2.0-or-later

use nscript_audio::{Frame, MidiPlayer, SoundBank, SoundError, Source, decode};

/// The same tone as layer II.
const MP2: &[u8] = include_bytes!("data/sine.mp2");
const OGG: &[u8] = include_bytes!("data/sine.ogg");
const MP3: &[u8] = include_bytes!("data/sine.mp3");
const MP3_WAV: &[u8] = include_bytes!("data/sine_mp3.wav");
/// 0.15 s at 22050 Hz.
const FIXTURE_FRAMES: usize = 3308;

fn riff(form: &[u8], chunks: &[(&[u8], &[u8])]) -> Vec<u8> {
    let mut body = form.to_vec();
    for (id, data) in chunks {
        body.extend_from_slice(id);
        body.extend((data.len() as u32).to_le_bytes());
        body.extend_from_slice(data);
        if data.len() % 2 == 1 {
            body.push(0);
        }
    }
    [
        b"RIFF".as_slice(),
        &(body.len() as u32).to_le_bytes(),
        &body,
    ]
    .concat()
}

fn words(values: &[u16]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_le_bytes()).collect()
}

fn wav(tag: u16, channels: u16, rate: u32, bits: u16, align: u16, data: &[u8]) -> Vec<u8> {
    let mut format = words(&[tag, channels]);
    format.extend(rate.to_le_bytes());
    format.extend((rate * u32::from(align)).to_le_bytes());
    format.extend(words(&[align, bits]));
    riff(b"WAVE", &[(b"fmt ", &format), (b"data", data)])
}

fn pcm16(channels: u16, rate: u32, samples: &[i16]) -> Vec<u8> {
    let data: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
    wav(1, channels, rate, 16, 2 * channels, &data)
}

fn ramp() -> Vec<u8> {
    let samples: Vec<i16> = (0..3000).map(|i| i * 10).collect();
    pcm16(1, 22050, &samples)
}

fn read_in(source: &mut dyn Source, step: usize) -> Vec<Frame> {
    let mut all = Vec::new();
    let mut buffer = vec![[0.0; 2]; step];
    loop {
        let n = source.read(&mut buffer);
        all.extend_from_slice(&buffer[..n]);
        assert!(all.len() < 4_000_000, "output without end");
        if n < step {
            return all;
        }
    }
}

fn read_all(source: &mut dyn Source) -> Vec<Frame> {
    read_in(source, 512)
}

fn sound(data: &[u8], rate: u32) -> Box<dyn Source> {
    decode(data.to_vec(), rate).unwrap()
}

fn error(data: &[u8]) -> SoundError {
    match decode(data.to_vec(), 44100) {
        Ok(_) => panic!("decoded"),
        Err(e) => e,
    }
}

#[test]
fn pcm_sample_formats() {
    let half: [(u16, u16, Vec<u8>); 6] = [
        (1, 8, vec![192]),
        (1, 16, vec![0, 0x40]),
        (1, 24, vec![0, 0, 0x40]),
        (1, 32, vec![0, 0, 0, 0x40]),
        (3, 32, 0.5f32.to_le_bytes().to_vec()),
        (3, 64, 0.5f64.to_le_bytes().to_vec()),
    ];
    for (tag, bits, data) in half {
        let file = wav(tag, 1, 44100, bits, bits / 8, &data);
        assert_eq!(read_all(&mut *sound(&file, 44100)), [[0.5, 0.5]], "{bits}");
    }
}

#[test]
fn channels() {
    let file = pcm16(3, 44100, &[8192, -8192, 100, 16384, -16384, 100]);
    let frames = read_all(&mut *sound(&file, 44100));
    assert_eq!(frames, [[0.25, -0.25], [0.5, -0.5]]);
}

#[test]
fn adpcm_blocks() {
    // IMA: predictor 1000, step index 0, and nibbles that change nothing.
    let block = [0xe8, 3, 0, 0, 0, 0, 0, 0];
    let file = wav(0x11, 1, 44100, 4, 8, &block);
    assert_eq!(
        read_all(&mut *sound(&file, 44100)),
        [[1000.0 / 32768.0; 2]; 9]
    );
    // MS: predictor 0, delta 16, samples 500 and 400.
    let block = [0, 16, 0, 0xf4, 1, 0x90, 1, 0, 0];
    let file = wav(2, 1, 44100, 4, 9, &block);
    let frames = read_all(&mut *sound(&file, 44100));
    let expected: Vec<Frame> = [400, 500, 500, 500, 500, 500]
        .map(|v| [v as f32 / 32768.0; 2])
        .to_vec();
    assert_eq!(frames, expected);
}

#[test]
fn resampling_interpolates() {
    let file = pcm16(1, 1000, &[0, 16384, 0]);
    let left: Vec<f32> = read_all(&mut *sound(&file, 2000))
        .iter()
        .map(|f| f[0])
        .collect();
    assert_eq!(left, [0.0, 0.25, 0.5, 0.25, 0.0, 0.0]);
}

#[test]
fn wrong_data_length() {
    let good = ramp();
    let expected = read_all(&mut *sound(&good, 22050));
    assert_eq!(expected.len(), 3000);
    for length in [u32::MAX, 1 << 30] {
        let mut file = good.clone();
        file[40..44].copy_from_slice(&length.to_le_bytes());
        assert_eq!(read_all(&mut *sound(&file, 22050)), expected);
    }
}

#[test]
fn compressed_formats() {
    for file in [OGG, MP3, MP3_WAV] {
        let frames = read_all(&mut *sound(file, 22050));
        // The MP3 inside the WAV has no header that tells how much is padding.
        assert!(frames.len() >= FIXTURE_FRAMES);
        assert!(frames.len() < FIXTURE_FRAMES + 1500);
        assert!(frames.iter().all(|f| f[0] == f[1]));
        let loudest = frames.iter().map(|f| f[0].abs()).fold(0.0, f32::max);
        assert!((0.3..0.7).contains(&loudest), "{loudest}");
    }
    assert_eq!(read_all(&mut *sound(OGG, 22050)).len(), FIXTURE_FRAMES);
    assert_eq!(read_all(&mut *sound(MP3, 22050)).len(), FIXTURE_FRAMES);
}

#[test]
fn layer_two() {
    let frames = read_all(&mut *sound(MP2, 22050));
    // Whole frames of 1152, with nothing that says how much is padding.
    assert!(frames.len() >= FIXTURE_FRAMES && frames.len() < FIXTURE_FRAMES + 2304);
    assert_eq!(frames.len() % 1152, 0);
    let loudest = frames.iter().map(|f| f[0].abs()).fold(0.0, f32::max);
    assert!((0.05..0.7).contains(&loudest), "{loudest}");
    let junk = [&[0x55; 3000][..], MP2].concat();
    assert_eq!(read_all(&mut *sound(&junk, 22050)), frames);
}

/// Layer I at 48 kHz, stereo and 256 kbit/s, with a steady value in the second subband.
fn layer_one_file(frames: usize) -> Vec<u8> {
    let mut bits = String::from("11111111111111111000010000000000");
    // How each of 32 subbands is stored, for both sides in turn: 1 is two bits a sample.
    bits += &"0000".repeat(2);
    bits += &"0001".repeat(2);
    bits += &"0000".repeat(60);
    // Scale factors, then twelve samples for both sides.
    bits += &"000110".repeat(2);
    bits += &"10".repeat(24);
    let mut frame: Vec<u8> = bits
        .as_bytes()
        .chunks(8)
        .map(|byte| {
            byte.iter()
                .enumerate()
                .fold(0, |sum, (i, &bit)| sum | (bit - b'0') << (7 - i))
        })
        .collect();
    frame.resize(256, 0);
    frame.repeat(frames)
}

#[test]
fn layer_one() {
    let file = layer_one_file(20);
    let frames = read_all(&mut *sound(&file, 48000));
    assert_eq!(frames.len(), 20 * 384);
    let loudest = frames.iter().map(|f| f[0].abs()).fold(0.0, f32::max);
    assert!((0.05..1.0).contains(&loudest), "{loudest}");
    let junk = [&[0x55; 3000][..], &file].concat();
    assert_eq!(read_all(&mut *sound(&junk, 48000)), frames);
    check_source(|| sound(&file, 48000), 48000);
}

#[test]
fn mp3_after_junk_and_tags() {
    let expected = read_all(&mut *sound(MP3, 22050));
    let junk = [&[0x55; 3000][..], MP3].concat();
    assert_eq!(read_all(&mut *sound(&junk, 22050)), expected);
    // An ID3v2 tag whose content looks like frames.
    let mut tagged = b"ID3\x04\0\0\0\0\x08\0".to_vec();
    tagged.extend_from_slice(&MP3[MP3.len() - 1024..]);
    let bare_start = MP3.windows(2).position(|w| w == [0xff, 0xf3]).unwrap();
    tagged.extend_from_slice(&MP3[bare_start..]);
    assert_eq!(read_all(&mut *sound(&tagged, 22050)), expected);
}

#[test]
fn mp3_in_wav_with_wrong_length() {
    let expected = read_all(&mut *sound(MP3_WAV, 22050));
    let at = MP3_WAV.windows(4).position(|w| w == b"data").unwrap() + 4;
    for length in [u32::MAX, 0, 100] {
        let mut file = MP3_WAV.to_vec();
        file[at..at + 4].copy_from_slice(&length.to_le_bytes());
        assert_eq!(read_all(&mut *sound(&file, 22050)), expected, "{length}");
    }
}

/// Splitting reads, ending, and seeking, which every source must get right.
fn check_source(mut make: impl FnMut() -> Box<dyn Source>, rate: u32) {
    let whole = read_all(&mut *make());
    for step in [1, 7] {
        assert_eq!(read_in(&mut *make(), step), whole, "step {step}");
    }

    let mut source = make();
    read_all(&mut *source);
    assert_eq!(source.read(&mut [[0.0; 2]; 8]), 0);
    for seconds in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        source.seek(seconds);
        assert_eq!(read_all(&mut *source), whole, "seek {seconds}");
    }
    for seconds in [0.1, 0.02, 0.07] {
        source.seek(seconds);
        let from = ((seconds * f64::from(rate)).round() as usize).min(whole.len());
        assert_eq!(read_all(&mut *source), whole[from..], "seek {seconds}");
    }
    source.seek(1e30);
    assert!(read_all(&mut *source).is_empty());
    source.seek(0.0);
    assert_eq!(read_all(&mut *source), whole);
}

#[test]
fn reading_and_seeking() {
    for file in [ramp().as_slice(), OGG, MP2, MP3, MP3_WAV] {
        for rate in [22050, 48000] {
            check_source(|| sound(file, rate), rate);
        }
    }
    let ima: Vec<u8> = (0..4000u32).map(|i| (i * 37 % 251) as u8).collect();
    let ima = wav(0x11, 2, 22050, 4, 256, &ima);
    check_source(|| sound(&ima, 22050), 22050);
}

#[test]
fn errors() {
    assert!(matches!(error(b""), SoundError::Unknown));
    assert!(matches!(error(&[0; 5000]), SoundError::Unknown));
    assert!(matches!(error(b"MThd\0\0\0\x06"), SoundError::Midi));
    assert!(matches!(error(b"RIFF\x04\0\0\0RMID"), SoundError::Midi));
    for bad in [
        wav(1, 0, 44100, 16, 2, &[0; 4]),
        wav(1, 1, 999, 16, 2, &[0; 4]),
        wav(1, 1, 400_000, 16, 2, &[0; 4]),
        wav(1, 1, 44100, 16, 2, &[]),
        wav(0x1234, 1, 44100, 16, 2, &[0; 4]),
        b"RIFF\x04\0\0\0WAVE".to_vec(),
        b"OggS".to_vec(),
        OGG[..200].to_vec(),
    ] {
        assert!(matches!(error(&bad), SoundError::Broken(_)));
    }
}

struct Random(u64);

impl Random {
    fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % limit as u64) as usize
    }

    fn damage(&mut self, data: &mut [u8]) {
        for _ in 0..1 + self.below(8) {
            let at = self.below(data.len());
            data[at] = match self.below(4) {
                0 => 0,
                1 => 0xff,
                2 => data[at] ^ (1 << self.below(8)),
                _ => self.below(256) as u8,
            };
        }
    }
}

/// Gives damaged Ogg pages a right checksum again, so that the damage gets through
/// to the decoder.
fn repair_ogg(data: &mut [u8]) {
    let mut at = 0;
    while at + 27 <= data.len() && data[at..].starts_with(b"OggS") {
        let segments = usize::from(data[at + 26]);
        let Some(lacing) = data.get(at + 27..at + 27 + segments) else {
            return;
        };
        let len = 27 + segments + lacing.iter().map(|&n| usize::from(n)).sum::<usize>();
        let Some(page) = data.get_mut(at..at + len) else {
            return;
        };
        page[22..26].fill(0);
        let mut crc = 0u32;
        for &byte in page.iter() {
            crc ^= u32::from(byte) << 24;
            for _ in 0..8 {
                crc = (crc << 1) ^ if crc >> 31 == 1 { 0x04c1_1db7 } else { 0 };
            }
        }
        page[22..26].copy_from_slice(&crc.to_le_bytes());
        at += len;
    }
}

fn try_damaged(data: Vec<u8>) {
    if let Ok(mut source) = decode(data, 8000) {
        let frames = read_all(&mut *source);
        assert!(frames.len() < 200_000);
        assert!(frames.iter().flatten().all(|s| s.is_finite()));
        source.seek(0.01);
        read_all(&mut *source);
    }
}

fn damage_files() -> [Vec<u8>; 7] {
    let adpcm: Vec<u8> = (0..600u32).map(|i| (i % 7) as u8).collect();
    [
        OGG.to_vec(),
        MP2.to_vec(),
        MP3.to_vec(),
        MP3_WAV.to_vec(),
        ramp()[..600].to_vec(),
        wav(2, 2, 22050, 4, 128, &adpcm),
        wav(0x11, 2, 22050, 4, 128, &adpcm),
    ]
}

#[test]
fn truncated_files() {
    for file in damage_files() {
        for len in (0..file.len()).step_by(7).chain(0..64) {
            try_damaged(file[..len].to_vec());
        }
    }
}

#[test]
fn corrupted_files() {
    let mut random = Random(0x9e37_79b9_7f4a_7c15);
    for file in damage_files() {
        for case in 0..700 {
            let mut data = file.clone();
            random.damage(&mut data);
            if case % 4 != 0 && data.starts_with(b"OggS") {
                repair_ogg(&mut data);
            }
            try_damaged(data);
        }
    }
}

/// A SoundFont with one instrument: a looped sine that plays 441 Hz at key 69.
fn sound_font() -> Vec<u8> {
    fn list(form: &[u8], chunks: &[(&[u8], Vec<u8>)]) -> Vec<u8> {
        let mut body = form.to_vec();
        for (id, data) in chunks {
            body.extend_from_slice(id);
            body.extend((data.len() as u32).to_le_bytes());
            body.extend_from_slice(data);
        }
        body
    }
    fn name(text: &str) -> Vec<u8> {
        let mut name = text.as_bytes().to_vec();
        name.resize(20, 0);
        name
    }
    let samples: Vec<u8> = (0..1046)
        .map(|i| {
            let angle = std::f64::consts::TAU * f64::from(i) / 100.0;
            if i < 1000 {
                (angle.sin() * 20000.0) as i16
            } else {
                0
            }
        })
        .flat_map(i16::to_le_bytes)
        .collect();
    let preset = |text, bag| [name(text), words(&[0, 0, bag]), vec![0; 12]].concat();
    let instrument = |text, bag| [name(text), words(&[bag])].concat();
    let mut sample = name("sine");
    for value in [0u32, 1000, 100, 900, 44100] {
        sample.extend(value.to_le_bytes());
    }
    sample.extend([69, 0, 0, 0, 1, 0]);

    let info = list(b"INFO", &[(b"ifil", words(&[2, 1]))]);
    let data = list(b"sdta", &[(b"smpl", samples)]);
    let parameters = list(
        b"pdta",
        &[
            (b"phdr", [preset("one", 0), preset("EOP", 1)].concat()),
            (b"pbag", words(&[0, 0, 1, 0])),
            (b"pmod", vec![0; 10]),
            (b"pgen", words(&[41, 0, 0, 0])),
            (
                b"inst",
                [instrument("one", 0), instrument("EOI", 1)].concat(),
            ),
            (b"ibag", words(&[0, 0, 2, 0])),
            (b"imod", vec![0; 10]),
            // Loop, then the sample.
            (b"igen", words(&[54, 1, 53, 0, 0, 0])),
            (b"shdr", [sample, vec![0; 46]].concat()),
        ],
    );
    riff(
        b"sfbk",
        &[(b"LIST", &info), (b"LIST", &data), (b"LIST", &parameters)],
    )
}

/// One note from 0.5 s to 1 s.
fn song() -> Vec<u8> {
    let track: &[u8] = &[
        0, 0xff, 0x51, 3, 0x07, 0xa1, 0x20, // 120 quarters a minute
        0x83, 0x60, 0x90, 69, 100, // after 480 ticks
        0x83, 0x60, 69, 0, // running status: velocity 0 ends the note
        0, 0xff, 0x2f, 0,
    ];
    let mut file = b"MThd\0\0\0\x06\0\0\0\x01\x01\xe0MTrk".to_vec();
    file.extend((track.len() as u32).to_be_bytes());
    file.extend_from_slice(track);
    file
}

#[test]
fn midi_timing() {
    let bank = SoundBank::new(&sound_font()).unwrap();
    for rate in [44100, 8000, 48000] {
        let mut player = MidiPlayer::new(&song(), &bank, rate).unwrap();
        let frames = read_all(&mut player);
        let rate = rate as usize;
        // One second after the end of the track.
        assert!(frames.len().abs_diff(2 * rate) <= 1, "{}", frames.len());
        let first = frames.iter().position(|f| f[0].abs() > 0.01).unwrap();
        assert!(first.abs_diff(rate / 2) < rate / 100, "{first}");
        let held = &frames[rate * 6 / 10..rate * 9 / 10];
        assert!(held.iter().any(|f| f[0].abs() > 0.05));
        // Released, apart from a faint echo.
        assert!(frames[rate * 17 / 10..].iter().all(|f| f[0].abs() < 0.01));
    }
}

#[test]
fn midi_reading_and_seeking() {
    let bank = SoundBank::new(&sound_font()).unwrap();
    for rate in [44100, 8000] {
        check_source(
            || Box::new(MidiPlayer::new(&song(), &bank, rate).unwrap()),
            rate,
        );
    }
    let wrapped = riff(b"RMID", &[(b"data", &song())]);
    let mut player = MidiPlayer::new(&wrapped, &bank, 44100).unwrap();
    let mut plain = MidiPlayer::new(&song(), &bank, 44100).unwrap();
    assert_eq!(read_all(&mut player), read_all(&mut plain));
}

#[test]
fn damaged_midi_and_sound_fonts() {
    let font = sound_font();
    let bank = SoundBank::new(&font).unwrap();
    let midi = song();
    let play = |midi: &[u8], bank: &SoundBank| {
        if let Ok(mut player) = MidiPlayer::new(midi, bank, 16000) {
            player.seek(0.4);
            let mut buffer = [[0.0; 2]; 512];
            for _ in 0..40 {
                player.read(&mut buffer);
            }
        }
    };
    for len in 0..midi.len() {
        play(&midi[..len], &bank);
    }
    for len in (0..font.len()).step_by(3) {
        assert!(SoundBank::new(&font[..len]).is_err());
    }
    let mut random = Random(12345);
    for _ in 0..300 {
        let mut damaged = midi.clone();
        random.damage(&mut damaged);
        play(&damaged, &bank);
    }
    // Damage the tables, which follow the samples.
    let tables = font.windows(4).position(|w| w == b"pdta").unwrap() - 8;
    for case in 0..1000 {
        let mut damaged = font.clone();
        let from = if case % 3 == 0 { 0 } else { tables };
        random.damage(&mut damaged[from..]);
        if let Ok(bank) = SoundBank::new(&damaged) {
            play(&midi, &bank);
        }
    }
}
