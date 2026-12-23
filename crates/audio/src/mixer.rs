// SPDX-License-Identifier: GPL-2.0-or-later

//! The sound channels of ONScripter, written from the behaviour of its
//! `ONScripter_sound.cpp` and `ONScripter_event.cpp`.

use crate::{Frame, Source};
use std::collections::BTreeMap;

/// Frames mixed in one go.
const BLOCK: usize = 512;

/// A place where one sound can play. A new sound replaces the old one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Slot {
    /// `bgm`, `mp3`, `play` and CD tracks.
    Music,
    /// `loopbgm`: the introduction, which leads into the loop.
    LoopIntro,
    /// `loopbgm`: the part that repeats.
    Loop,
    /// `wave`, and click sounds.
    Wave,
    /// `dwave`. Channel 0 is for voices.
    Channel(u8),
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Playback {
    /// Where to continue after the end, in seconds, or `None` to play once.
    pub loop_from: Option<f64>,
    pub fade_in_ms: u32,
}

impl Playback {
    pub const ONCE: Self = Self {
        loop_from: None,
        fade_in_ms: 0,
    };
    pub const LOOP: Self = Self {
        loop_from: Some(0.0),
        fade_in_ms: 0,
    };
}

/// A sound that is no longer playing, for waits on voices and similar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Finished {
    pub slot: Slot,
    /// It faded out after [`Mixer::fade_out`], instead of reaching its end.
    pub faded: bool,
}

/// A change of loudness in progress, counted in frames.
#[derive(Debug, Clone, Copy)]
struct Fade {
    done: u64,
    length: u64,
    out: bool,
}

impl Fade {
    fn gain(self) -> f32 {
        let part = self.done as f32 / self.length as f32;
        if self.out { 1.0 - part } else { part }
    }
}

struct Voice {
    source: Box<dyn Source>,
    playing: bool,
    loop_from: Option<f64>,
    fade: Option<Fade>,
    /// Set by `chvol`, which overrides the group volume until the next sound.
    own_volume: Option<u8>,
}

/// Mixes all channels into one stereo signal.
pub struct Mixer {
    rate: u32,
    voices: BTreeMap<Slot, Voice>,
    music_volume: u8,
    effect_volume: u8,
    voice_volume: u8,
    muted: bool,
    duck_music: bool,
    finished: Vec<Finished>,
}

impl Mixer {
    /// `rate` is the output rate in Hz. Sources must be created with the same rate.
    pub fn new(rate: u32) -> Self {
        assert!(rate > 0);
        Self {
            rate,
            voices: BTreeMap::new(),
            music_volume: 100,
            effect_volume: 100,
            voice_volume: 100,
            muted: false,
            duck_music: false,
            finished: Vec::new(),
        }
    }

    pub fn rate(&self) -> u32 {
        self.rate
    }

    /// Starts a sound in place of whatever the slot held.
    pub fn play(&mut self, slot: Slot, source: Box<dyn Source>, playback: Playback) {
        self.load(slot, source);
        self.start(slot, playback);
    }

    /// Prepares a sound without starting it, as `dwaveload` does.
    pub fn load(&mut self, slot: Slot, source: Box<dyn Source>) {
        let voice = Voice {
            source,
            playing: false,
            loop_from: None,
            fade: None,
            own_volume: None,
        };
        self.voices.insert(slot, voice);
    }

    /// Plays the sound the slot holds from its beginning, as `dwaveplay` does. Does nothing
    /// if the slot is empty.
    pub fn start(&mut self, slot: Slot, playback: Playback) {
        let length = self.frames(playback.fade_in_ms);
        if let Some(voice) = self.voices.get_mut(&slot) {
            voice.source.seek(0.0);
            voice.playing = true;
            voice.loop_from = playback.loop_from;
            voice.fade = (length > 0).then_some(Fade {
                done: 0,
                length,
                out: false,
            });
        }
    }

