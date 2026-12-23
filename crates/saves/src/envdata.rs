// SPDX-License-Identifier: GPL-2.0-or-later
// Ported from ONScripter (ONScripter.cpp), Copyright (c) 2001-2020 Ogapee. All rights reserved.
// Ported from Ponscripter (PonscripterLabel.cpp), a fork of ONScripter,
// Copyright (c) 2001-2008 Ogapee.

//! `envdata`, the settings file.

use crate::bytes::{Reader, put_int, put_string};
use crate::{Error, Result};

/// The number of fields every engine writes.
const FIELDS: u8 = 14;
/// "PONS" as a little-endian integer, before Ponscripter's own settings.
const PONSCRIPTER: &[u8] = b"PONS";

/// The settings. Flags are 1 for on. The fields are in file order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Envdata {
    pub fullscreen: i32,
    pub volume_on: i32,
    /// 0, 1 or 2.
    pub text_speed: i32,
    /// Skip to the end of the page. Ponscripter calls it "draw one page" and ignores it.
    pub skip_to_page_end: i32,
    pub font: Vec<u8>,
    /// Ponscripter writes 0.
    pub cd_audio_on: i32,
    /// Ponscripter writes nothing here.
    pub cd_drive: Vec<u8>,
    /// 100 minus the volume, so that 0 is full volume.
    pub voice_attenuation: i32,
    pub se_attenuation: i32,
    pub music_attenuation: i32,
    pub kidoku_mode: i32,
    /// Lower the music under voices. Only ONScripter-EN uses it.
    pub bgm_down: i32,
    pub save_dir: Vec<u8>,
    /// In milliseconds. Ponscripter writes 1000.
    pub automode_time: i32,
    /// Ponscripter's SDL fullscreen flags. `None` in the other engines' files.
    pub ponscripter_fullscreen_flags: Option<i32>,
    /// How many of the 14 fields above the file holds. Older files are shorter.
    pub field_count: u8,
    /// Bytes after all that is known, from a longer file.
    pub extra: Vec<u8>,
}

impl Default for Envdata {
    /// What ONScripter writes on a first run, with no font name.
    fn default() -> Self {
        Self {
            fullscreen: 0,
            volume_on: 1,
            text_speed: 1,
            skip_to_page_end: 0,
            font: Vec::new(),
            cd_audio_on: 1,
            cd_drive: Vec::new(),
            voice_attenuation: 0,
            se_attenuation: 0,
            music_attenuation: 0,
            kidoku_mode: 1,
            bgm_down: 0,
            save_dir: Vec::new(),
            automode_time: 1000,
            ponscripter_fullscreen_flags: None,
            field_count: FIELDS,
            extra: Vec::new(),
        }
    }
}

enum Field<'a> {
    Int(&'a mut i32),
    Str(&'a mut Vec<u8>),
}

impl Envdata {
    fn fields(&mut self) -> [Field<'_>; FIELDS as usize] {
        use Field::{Int, Str};
        [
            Int(&mut self.fullscreen),
            Int(&mut self.volume_on),
            Int(&mut self.text_speed),
            Int(&mut self.skip_to_page_end),
            Str(&mut self.font),
            Int(&mut self.cd_audio_on),
            Str(&mut self.cd_drive),
            Int(&mut self.voice_attenuation),
            Int(&mut self.se_attenuation),
            Int(&mut self.music_attenuation),
            Int(&mut self.kidoku_mode),
            Int(&mut self.bgm_down),
            Str(&mut self.save_dir),
            Int(&mut self.automode_time),
        ]
    }

    /// Reads a file that may stop after any whole field. Missing fields keep their defaults.
    pub fn read(data: &[u8]) -> Result<Self> {
        let mut env = Self::default();
        let mut reader = Reader::new(data);
        let mut count = 0;
        for field in env.fields() {
            if reader.rest().is_empty() {
                break;
            }
            match field {
                Field::Int(int) => *int = reader.int()?,
                Field::Str(string) => *string = reader.string()?,
            }
            count += 1;
        }
        env.field_count = count;
        let mut rest = reader.rest();
        if let Some(flags) = rest.strip_prefix(PONSCRIPTER) {
            let (flags, after) = flags.split_first_chunk().ok_or(Error::UnexpectedEof)?;
            env.ponscripter_fullscreen_flags = Some(i32::from_le_bytes(*flags));
            rest = after;
        }
        env.extra = rest.to_vec();
        Ok(env)
    }

    pub fn write(&self) -> Vec<u8> {
        let mut env = self.clone();
        let mut out = Vec::new();
        let count = usize::from(env.field_count);
        for field in env.fields().into_iter().take(count) {
            match field {
                Field::Int(int) => put_int(&mut out, *int),
                Field::Str(string) => put_string(&mut out, string),
            }
        }
        if let Some(flags) = self.ponscripter_fullscreen_flags {
            out.extend_from_slice(PONSCRIPTER);
            put_int(&mut out, flags);
        }
        out.extend_from_slice(&self.extra);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_and_truncations() {
        let mut env = Envdata {
            font: b"Sans".to_vec(),
            save_dir: b"saves".to_vec(),
            ..Envdata::default()
        };
        for flags in [None, Some(0x1001)] {
            env.ponscripter_fullscreen_flags = flags;
            let data = env.write();
            assert_eq!(Envdata::read(&data).unwrap(), env);
            for end in 0..data.len() {
                if let Ok(short) = Envdata::read(&data[..end]) {
                    assert_eq!(short.write(), data[..end]);
                }
            }
        }
        let mut long = env.write();
        long.extend_from_slice(b"more");
        assert_eq!(Envdata::read(&long).unwrap().write(), long);
    }
}
