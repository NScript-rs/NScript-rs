// SPDX-License-Identifier: GPL-2.0-or-later

//! Sound commands, and the audio device.
//!
//! The behaviour follows ogapee's ONScripter, Copyright (c) 2001-2020 Ogapee, except that the
//! game does not stop while music fades.

use std::{
    error::Error,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
};

use cpal::{
    ErrorKind, FromSample, SampleFormat, SizedSample, Stream, StreamConfig,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};
use nscript_audio::{Frame, MidiPlayer, Mixer, Playback, Slot, SoundBank, Source, decode};
use nscript_script::ArgValue;
use nscript_video::Movie;

/// The highest `dwave` channel.
const LAST_CHANNEL: i32 = 49;

/// Reads a file of the game.
pub type ReadFile<'a> = &'a mut dyn FnMut(&[u8]) -> Option<Vec<u8>>;

pub struct SoundPlayer {
    mixer: Arc<Mutex<Mixer>>,
    rate: u32,
    /// Set when the audio device is gone.
    is_lost: Arc<AtomicBool>,
    /// Instruments for MIDI music.
    bank: Option<SoundBank>,
    fade_in: u32,
    fade_out: u32,
}

impl SoundPlayer {
    pub fn new(rate: u32, bank: Option<SoundBank>) -> Self {
        Self {
            mixer: Arc::new(Mutex::new(Mixer::new(rate))),
            rate,
            is_lost: Arc::default(),
            bank,
            fade_in: 0,
            fade_out: 0,
        }
    }

    /// Whether the audio device is gone, for example because a headphone was pulled out.
    /// [`SoundPlayer::reopen`] goes on with another one.
    pub fn is_lost(&self) -> bool {
        self.is_lost.load(Relaxed)
    }

    /// Plays on the device that is now the default one. Drop the old stream first.
    pub fn reopen(&self) -> Result<Stream, Box<dyn Error>> {
        let (device, format, mut config) = default_device()?;
        config.sample_rate = self.rate;
        self.is_lost.store(false, Relaxed);
        self.open(&device, format, config)
    }

    fn open(
        &self,
        device: &cpal::Device,
        format: SampleFormat,
        config: StreamConfig,
    ) -> Result<Stream, Box<dyn Error>> {
        let stream = match format {
            SampleFormat::F32 => self.open_stream::<f32>(device, config),
            SampleFormat::I16 => self.open_stream::<i16>(device, config),
            SampleFormat::I32 => self.open_stream::<i32>(device, config),
            SampleFormat::U16 => self.open_stream::<u16>(device, config),
            SampleFormat::U8 => self.open_stream::<u8>(device, config),
            other => Err(format!("unsupported audio format {other}").into()),
        }?;
        stream.play()?;
        Ok(stream)
    }

    fn open_stream<T: SizedSample + FromSample<f32>>(
        &self,
        device: &cpal::Device,
        config: StreamConfig,
    ) -> Result<Stream, Box<dyn Error>> {
        let mixer = Arc::clone(&self.mixer);
        let channels = usize::from(config.channels).max(1);
        let mut frames = Vec::<Frame>::new();
        let fill = move |out: &mut [T], _: &cpal::OutputCallbackInfo| {
            frames.resize(out.len() / channels, [0.0; 2]);
            mixer
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .render(&mut frames);
            for (out, &[left, right]) in out.chunks_exact_mut(channels).zip(&frames) {
                out.fill(T::EQUILIBRIUM);
                match out {
                    [one] => *one = T::from_sample((left + right) / 2.0),
                    [first, second, ..] => {
                        *first = T::from_sample(left);
                        *second = T::from_sample(right);
                    }
                    [] => {}
                }
            }
        };
        let is_lost = Arc::clone(&self.is_lost);
        let report = move |e: cpal::Error| {
            eprintln!("sound: {e}");
            if matches!(
                e.kind(),
                ErrorKind::DeviceNotAvailable
                    | ErrorKind::StreamInvalidated
                    | ErrorKind::BackendError
            ) {
                is_lost.store(true, Relaxed);
            }
        };
        Ok(device.build_output_stream(config, fill, report, None)?)
    }