    /// `loopbgm`: plays `intro` once and then repeats `body`, with no gap between them.
    pub fn play_loop_with_intro(&mut self, intro: Box<dyn Source>, body: Box<dyn Source>) {
        self.load(Slot::Loop, body);
        self.play(Slot::LoopIntro, intro, Playback::ONCE);
    }

    /// Stops at once and forgets the sound. This is not reported as finished.
    pub fn stop(&mut self, slot: Slot) {
        self.voices.remove(&slot);
    }

    /// Fades to silence, then stops and reports the slot as finished. A fade-out that is
    /// already running is left alone.
    pub fn fade_out(&mut self, slot: Slot, ms: u32) {
        let length = self.frames(ms);
        let Some(voice) = self.voices.get_mut(&slot) else {
            return;
        };
        if voice.fade.is_some_and(|f| f.out) {
            return;
        }
        if length == 0 || !voice.playing {
            self.voices.remove(&slot);
            self.finished.push(Finished { slot, faded: true });
            return;
        }
        // Continue from the current loudness if it was still fading in.
        let gain = voice.fade.map_or(1.0, Fade::gain);
        let done = ((1.0 - gain) * length as f32) as u64;
        voice.fade = Some(Fade {
            done,
            length,
            out: true,
        });
    }

    /// Ends a fade now. The host calls this while the player is skipping.
    pub fn finish_fade(&mut self, slot: Slot) {
        if let Some(voice) = self.voices.get_mut(&slot)
            && let Some(fade) = voice.fade.take()
            && fade.out
        {
            self.voices.remove(&slot);
            self.finished.push(Finished { slot, faded: true });
        }
    }

    pub fn is_playing(&self, slot: Slot) -> bool {
        self.voices.get(&slot).is_some_and(|v| v.playing)
    }

    pub fn is_fading(&self, slot: Slot) -> bool {
        self.voices.get(&slot).is_some_and(|v| v.fade.is_some())
    }

    /// `bgmvol`, from 0 to 100. Higher values count as 100 here and below.
    pub fn set_music_volume(&mut self, volume: u8) {
        self.music_volume = volume.min(100);
    }

    /// `sevol`: all channels but voice and music. Clears volumes set for single channels.
    pub fn set_effect_volume(&mut self, volume: u8) {
        self.effect_volume = volume.min(100);
        for (slot, voice) in &mut self.voices {
            if !matches!(slot, Slot::Music | Slot::Channel(0)) {
                voice.own_volume = None;
            }
        }
    }

    /// `voicevol`: channel 0.
    pub fn set_voice_volume(&mut self, volume: u8) {
        self.voice_volume = volume.min(100);
        if let Some(voice) = self.voices.get_mut(&Slot::Channel(0)) {
            voice.own_volume = None;
        }
    }

    /// `chvol`: lasts until the channel gets another sound or its group volume changes.
    pub fn set_slot_volume(&mut self, slot: Slot, volume: u8) {
        if let Some(voice) = self.voices.get_mut(&slot) {
            voice.own_volume = Some(volume.min(100));
        }
    }

    pub fn set_muted(&mut self, muted: bool) {
        self.muted = muted;
    }

    /// `bgmdownmode`: halve the music while channel 0 plays.
    pub fn set_duck_music(&mut self, duck: bool) {
        self.duck_music = duck;
    }

    /// Everything that ended since the last call, oldest first.
    pub fn take_finished(&mut self) -> Vec<Finished> {
        std::mem::take(&mut self.finished)
    }

    fn frames(&self, ms: u32) -> u64 {
        u64::from(ms) * u64::from(self.rate) / 1000
    }

    fn volume(&self, slot: Slot, voice: &Voice) -> f32 {
        let group = match slot {
            Slot::Music => self.music_volume,
            Slot::Channel(0) => self.voice_volume,
            _ => self.effect_volume,
        };
        let volume = f32::from(voice.own_volume.unwrap_or(group)) / 100.0;
        let ducked = slot == Slot::Music && self.duck_music && self.is_playing(Slot::Channel(0));
        if ducked { volume / 2.0 } else { volume }
    }

