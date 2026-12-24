// SPDX-License-Identifier: GPL-2.0-or-later

//! The requests of the apps, as JSON.
//!
//! A request is an object with the name of the call in `call` and its arguments beside it. The
//! answer is `{"ok": ...}` or `{"error": "..."}`.

use std::{
    collections::HashMap,
    fs::File,
    path::PathBuf,
    sync::{
        Arc, LazyLock, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicU64, Ordering::Relaxed},
    },
    time::Duration,
};

use nscript_script::Encoding;
use serde::Deserialize;
use serde_json::{Value, json};

#[cfg(not(target_family = "wasm"))]
use crate::receiver::Receiver;
use crate::{
    import::Import,
    library::{self, Places},
    player::{Command, Config, Player},
    saves,
};
use nscript_host::translate;

/// The longest that a call for a state waits for news.
const MAX_WAIT_MS: u64 = 10_000;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Folders {
    /// Where the games are.
    games: PathBuf,
    /// Where the app keeps what it knows about them.
    data: PathBuf,
}

#[derive(Deserialize)]
#[serde(
    tag = "call",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
enum Request {
    /// Chooses the language of messages by its code.
    Language {
        code: String,
    },
    /// All games.
    Library {
        folders: Folders,
    },
    /// Deletes what is left of copies that did not end. Only when the app starts.
    Tidy {
        folders: Folders,
    },
    RemoveGame {
        folders: Folders,
        id: String,
    },

    Saves {
        folders: Folders,
        id: String,
    },
    DeleteSave {
        folders: Folders,
        id: String,
        number: u32,
    },
    /// Writes all saves into a zip archive at `path`.
    ExportSaves {
        folders: Folders,
        id: String,
        path: PathBuf,
    },
    /// Takes saves from a file. `name` is its name.
    ImportSaves {
        folders: Folders,
        id: String,
        path: PathBuf,
        name: String,
    },

    /// Unpacks an archive at `path`. `name` is its name. The answer is a number for the
    /// following calls.
    StartImport {
        folders: Folders,
        path: PathBuf,
        name: String,
    },
    ImportState {
        import: u64,
    },
    /// Forgets an import, and stops it if it is not at its end.
    EndImport {
        import: u64,
    },
    /// A new empty folder for the app to copy a game into.
    NewFolder {
        folders: Folders,
    },
    /// Makes a game of a folder that the app has filled.
    Adopt {
        folders: Folders,
        path: PathBuf,
        name: String,
    },

    /// Takes games from a browser in the network.
    #[cfg(not(target_family = "wasm"))]
    StartReceiver {
        folders: Folders,
    },
    #[cfg(not(target_family = "wasm"))]
    ReceiverState,
    #[cfg(not(target_family = "wasm"))]
    StopReceiver,

    /// Starts a game. The answer is a number for the following calls.
    Open {
        folders: Folders,
        id: String,
        japanese_font: Option<PathBuf>,
        chinese_font: Option<PathBuf>,
        soundfont: Option<PathBuf>,
        /// `Shift-JIS`, `GBK` or `UTF-8`, or nothing to find it out.
        encoding: Option<String>,
        #[serde(default = "yes")]
        smooth: bool,
        skips_new_text: Option<bool>,
        #[serde(default)]
        resumes: bool,
    },
    /// Waits until the state is newer than `revision`, but at most `wait` milliseconds.
    State {
        game: u64,
        #[serde(default)]
        revision: u64,
        #[serde(default)]
        wait: u64,
    },
    /// The pages before the present one.
    Pages {
        game: u64,
    },
    Log {
        game: u64,
    },
    Automatic {
        game: u64,
        on: bool,
    },
    Skip {
        game: u64,
        on: bool,
    },
    Menu {
        game: u64,
    },
    HideText {
        game: u64,
    },
    Next {
        game: u64,
    },
    Smooth {
        game: u64,
        on: bool,
    },
    ClearMessage {
        game: u64,
    },
    /// The app goes to the background. Returns when everything is saved.
    Pause {
        game: u64,
    },
    Resume {
        game: u64,
    },
    /// Saves the place in the game and ends it.
    Close {
        game: u64,
    },
}

fn yes() -> bool {
    true
}

/// Things that the apps know by a number.
struct Registry<T>(LazyLock<Mutex<HashMap<u64, Arc<T>>>>);