    /// `dwave` channels whose sound has come to its end since the last call.
    pub fn take_finished_channels(&mut self) -> Vec<i32> {
        let finished = self.lock().take_finished();
        let channels = finished.into_iter().filter_map(|f| match f.slot {
            Slot::Channel(channel) => Some(channel.into()),
            _ => None,
        });
        channels.collect()
    }

    /// Carries out a sound command. The error is a sound that cannot be played, which does not
    /// stop the game.
    pub fn command(
        &mut self,
        command: &str,
        args: &[ArgValue],
        read: ReadFile<'_>,
    ) -> Result<(), Box<dyn Error>> {
        let int = |n: usize| match args.get(n) {
            Some(ArgValue::Int(v)) => v.value,
            _ => 0,
        };
        let name = |n: usize| match args.get(n) {
            Some(ArgValue::Str(v)) => v.value.as_slice(),
            _ => b"",
        };
        let volume = |n| int(n).clamp(0, 100) as u8;
        let channel = Slot::Channel(int(0).clamp(0, LAST_CHANNEL) as u8);
        let once_or_loop = |looped| {
            if looped {
                Playback::LOOP
            } else {
                Playback::ONCE
            }
        };
        match command {
            "bgm" | "bgmonce" | "mp3" | "mp3loop" | "mp3save" => {
                self.lock().stop(Slot::Music);
                let (loop_from, file) = split_loop_start(name(0));
                if !file.is_empty() {
                    let source = self.load(file, read)?;
                    let playback = Playback {
                        loop_from: matches!(command, "bgm" | "mp3loop").then_some(loop_from),
                        fade_in_ms: self.fade_in,
                    };
                    self.lock().play(Slot::Music, source, playback);
                }
            }
            "play" | "playonce" => {
                self.lock().stop(Slot::Music);
                let source = match name(0) {
                    [b'*', track @ ..] => self.load_track(track, read)?,
                    file => self.load(file, read)?,
                };
                self.lock()
                    .play(Slot::Music, source, once_or_loop(command == "play"));
            }
            "bgmstop" | "mp3stop" => self.stop_music(),
            "playstop" => self.lock().stop(Slot::Music),
            "stop" => {
                self.stop_music();
                self.lock().stop(Slot::Wave);
            }
            "bgmfadein" | "mp3fadein" => self.fade_in = int(0).max(0) as u32,
            // CD tracks play as files, in the place of music.
            "bgmfadeout" | "mp3fadeout" | "cdfadeout" => self.fade_out = int(0).max(0) as u32,
            "bgmvol" | "mp3vol" => self.lock().set_music_volume(volume(0)),
            "sevol" => self.lock().set_effect_volume(volume(0)),
            "voicevol" => self.lock().set_voice_volume(volume(0)),
            "chvol" => self.lock().set_slot_volume(channel, volume(1)),
            "wave" | "waveloop" => {
                self.lock().stop(Slot::Wave);
                let source = self.load(name(0), read)?;
                self.lock()
                    .play(Slot::Wave, source, once_or_loop(command == "waveloop"));
            }
            "wavestop" => self.lock().stop(Slot::Wave),
            "dwave" | "dwaveloop" => {
                let source = self.load(name(1), read)?;
                self.lock()
                    .play(channel, source, once_or_loop(command == "dwaveloop"));
            }
            "dwaveload" => {
                let source = self.load(name(1), read)?;
                self.lock().load(channel, source);
            }
            "dwaveplay" | "dwaveplayloop" => {
                self.lock()
                    .start(channel, once_or_loop(command == "dwaveplayloop"));
            }
            "dwavestop" => self.lock().stop(channel),
            "loopbgm" => {
                let intro = self.load(name(0), read)?;
                let body = self.load(name(1), read)?;
                self.lock().play_loop_with_intro(intro, body);
            }
            "loopbgmstop" => {
                let mut mixer = self.lock();
                mixer.stop(Slot::LoopIntro);
                mixer.stop(Slot::Loop);
            }
            _ => return Err(format!("{command} is not supported yet").into()),
        }
        Ok(())
    }

