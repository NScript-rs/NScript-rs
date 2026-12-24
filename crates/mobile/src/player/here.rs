// SPDX-License-Identifier: GPL-2.0-or-later

//! Runs a game without a thread, for the web page. The page calls [`step`] when it is time.

use std::{
    cell::RefCell,
    sync::Arc,
    time::{Duration, Instant},
};

use nscript_audio::Frame;

use super::{Command, Config, Game, Shared, open};

struct Running {
    game: Game,
    last_drawn: Instant,
}

thread_local! {
    /// The page plays one game at a time.
    static RUNNING: RefCell<Option<Running>> = const { RefCell::new(None) };
}

pub struct Runner;

impl Runner {
    pub fn start(config: Config, shared: &Arc<Shared>) -> Self {
        match open(config, shared) {
            Ok(game) => RUNNING.set(Some(Running {
                game,
                last_drawn: Instant::now(),
            })),
            Err(e) => shared.fail(e.to_string()),
        }
        Self
    }

    pub fn send(&self, command: Command) {
        RUNNING.with_borrow_mut(|running| {
            if let Some(running) = running {
                running.game.command(command);
            }
        });
    }
}

impl Drop for Runner {
    fn drop(&mut self) {
        if let Some(mut running) = RUNNING.take() {
            running.game.keep();
        }
    }
}

/// Brings the game up to the present time. Returns how long it has nothing to do after that, or
/// `None` if it waits for a command or has ended.
pub fn step() -> Option<Duration> {
    RUNNING.with_borrow_mut(|place| {
        let running = place.as_mut()?;
        if !running.game.is_paused {
            running.last_drawn = Instant::now();
            if !running.game.step() {
                *place = None;
                return None;
            }
        }
        running.game.sleep(running.last_drawn)
    })
}

/// Mixes the next piece of sound. Returns whether there is any.
pub fn render_sound(frames: &mut [Frame]) -> bool {
    RUNNING.with_borrow(|running| {
        let sound = running.as_ref().and_then(|r| r.game.sound.as_ref());
        sound.inspect(|sound| sound.render(frames)).is_some()
    })
}