impl<T> Registry<T> {
    const fn new() -> Self {
        Self(LazyLock::new(Mutex::default))
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<u64, Arc<T>>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn add(&self, thing: T) -> u64 {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let number = NEXT.fetch_add(1, Relaxed);
        self.lock().insert(number, Arc::new(thing));
        number
    }

    fn get(&self, number: u64) -> Option<Arc<T>> {
        self.lock().get(&number).cloned()
    }

    fn remove(&self, number: u64) -> Option<Arc<T>> {
        self.lock().remove(&number)
    }
}

static PLAYERS: Registry<Player> = Registry::new();
static IMPORTS: Registry<Import> = Registry::new();
#[cfg(not(target_family = "wasm"))]
static RECEIVER: Mutex<Option<Receiver>> = Mutex::new(None);

/// A game that was opened.
pub fn player(game: u64) -> Option<Arc<Player>> {
    PLAYERS.get(game)
}

/// Carries out a request of an app.
pub fn call(request: &str) -> String {
    let result = serde_json::from_str(request).map_err(|e| format!("bad request: {e}"));
    let answer = match result.and_then(carry_out) {
        Ok(answer) => json!({ "ok": answer }),
        Err(e) => json!({ "error": e }),
    };
    answer.to_string()
}

fn text(e: impl ToString) -> String {
    e.to_string()
}

fn value(value: impl serde::Serialize) -> Result<Value, String> {
    serde_json::to_value(value).map_err(text)
}

impl Folders {
    fn places(&self, id: &str) -> Result<Places, String> {
        let places = Places::new(&self.games, &self.data, id);
        let places = places.filter(|places| places.game.is_dir());
        places.ok_or_else(|| translate("This game is no longer there.").into())
    }
}

#[cfg(not(target_family = "wasm"))]
fn receiver() -> MutexGuard<'static, Option<Receiver>> {
    RECEIVER.lock().unwrap_or_else(PoisonError::into_inner)
}

fn command(game: u64, command: Command) -> Result<Value, String> {
    player(game)
        .ok_or_else(|| translate("This game is closed."))?
        .send(command);
    Ok(Value::Null)
}

fn carry_out(request: Request) -> Result<Value, String> {
    match request {
        Request::Language { code } => {
            nscript_host::set_language(&code);
            Ok(Value::Null)
        }
        Request::Library { folders } => {
            value(library::games(&folders.games, &folders.data).map_err(text)?)
        }
        Request::Tidy { folders } => {
            library::remove_unfinished(&folders.games);
            Ok(Value::Null)
        }
        Request::RemoveGame { folders, id } => {
            value(library::remove(&folders.places(&id)?).map_err(text)?)
        }
        Request::Saves { folders, id } => value(saves::slots(&folders.places(&id)?.game)),
        Request::DeleteSave {
            folders,
            id,
            number,
        } => value(saves::delete(&folders.places(&id)?.game, number).map_err(text)?),
        Request::ExportSaves { folders, id, path } => {
            value(saves::export(&folders.places(&id)?.game, &path).map_err(text)?)
        }
        Request::ImportSaves {
            folders,
            id,
            path,
            name,
        } => {
            let file = File::open(path).map_err(text)?;
            value(saves::import(file, &name, &folders.places(&id)?.game).map_err(text)?)
        }
        Request::StartImport {
            folders,
            path,
            name,
        } => {
            let file = File::open(path).map_err(text)?;
            Ok(start_import(file, &name, folders.games).into())
        }
        Request::ImportState { import } => value(
            IMPORTS
                .get(import)
                .ok_or_else(|| translate("There is no such import."))?
                .state(),
        ),
        Request::EndImport { import } => {
            if let Some(import) = IMPORTS.remove(import) {
                import.cancel();
            }
            Ok(Value::Null)
        }
        Request::NewFolder { folders } => {
            value(library::new_incoming(&folders.games).map_err(text)?)
        }
        Request::Adopt {
            folders,
            path,
            name,
        } => value(library::adopt(&path, &folders.games, &name)?),
        #[cfg(not(target_family = "wasm"))]
        Request::StartReceiver { folders } => {
            let mut receiver = receiver();
            // The old one lets go of its port first.
            *receiver = None;
            let started = receiver.insert(Receiver::start(folders.games).map_err(text)?);
            value(started.state())
        }
        #[cfg(not(target_family = "wasm"))]
        Request::ReceiverState => value(
            receiver()
                .as_ref()
                .ok_or_else(|| translate("Nothing is being received."))?
                .state(),
        ),
        #[cfg(not(target_family = "wasm"))]
        Request::StopReceiver => {
            *receiver() = None;
            Ok(Value::Null)
        }
        Request::Open {
            folders,
            id,
            japanese_font,
            chinese_font,
            soundfont,
            encoding,
            smooth,
            skips_new_text,
            resumes,
        } => {
            let encoding = match encoding.as_deref() {
                None => None,
                Some("Shift-JIS") => Some(Encoding::ShiftJis),
                Some("GBK") => Some(Encoding::Gbk),
                Some("UTF-8") => Some(Encoding::Utf8),
                Some(other) => return Err(format!("unknown encoding {other}")),
            };
            let player = Player::start(Config {
                places: folders.places(&id)?,
                fonts: [japanese_font, chinese_font],
                soundfont,
                encoding,
                smooth,
                skips_new_text,
                resumes,
            });
            Ok(PLAYERS.add(player).into())
        }
        Request::State {
            game,
            revision,
            wait,
        } => {
            let player = player(game).ok_or_else(|| translate("This game is closed."))?;
            value(player.state(revision, Duration::from_millis(wait.min(MAX_WAIT_MS))))
        }
        Request::Pages { game } => value(
            player(game)
                .ok_or_else(|| translate("This game is closed."))?
                .pages(),
        ),
        Request::Log { game } => value(
            player(game)
                .ok_or_else(|| translate("This game is closed."))?
                .log(),
        ),
        Request::Automatic { game, on } => command(game, Command::Automatic(on)),
        Request::Skip { game, on } => command(game, Command::Skip(on)),
        Request::Menu { game } => command(game, Command::Menu),
        Request::HideText { game } => command(game, Command::HideText),
        Request::Next { game } => command(game, Command::Next),
        Request::Smooth { game, on } => command(game, Command::Smooth(on)),
        Request::ClearMessage { game } => command(game, Command::ClearMessage),
        Request::Pause { game } => {
            let player = player(game).ok_or_else(|| translate("This game is closed."))?;
            player.send_and_wait(Command::Pause);
            Ok(Value::Null)
        }
        Request::Resume { game } => command(game, Command::Resume),
        Request::Close { game } => {
            if let Some(player) = PLAYERS.remove(game) {
                // Another call can still hold the player, and then its end closes the game.
                player.send_and_wait(Command::Pause);
            }
            Ok(Value::Null)
        }
    }
}