    /// Fills `out` with the next frames. Silence if nothing plays.
    pub fn render(&mut self, out: &mut [Frame]) {
        for block in out.chunks_mut(BLOCK) {
            self.render_block(block);
        }
    }

    fn render_block(&mut self, out: &mut [Frame]) {
        out.fill([0.0; 2]);
        // Volumes are settled before mixing, so slot order does not matter for ducking.
        let playing: Vec<(Slot, f32)> = self
            .voices
            .iter()
            .filter(|(_, v)| v.playing)
            .map(|(&slot, v)| (slot, self.volume(slot, v)))
            .collect();
        let mut loop_starts_at = None;
        for (slot, volume) in playing {
            if let Some(end) = self.mix(slot, volume, out)
                && slot == Slot::LoopIntro
            {
                loop_starts_at = Some(end);
            }
        }
        if let Some(at) = loop_starts_at
            && let Some(body) = self.voices.get(&Slot::Loop)
        {
            let volume = self.volume(Slot::Loop, body);
            self.start(Slot::Loop, Playback::LOOP);
            self.mix(Slot::Loop, volume, &mut out[at..]);
        }
        for [left, right] in out {
            // A loud mix is cut off, as in SDL_mixer.
            let level = |s: f32| if self.muted { 0.0 } else { s.clamp(-1.0, 1.0) };
            (*left, *right) = (level(*left), level(*right));
        }
    }

