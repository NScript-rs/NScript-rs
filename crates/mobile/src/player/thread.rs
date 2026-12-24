// SPDX-License-Identifier: GPL-2.0-or-later

//! Runs a game on a thread of its own.

use std::{
    error::Error,
    panic::{self, AssertUnwindSafe},
    sync::{
        Arc,
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
    },
    thread::{self, JoinHandle},
    time::Instant,
};

use nscript_host::translate_with;

use super::{Command, Config, FRAME, Shared, open};

pub struct Runner {
    /// Always there until the drop.
    commands: Option<Sender<Command>>,
    thread: Option<JoinHandle<()>>,
}

impl Runner {
    pub fn start(config: Config, shared: &Arc<Shared>) -> Self {
        let (commands, received) = mpsc::channel();
        let for_thread = Arc::clone(shared);
        let thread = thread::Builder::new().name("game".into()).spawn(move || {
            let play = AssertUnwindSafe(|| play(config, &received, &for_thread));
            match panic::catch_unwind(play) {
                Ok(Ok(())) => {}
                Ok(Err(e)) => for_thread.fail(e.to_string()),
                Err(panic) => {
                    let text = panic.downcast_ref::<String>().cloned();
                    let text = text.or_else(|| panic.downcast_ref::<&str>().map(|s| (*s).into()));
                    for_thread.fail(translate_with(
                        "The engine stopped: {}",
                        text.unwrap_or_default(),
                    ));
                }
            }
            // Commands with an answer do not wait for ever: their senders are dropped here.
            drop(received);
        });
        Self {
            commands: Some(commands),
            thread: thread.inspect_err(|e| shared.fail(e.to_string())).ok(),
        }
    }

    pub fn send(&self, command: Command) {
        if let Some(commands) = &self.commands {
            _ = commands.send(command);
        }
    }
}

impl Drop for Runner {
    fn drop(&mut self) {
        self.commands = None;
        if let Some(thread) = self.thread.take() {
            _ = thread.join();
        }
    }
}

fn play(
    config: Config,
    commands: &Receiver<Command>,
    shared: &Arc<Shared>,
) -> Result<(), Box<dyn Error>> {
    let mut game = open(config, shared)?;
    let mut last_drawn = Instant::now();
    loop {
        // Everything that has come, and then what comes until the game has something to do.
        let first = match game.sleep(last_drawn) {
            None => commands.recv().map_err(|_| RecvTimeoutError::Disconnected),
            Some(time) => commands.recv_timeout(time),
        };
        match first {
            Ok(command) => {
                game.command(command);
                while let Ok(command) = commands.try_recv() {
                    game.command(command);
                }
                // Touches come often, but a picture needs its time.
                if last_drawn.elapsed() < FRAME && !game.is_paused {
                    continue;
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        if game.is_paused {
            continue;
        }
        last_drawn = Instant::now();
        if !game.step() {
            return Ok(());
        }
    }
    game.keep();
    Ok(())
}