    /// Plays the sound of a movie, which starts now.
    pub fn play_movie(&mut self, data: Vec<u8>, is_loop: bool) -> Result<(), Box<dyn Error>> {
        let movie = Movie::open(data)?;
        if let Some(source) = movie.sound(self.rate) {
            let playback = if is_loop {
                Playback::LOOP
            } else {
                Playback::ONCE
            };
            let mut source = source?;
            let delay = movie.sound_delay_ms();
            if delay < 0 {
                source.seek(-delay as f64 / 1000.0);
            }
            self.lock().play(Slot::Music, source, playback);
        }
        Ok(())
    }

    pub fn end_movie(&mut self) {
        self.lock().stop(Slot::Music);
    }

    /// Plays a sound of a button.
    pub fn play_channel(
        &mut self,
        channel: i32,
        file: &[u8],
        read: ReadFile<'_>,
    ) -> Result<(), Box<dyn Error>> {
        let source = self.load(file, read)?;
        let slot = Slot::Channel(channel.clamp(0, LAST_CHANNEL) as u8);
        self.lock().play(slot, source, Playback::ONCE);
        Ok(())
    }

    fn stop_music(&self) {
        let mut mixer = self.lock();
        if self.fade_out > 0 {
            mixer.fade_out(Slot::Music, self.fade_out);
        } else {
            mixer.stop(Slot::Music);
        }
    }

    /// A CD track, which games on disk keep as a file.
    fn load_track(
        &self,
        track: &[u8],
        read: ReadFile<'_>,
    ) -> Result<Box<dyn Source>, Box<dyn Error>> {
        let track: u32 = std::str::from_utf8(track)?.trim().parse()?;
        let names = ["mp3", "ogg", "wav"].map(|kind| format!("cd\\track{track:02}.{kind}"));
        let Some(data) = names.iter().find_map(|name| read(name.as_bytes())) else {
            return Err(format!("CD track {track} not found").into());
        };
        self.decode(data)
    }

    fn load(&self, name: &[u8], read: ReadFile<'_>) -> Result<Box<dyn Source>, Box<dyn Error>> {
        let shown = String::from_utf8_lossy(name);
        let data = read(name).ok_or_else(|| format!("{shown} not found"))?;
        self.decode(data)
            .map_err(|e| format!("{shown}: {e}").into())
    }

    fn decode(&self, data: Vec<u8>) -> Result<Box<dyn Source>, Box<dyn Error>> {
        if !data.starts_with(b"MThd") {
            return Ok(decode(data, self.rate)?);
        }
        let bank = self.bank.as_ref().ok_or("MIDI music needs a SoundFont")?;
        Ok(Box::new(MidiPlayer::new(&data, bank, self.rate)?))
    }

    fn lock(&self) -> MutexGuard<'_, Mixer> {
        self.mixer.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// `(12.5)file.ogg` repeats from 12.5 seconds.
fn split_loop_start(name: &[u8]) -> (f64, &[u8]) {
    let parts = name
        .strip_prefix(b"(")
        .and_then(|rest| Some((rest, rest.iter().position(|&b| b == b')')?)));
    let Some((rest, end)) = parts else {
        return (0.0, name);
    };
    let seconds = std::str::from_utf8(&rest[..end])
        .ok()
        .and_then(|s| s.trim().parse().ok());
    (
        seconds
            .filter(|s: &f64| s.is_finite() && *s >= 0.0)
            .unwrap_or(0.0),
        &rest[end + 1..],
    )
}

/// Opens the default audio device. The sound stops when the stream is dropped.
pub fn open_device(bank: Option<SoundBank>) -> Result<(SoundPlayer, Stream), Box<dyn Error>> {
    let (device, format, config) = default_device()?;
    let player = SoundPlayer::new(config.sample_rate, bank);
    let stream = player.open(&device, format, config)?;
    Ok((player, stream))
}

fn default_device() -> Result<(cpal::Device, SampleFormat, StreamConfig), Box<dyn Error>> {
    let device = cpal::default_host()
        .default_output_device()
        .ok_or("no audio device")?;
    let supported = device.default_output_config()?;
    let format = supported.sample_format();
    Ok((device, format, supported.into()))
}

#[cfg(test)]
mod tests {
    use nscript_script::{IntArg, Source as ValueSource, StrArg};