    /// Adds one slot to `out`. If its sound ended, returns the frame where it did.
    fn mix(&mut self, slot: Slot, volume: f32, out: &mut [Frame]) -> Option<usize> {
        let voice = self.voices.get_mut(&slot)?;
        let mut buffer = [[0.0; 2]; BLOCK];
        let mut at = 0;
        let mut just_rewound = false;
        let mut faded = false;
        while at < out.len() {
            let mut want = out.len() - at;
            if let Some(fade) = voice.fade {
                if fade.done >= fade.length {
                    voice.fade = None;
                    if fade.out {
                        faded = true;
                        break;
                    }
                } else {
                    want = want.min((fade.length - fade.done) as usize);
                }
            }
            let got = voice.source.read(&mut buffer[..want]).min(want);
            for (sum, frame) in out[at..at + got].iter_mut().zip(&buffer) {
                let mut gain = volume;
                if let Some(fade) = &mut voice.fade {
                    gain *= fade.gain();
                    fade.done += 1;
                }
                sum[0] += frame[0] * gain;
                sum[1] += frame[1] * gain;
            }
            at += got;
            if got > 0 {
                just_rewound = false;
            }
            if got < want {
                match voice.loop_from {
                    // Nothing after a rewind means an empty loop, which would never end.
                    Some(seconds) if !just_rewound => {
                        voice.source.seek(seconds);
                        just_rewound = true;
                    }
                    _ => break,
                }
            }
        }
        if at == out.len() {
            return None;
        }
        self.voices.remove(&slot);
        self.finished.push(Finished { slot, faded });
        Some(at)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 1000;

    /// Counts up from `start` in thousandths, so that every frame can be told apart.
    struct Ramp {
        start: u32,
        length: u32,
        position: u32,
    }

    fn ramp(start: u32, length: u32) -> Box<dyn Source> {
        Box::new(Ramp {
            start,
            length,
            position: 0,
        })
    }

    impl Source for Ramp {
        fn read(&mut self, out: &mut [Frame]) -> usize {
            let count = out.len().min((self.length - self.position) as usize);
            for frame in &mut out[..count] {
                let value = (self.start + self.position) as f32 / 1000.0;
                *frame = [value, -value];
                self.position += 1;
            }
            count
        }

        fn seek(&mut self, seconds: f64) {
            self.position = ((seconds * f64::from(RATE)) as u32).min(self.length);
        }
    }

    /// Always at the same level.
    struct Flat(f32, usize);

    impl Source for Flat {
        fn read(&mut self, out: &mut [Frame]) -> usize {
            let count = out.len().min(self.1);
            self.1 -= count;
            out[..count].fill([self.0; 2]);
            count
        }

        fn seek(&mut self, _: f64) {}
    }

    fn flat(level: f32) -> Box<dyn Source> {
        Box::new(Flat(level, usize::MAX))
    }

    fn render(mixer: &mut Mixer, frames: usize) -> Vec<u32> {
        let mut out = vec![[9.0; 2]; frames];
        mixer.render(&mut out);
        out.iter()
            .map(|&[left, _]| (left * 1000.0).round() as u32)
            .collect()
    }

    fn ended(slot: Slot) -> Finished {
        Finished { slot, faded: false }
    }

    #[test]
    fn plays_once_and_reports_the_end() {
        let mut mixer = Mixer::new(RATE);
        mixer.play(Slot::Wave, ramp(1, 3), Playback::ONCE);
        assert_eq!(render(&mut mixer, 5), [1, 2, 3, 0, 0]);
        assert!(!mixer.is_playing(Slot::Wave));
        assert_eq!(mixer.take_finished(), [ended(Slot::Wave)]);
        assert!(mixer.take_finished().is_empty());
    }

    #[test]
    fn loops_without_a_gap() {
        let mut mixer = Mixer::new(RATE);
        let playback = Playback {
            loop_from: Some(0.002),
            fade_in_ms: 0,
        };
        mixer.play(Slot::Music, ramp(1, 4), playback);
        assert_eq!(render(&mut mixer, 9), [1, 2, 3, 4, 3, 4, 3, 4, 3]);
        assert_eq!(render(&mut mixer, 2), [4, 3]);
        assert!(mixer.take_finished().is_empty());
    }

    #[test]
    fn empty_loops_end() {
        let mut mixer = Mixer::new(RATE);
        mixer.play(Slot::Music, ramp(1, 0), Playback::LOOP);
        let past_the_end = Playback {
            loop_from: Some(99.0),
            fade_in_ms: 0,
        };
        mixer.play(Slot::Wave, ramp(1, 2), past_the_end);
        assert_eq!(render(&mut mixer, 4), [1, 2, 0, 0]);
        let want = [ended(Slot::Music), ended(Slot::Wave)];
        assert_eq!(mixer.take_finished(), want);
    }

    #[test]
    fn intro_leads_into_the_loop() {
        let mut mixer = Mixer::new(RATE);
        mixer.play_loop_with_intro(ramp(1, 3), ramp(11, 2));
        assert_eq!(render(&mut mixer, 8), [1, 2, 3, 11, 12, 11, 12, 11]);
        assert_eq!(mixer.take_finished(), [ended(Slot::LoopIntro)]);
        // The join may also fall exactly between two calls.
        mixer.play_loop_with_intro(ramp(1, 2), ramp(11, 2));
        assert_eq!(render(&mut mixer, 2), [1, 2]);
        assert_eq!(render(&mut mixer, 3), [11, 12, 11]);
    }

    #[test]
    fn loaded_sounds_wait_and_replay() {
        let mut mixer = Mixer::new(RATE);
        let slot = Slot::Channel(3);
        mixer.start(slot, Playback::ONCE);
        mixer.load(slot, ramp(1, 9));
        assert_eq!(render(&mut mixer, 2), [0, 0]);
        mixer.start(slot, Playback::ONCE);
        assert_eq!(render(&mut mixer, 2), [1, 2]);
        mixer.start(slot, Playback::ONCE);
        assert_eq!(render(&mut mixer, 2), [1, 2]);
        mixer.stop(slot);
        assert_eq!(render(&mut mixer, 1), [0]);
        assert!(mixer.take_finished().is_empty());
    }

    #[test]
    fn fades() {
        let mut mixer = Mixer::new(RATE);
        let playback = Playback {
            loop_from: None,
            fade_in_ms: 4,
        };
        mixer.play(Slot::Music, flat(0.8), playback);
        assert_eq!(render(&mut mixer, 6), [0, 200, 400, 600, 800, 800]);
        assert!(!mixer.is_fading(Slot::Music));
        mixer.fade_out(Slot::Music, 4);
        assert_eq!(render(&mut mixer, 2), [800, 600]);
        mixer.fade_out(Slot::Music, 1000);
        assert_eq!(render(&mut mixer, 3), [400, 200, 0]);
        let faded = Finished {
            slot: Slot::Music,
            faded: true,
        };
        assert_eq!(mixer.take_finished(), [faded]);

        // A fade-out during a fade-in starts from the level reached so far.
        mixer.play(Slot::Music, flat(0.8), playback);
        render(&mut mixer, 2);
        mixer.fade_out(Slot::Music, 8);
        assert_eq!(render(&mut mixer, 2), [400, 300]);
        mixer.finish_fade(Slot::Music);
        assert_eq!(mixer.take_finished(), [faded]);

        mixer.play(Slot::Music, flat(0.8), playback);
        mixer.finish_fade(Slot::Music);
        assert_eq!(render(&mut mixer, 1), [800]);
        mixer.fade_out(Slot::Music, 0);
        assert_eq!(mixer.take_finished(), [faded]);
    }

    #[test]
    fn volumes() {
        let mut mixer = Mixer::new(RATE);
        let mut level = |set: &dyn Fn(&mut Mixer), slot: Slot| {
            mixer.play(slot, flat(0.4), Playback::ONCE);
            set(&mut mixer);
            let value = render(&mut mixer, 1)[0];
            mixer.stop(slot);
            value
        };
        let (music, wave) = (Slot::Music, Slot::Wave);
        let (voice, channel) = (Slot::Channel(0), Slot::Channel(1));
        assert_eq!(level(&|m| m.set_music_volume(50), music), 200);
        assert_eq!(level(&|m| m.set_voice_volume(25), voice), 100);
        assert_eq!(level(&|_| (), channel), 400);
        assert_eq!(level(&|m| m.set_effect_volume(10), wave), 40);
        assert_eq!(level(&|m| m.set_slot_volume(channel, 255), channel), 400);
        // A volume for one channel does not outlive its sound.
        assert_eq!(level(&|_| (), channel), 40);
        assert_eq!(level(&|m| m.set_muted(true), music), 0);
    }

    #[test]
    fn music_ducks_under_voices() {
        let mut mixer = Mixer::new(RATE);
        mixer.set_duck_music(true);
        mixer.play(Slot::Music, flat(0.8), Playback::ONCE);
        assert_eq!(render(&mut mixer, 1), [800]);
        mixer.play(Slot::Channel(0), Box::new(Flat(0.0, 2)), Playback::ONCE);
        assert_eq!(render(&mut mixer, 2), [400, 400]);
        render(&mut mixer, 1);
        assert_eq!(render(&mut mixer, 1), [800]);
    }

    #[test]
    fn loud_mixes_are_clipped_and_ears_kept_apart() {
        let mut mixer = Mixer::new(RATE);
        mixer.play(Slot::Channel(1), ramp(700, 5), Playback::ONCE);
        mixer.play(Slot::Channel(2), ramp(700, 5), Playback::ONCE);
        let mut out = [[0.0; 2]; 1];
        mixer.render(&mut out);
        assert_eq!(out, [[1.0, -1.0]]);
    }

    #[test]
    fn output_does_not_depend_on_call_sizes() {
        let run = |sizes: &[usize]| {
            let mut mixer = Mixer::new(RATE);
            mixer.play_loop_with_intro(ramp(1, 700), ramp(100, 333));
            let playback = Playback {
                loop_from: Some(0.1),
                fade_in_ms: 777,
            };
            mixer.play(Slot::Music, ramp(1, 450), playback);
            let mut all = Vec::new();
            for &size in sizes.iter().cycle() {
                if all.len() + size > 4000 {
                    all.extend(render(&mut mixer, 4000 - all.len()));
                    return all;
                }
                all.extend(render(&mut mixer, size));
            }
            unreachable!()
        };
        let whole = run(&[4000]);
        assert_eq!(run(&[1]), whole);
        assert_eq!(run(&[511, 2, 513]), whole);
    }
}