/// Unpacks an archive. Returns the number for the calls about it.
pub fn start_import(archive: File, name: &str, games: PathBuf) -> u64 {
    IMPORTS.add(Import::start(archive, name, games))
}

#[cfg(test)]
mod tests {
    use std::{fs, path::Path};

    use super::*;
    use crate::library::tests::temporary;

    fn ok(request: Value) -> Value {
        let answer: Value = serde_json::from_str(&call(&request.to_string())).unwrap();
        assert!(answer.get("error").is_none(), "{answer}");
        answer["ok"].clone()
    }

    /// Any font of the computer, or `None`, and then the test cannot run.
    fn font() -> Option<PathBuf> {
        let folders = ["/usr/share/fonts/truetype", "/usr/share/fonts/opentype"];
        let families = folders
            .iter()
            .filter_map(|folder| fs::read_dir(folder).ok());
        let families = families.flatten().flatten();
        let files = families.filter_map(|family| fs::read_dir(family.path()).ok());
        let mut files = files.flatten().flatten().map(|file| file.path());
        files.find(|file| file.extension().is_some_and(|e| e == "ttf"))
    }

    fn state(game: &Value, is_wanted: impl Fn(&Value) -> bool) -> Value {
        let mut revision = Value::from(0);
        for _ in 0..50 {
            let request = json!({"call": "state", "game": game, "revision": revision, "wait": 200});
            let state = ok(request);
            if is_wanted(&state) {
                return state;
            }
            revision = state["revision"].clone();
        }
        panic!("{}", ok(json!({"call": "state", "game": game})));
    }

    #[test]
    fn play_pause_and_go_on() {
        let Some(font) = font() else {
            eprintln!("skipped: no font");
            return;
        };
        let root = temporary("play");
        let folders = json!({"games": root.join("games"), "data": root.join("data")});
        let path = ok(json!({"call": "newFolder", "folders": folders}));
        let script = "*define\ncaption \"Test\"\ngame\n*start\nあ\\\nい\\\nう\\\nえ\\\nend\n";
        fs::write(Path::new(path.as_str().unwrap()).join("0.utf"), script).unwrap();
        let id = ok(json!({"call": "adopt", "folders": folders, "path": path, "name": "x"}));
        assert_eq!(id, "Test");

        let mut open = json!({
            "call": "open", "folders": folders, "id": id, "japaneseFont": font,
        });
        let game = ok(open.clone());
        let page =
            |text: &'static str| move |s: &Value| s["page"] == text && s["waitsFor"] == "click";
        state(&game, page("あ"));
        ok(json!({"call": "next", "game": game}));
        state(&game, page("い"));
        ok(json!({"call": "next", "game": game}));
        let seen = state(&game, page("う"));
        assert_eq!(
            (&seen["stage"], &seen["width"]),
            (&json!("playing"), &json!(640))
        );
        assert_eq!(
            ok(json!({"call": "pages", "game": game})),
            json!(["あ", "い"])
        );
        ok(json!({"call": "close", "game": game}));
        assert!(call(&json!({"call": "pages", "game": game}).to_string()).contains("error"));

        let library = ok(json!({"call": "library", "folders": folders}));
        assert!(library[0]["continuedAt"].is_number(), "{library}");
        assert!(library[0]["lastPicture"].is_string());

        open["resumes"] = true.into();
        let game = ok(open);
        state(&game, page("う"));
        ok(json!({"call": "next", "game": game}));
        state(&game, page("え"));
        ok(json!({"call": "next", "game": game}));
        state(&game, |s| s["stage"] == "ended");
        // These must not wait for a game that is over.
        ok(json!({"call": "pause", "game": game}));
        ok(json!({"call": "close", "game": game}));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn mistakes() {
        for request in ["", "{}", r#"{"call":"next","game":77}"#] {
            assert!(call(request).starts_with(r#"{"error""#));
        }
    }
}
