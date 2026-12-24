# NScript-rs

A new engine, written in Rust, for running NScripter and ONScripter games. The aim is to
support the features of the original NScripter and of the relevant ONScripter branches,
with each variant handled as a profile over one shared core.

**Status:** early. Nine real games start and play through their first scenes, with
pictures, text, choices, effects, movies, sound commands, saves and the right-click menu. No
game has been played to its end yet. Movies other than MPEG-1 and plain MPEG-4 (Simple
Profile, in MP4 files) and typing text into a game do not work yet.

## Layout

| Crate | Purpose |
| --- | --- |
| `crates/formats` | Script files, archives and compression. No game logic. |
| `crates/script` | Startup settings, labels, tokens, arguments and the command table. |
| `crates/vm` | Interpreter: variables, control flow and calculation. Everything else goes to the host as events. |
| `crates/engine` | Runs a game without a window: images, text, effects, waits, buttons and choices. |
| `crates/lua` | The Lua interpreter of NScripter 3, in a thread of its own where there are threads. |
| `crates/render` | Software compositor: sprites, layers, blending and transitions. |
| `crates/gpu` | The same drawing on a graphics card with wgpu, and window output. |
| `crates/text` | Fonts, line breaking, ruby and the waits inside text. |
| `crates/audio` | Sound decoding and mixing. |
| `crates/video` | MPEG-1 movies, and MPEG-4 Simple Profile in MP4 files. |
| `crates/saves` | Reads and writes the save files of the original engines. |
| `crates/host` | Sound output and picture placement, shared by the player and the phone apps. |
| `crates/player` | The `nscript` program: a window and an audio device around the engine. |
| `crates/mobile` | What the phone apps and the web page share: the games on the phone, copying, touch and playing. |
| `apps/web` | The web page, in plain JavaScript. |
| `apps/android` | The Android app, in Kotlin with Jetpack Compose. |
| `apps/ios` | The iPhone and iPad app, in Swift with SwiftUI. |
| `apps/demo` | A short game of our own, for trying the apps. |

Every directory under `crates/` joins the workspace automatically.

## Playing a game

```sh
cargo run --release -p nscript-player -- <game folder>
```

Click, Enter or Space goes on, holding Ctrl skips, a right click or Escape opens the menu, A
turns the pages by itself, F10 opens the menu bar of games that have one (`insertmenu`), and F11
changes to full screen. On Linux, building needs the ALSA headers (`libasound2-dev` on Debian and Ubuntu). Lua is built from its
C source, so a C compiler is needed as well.

The window uses the graphics card if there is one. `--no-gpu` turns that off.

Games without a `default.ttf` in their folder use a Japanese or Chinese font of the computer.
`--font <file>` chooses another one.

Saves have the format of the original engines, so NScripter 3 and ONScripter can load them and
their saves can be loaded here. They go to the game folder unless `--saves <folder>` says
otherwise.

Without a folder, the program plays the game in the current folder or in its own. Its messages
are in English, Simplified Chinese or Japanese, as the system is.

The [releases](https://github.com/NScript-rs/NScript-rs/releases) have programs for Windows, macOS
and Linux.

## On a phone

The apps need Android 9 or iOS 17 and speak the same three languages. The [releases](https://github.com/NScript-rs/NScript-rs/releases)
have an APK for Android and an unsigned IPA for iPhones, which you sign with your own Apple ID.
To build them yourself:

```sh
scripts/phone-files.sh                                  # fonts and instruments
ANDROID_NDK_ROOT=<ndk folder> scripts/android-engine.sh # then open apps/android in Android Studio
scripts/ios-engine.sh                                   # on a Mac, then: cd apps/ios && xcodegen
```

GitHub builds both after each push. The workflow *Apps*, started by hand with a version such as
`v0.1.0`, also makes a draft of a release.

## In a browser

The [web version](https://nscript-rs.github.io/NScript-rs/) plays your own games in Safari 17, Chrome, Edge or Firefox, on phones and computers.
The games are copied into the browser's private storage and are not sent anywhere. To build it:

```sh
rustup target add wasm32-wasip1   # and unpack wasi-sdk 25 to /opt/wasi-sdk
scripts/web.sh                    # writes target/web
python3 -m http.server -d target/web
```

Any web server for plain files can offer that folder. Browsers only keep games for pages with an
`https` address or on `localhost`. The engine runs in a worker as one WebAssembly module without
threads, so the server needs no special headers. `apps/web/js/files.js` explains how games of
several gigabytes are kept.

Safari deletes the data of pages that were not opened for seven days, unless they are on the
Home Screen. Saves can be written to a file from the page of each game.

## Lua

Games can bring a `system.lua`, as with `nslua.dll` of NScripter 3. It can use the `NS…`
functions of NScripter and the plain parts of Lua 5.1. A game's Lua cannot start programs or
load DLLs and compiled Lua, and it reads and writes files only through the engine.

## Working on it

```sh
cargo test --workspace
cargo clippy --workspace --all-targets
cargo fmt --all
```

The tests of `crates/gpu` compare the graphics card with the software compositor. They are
skipped where there is no driver; `mesa-vulkan-drivers` has one that needs no card. To time
both on your computer:

```sh
cargo run --release -p nscript-gpu --example speed
```

Do not commit game data. Tests that need a real game read its location from an
environment variable and are ignored by default.

To see what a game folder holds and check that every archived file decodes:

```sh
cargo run -p nscript-formats --example inspect -- <game folder> [game.exe]
```

The EXE is only needed for games that ship `nscript.___` or `arc.___`.

## Licence

GPL-2.0-or-later. See [LICENSE](LICENSE). Some modules are ported from ONScripter, which has
the same licence. Those modules name their source and keep its copyright notice.
