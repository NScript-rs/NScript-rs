// SPDX-License-Identifier: GPL-2.0-or-later

//! What the programs around the engine share: the desktop player, the phone apps and the web page.

#[cfg_attr(target_family = "wasm", path = "page.rs")]
mod device;
mod game;
mod language;
mod sound;
mod view;

use std::error::Error;

use nscript_engine::{Engine, Request};
use nscript_script::ArgValue;

#[cfg(target_family = "wasm")]
pub use device::set_page_rate;
pub use device::{Stream, open_device};
pub use game::{holds_game, is_script_name};
pub use language::{USAGE, set_language, translate, translate_with};
pub use sound::SoundPlayer;
pub use view::View;

/// Tells the engine which sounds have come to their end.
pub fn report_finished_sounds(engine: &mut Engine, sound: &mut Option<SoundPlayer>) {
    let finished = sound.as_mut().map(SoundPlayer::take_finished_channels);
    for channel in finished.unwrap_or_default() {
        engine.sound_ended(channel);
    }
}

/// Carries out a request that is about sound, or gives back another one. The error is a sound
/// that cannot be played, which does not stop the game.
pub fn carry_out_sound(
    engine: &mut Engine,
    sound: &mut Option<SoundPlayer>,
    request: Request,
) -> Result<Option<Request>, Box<dyn Error>> {
    match request {
        Request::Sound { command, args } => {
            let result = match sound {
                Some(sound) => sound.command(command, &args, &mut |name| engine.read_file(name)),
                None => Ok(()),
            };
            // Otherwise a script could wait for ever for the end of a sound.
            if let (true, true, Some(ArgValue::Int(channel))) = (
                sound.is_none() || result.is_err(),
                command.starts_with("dwave"),
                args.first(),
            ) {
                engine.sound_ended(channel.value);
            }
            result?;
        }
        Request::ButtonSound { channel, file } => {
            if let Some(sound) = sound {
                sound.play_channel(channel, &file, &mut |name| engine.read_file(name))?;
            }
        }
        Request::MovieSound { file, is_loop } => {
            if let (Some(sound), Some(data)) = (sound, engine.read_file(&file)) {
                sound.play_movie(data, is_loop)?;
            }
        }
        Request::MovieEnd => {
            if let Some(sound) = sound {
                sound.end_movie();
            }
        }
        other => return Ok(Some(other)),
    }
    Ok(None)
}
