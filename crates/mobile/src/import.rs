// SPDX-License-Identifier: GPL-2.0-or-later

//! Unpacks a game while the app shows how far it is.

use std::{
    fs::{self, File},
    path::PathBuf,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
    },
};

use serde::Serialize;

use crate::{library, unpack::unpack};

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct State {
    pub done: u64,
    pub total: u64,
    /// The new game.
    pub id: Option<String>,
    pub error: Option<String>,
}

#[derive(Default)]
struct Shared {
    done: AtomicU64,
    total: AtomicU64,
    is_cancelled: AtomicBool,
    result: Mutex<Option<Result<String, String>>>,
}

/// A game that is being unpacked. It goes on if this is dropped, unless it was cancelled.
pub struct Import(Arc<Shared>);

impl Import {
    /// `name` is the name of the archive.
    pub fn start(archive: File, name: &str, games: PathBuf) -> Self {
        let shared = Arc::new(Shared::default());
        let import = Self(Arc::clone(&shared));
        let name = name
            .rsplit_once('.')
            .map_or(name, |(name, _)| name)
            .to_owned();
        let work = move || {
            let result = run(archive, &name, &games, &shared);
            *shared.result.lock().unwrap_or_else(PoisonError::into_inner) = Some(result);
        };
        #[cfg(not(target_family = "wasm"))]
        std::thread::spawn(work);
        // The page has no threads, but the engine is not on the one that shows the page.
        #[cfg(target_family = "wasm")]
        work();
        import
    }

    pub fn cancel(&self) {
        self.0.is_cancelled.store(true, Relaxed);
    }

    pub fn state(&self) -> State {
        let result = self.0.result.lock().unwrap_or_else(PoisonError::into_inner);
        let (id, error) = match result.clone() {
            None => (None, None),
            Some(Ok(id)) => (Some(id), None),
            Some(Err(e)) => (None, Some(e)),
        };
        State {
            done: self.0.done.load(Relaxed),
            total: self.0.total.load(Relaxed),
            id,
            error,
        }
    }
}

fn run(
    archive: File,
    name: &str,
    games: &std::path::Path,
    shared: &Shared,
) -> Result<String, String> {
    let incoming = library::new_incoming(games).map_err(|e| e.to_string())?;
    let result = unpack(archive, &incoming, &mut |done, total| {
        shared.done.store(done, Relaxed);
        shared.total.store(total, Relaxed);
        #[cfg(target_family = "wasm")]
        crate::web::report_progress(done, total);
        !shared.is_cancelled.load(Relaxed)
    });
    let result = result.map_err(|e| e.to_string());
    let result = result.and_then(|()| library::adopt(&incoming, games, name));
    if result.is_err() {
        _ = fs::remove_dir_all(&incoming);
    }
    result
}
