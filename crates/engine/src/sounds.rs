// SPDX-License-Identifier: GPL-2.0-or-later
// Ported from ONScripter (ONScripter_command.cpp, ONScripter_sound.cpp), Copyright (c)
// 2001-2020 Ogapee. All rights reserved.

//! What is playing, as far as a save file keeps it.

use std::collections::BTreeSet;

use nscript_script::{ArgValue, IntArg, Source, StrArg};

use crate::{Request, args::Args};

/// A file, and whether it repeats. The file is empty if nothing plays.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Track {
    pub file: Vec<u8>,
    pub looped: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Sounds {
    pub midi: Track,
    pub wave: Track,
    /// `play "*5"`.
    pub cd: Option<i32>,
    pub cd_looped: bool,
    pub music: Track,
    /// Whether a save keeps the music.
    pub keeps_music: bool,
    /// Intro and loop.
    pub loop_bgm: [Vec<u8>; 2],
    pub channels: BTreeSet<i32>,
}

impl Sounds {
    pub fn follow(&mut self, command: &str, a: Args<'_>) {
        match command {
            "bgm" | "mp3loop" | "bgmonce" | "mp3" | "mp3save" => {
                self.stop_music();
                let looped = matches!(command, "bgm" | "mp3loop");
                self.keeps_music = looped || command == "mp3save";
                self.music = Track {
                    file: a.bytes(0).to_vec(),
                    looped,
                };
            }
            "play" | "playonce" => {
                self.stop_music();
                let looped = command == "play";
                match a.bytes(0) {
                    [b'*', track @ ..] => {
                        let track = std::str::from_utf8(track).ok();
                        self.cd = track.and_then(|t| t.trim().parse().ok());
                        self.cd_looped = looped;
                    }
                    file => {
                        self.midi = Track {
                            file: file.to_vec(),
                            looped,
                        }
                    }
                }
            }
            "bgmstop" | "mp3stop" | "playstop" => self.stop_music(),
            "stop" => {
                self.stop_music();
                self.wave = Track::default();
            }
            "wave" | "waveloop" => {
                self.wave = Track {
                    file: a.bytes(0).to_vec(),
                    looped: command == "waveloop",
                }
            }
            "wavestop" => self.wave = Track::default(),
            "loopbgm" => {
                self.loop_bgm = [a.bytes(0).to_vec(), a.bytes(1).to_vec()];
                self.keeps_music = true;
            }
            "loopbgmstop" => self.loop_bgm = Default::default(),
            "dwave" | "dwaveloop" | "dwaveplay" | "dwaveplayloop" => {
                self.channels.insert(a.int(0));
            }
            "dwavestop" => {
                self.channels.remove(&a.int(0));
            }
            _ => {}
        }
    }

    pub fn stop_music(&mut self) {
        self.midi = Track::default();
        self.music = Track::default();
        self.cd = None;
    }

    /// Stops everything.
    pub fn stop_requests(&self) -> Vec<Request> {
        let mut requests = vec![request("stop", &[]), request("loopbgmstop", &[])];
        for &channel in &self.channels {
            requests.push(Request::Sound {
                command: "dwavestop",
                args: vec![ArgValue::Int(IntArg {
                    value: channel,
                    source: Source::Const,
                })],
            });
        }
        requests
    }

    /// Starts what a loaded game plays. Sounds that play only once are over by then.
    pub fn start_requests(&self) -> Vec<Request> {
        let mut requests = Vec::new();
        let mut start = |command, files: &[&[u8]]| {
            if files.iter().all(|file| !file.is_empty()) {
                requests.push(request(command, files));
            }
        };
        if self.midi.looped {
            start("play", &[&self.midi.file]);
        }
        if self.wave.looped {
            start("waveloop", &[&self.wave.file]);
        }
        if let Some(track) = self.cd {
            let command = if self.cd_looped { "play" } else { "playonce" };
            start(command, &[format!("*{track}").as_bytes()]);
        }
        let command = if self.music.looped { "bgm" } else { "mp3save" };
        start(command, &[&self.music.file]);
        start("loopbgm", &[&self.loop_bgm[0], &self.loop_bgm[1]]);
        requests
    }
}

pub(crate) fn request(command: &'static str, files: &[&[u8]]) -> Request {
    let args = files.iter().map(|file| {
        ArgValue::Str(StrArg {
            value: file.to_vec(),
            source: Source::Const,
        })
    });
    Request::Sound {
        command,
        args: args.collect(),
    }
}