    use super::*;

    fn int(value: i32) -> ArgValue {
        ArgValue::Int(IntArg {
            value,
            source: ValueSource::Const,
        })
    }

    fn text(value: &str) -> ArgValue {
        ArgValue::Str(StrArg {
            value: value.into(),
            source: ValueSource::Const,
        })
    }

    /// A tenth of a second of full-scale samples at 8 kHz.
    fn wav() -> Vec<u8> {
        let samples = [0x7fffu16.to_le_bytes(); 800].concat();
        let mut out = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0".to_vec();
        out.extend(8000u32.to_le_bytes());
        out.extend(16000u32.to_le_bytes());
        out.extend([2, 0, 16, 0]);
        out.extend(b"data");
        out.extend((samples.len() as u32).to_le_bytes());
        out.extend(samples);
        out
    }

    fn loudness(player: &SoundPlayer, frames: usize) -> f32 {
        let mut out = vec![[0.0; 2]; frames];
        player.lock().render(&mut out);
        out.last().map_or(0.0, |f| f[0].abs())
    }

    fn run(player: &mut SoundPlayer, command: &str, args: &[ArgValue]) -> Result<(), String> {
        let mut read = |name: &[u8]| (name != b"missing.wav").then(wav);
        player
            .command(command, args, &mut read)
            .map_err(|e| e.to_string())
    }

    #[test]
    fn plays_repeats_and_stops() {
        let mut player = SoundPlayer::new(8000, None);
        run(&mut player, "bgm", &[text("a.wav")]).unwrap();
        assert!(loudness(&player, 2000) > 0.9);
        run(&mut player, "bgmvol", &[int(50)]).unwrap();
        assert!((loudness(&player, 100) - 0.5).abs() < 0.01);
        run(&mut player, "bgmstop", &[]).unwrap();
        assert_eq!(loudness(&player, 100), 0.0);

        run(&mut player, "dwave", &[int(3), text("a.wav")]).unwrap();
        assert!(loudness(&player, 100) > 0.9);
        assert_eq!(loudness(&player, 2000), 0.0);
    }

    #[test]
    fn fades_music_only_when_stopped() {
        let mut player = SoundPlayer::new(8000, None);
        run(&mut player, "bgm", &[text("a.wav")]).unwrap();
        run(&mut player, "bgmfadeout", &[int(1000)]).unwrap();
        run(&mut player, "bgmstop", &[]).unwrap();
        assert!((loudness(&player, 4000) - 0.5).abs() < 0.05);
        assert_eq!(loudness(&player, 5000), 0.0);
    }

    #[test]
    fn missing_sound_is_silent() {
        let mut player = SoundPlayer::new(8000, None);
        run(&mut player, "wave", &[text("a.wav")]).unwrap();
        let error = run(&mut player, "wave", &[text("missing.wav")]).unwrap_err();
        assert_eq!(error, "missing.wav not found");
        assert_eq!(loudness(&player, 10), 0.0);
        run(&mut player, "play", &[text("*2")]).unwrap();
        assert!(loudness(&player, 10) > 0.9);
    }

    #[test]
    fn loop_start() {
        assert_eq!(split_loop_start(b"(1.5)a.ogg"), (1.5, &b"a.ogg"[..]));
        assert_eq!(split_loop_start(b"a(1).ogg"), (0.0, &b"a(1).ogg"[..]));
    }
}
