# NScript-rs

A new engine, written in Rust, for running NScripter and ONScripter games. The aim is to
support the features of the original NScripter and of the relevant ONScripter branches,
with each variant handled as a profile over one shared core.

**Status:** early. Pictures, choices, waits and sound work in several real games. Text on
screen, saves and menus do not yet.

## Layout

| Crate | Purpose |
| --- | --- |
| `crates/formats` | Script files, archives and compression. No game logic. |
| `crates/script` | Startup settings, labels, tokens, arguments and the command table. |
| `crates/vm` | Interpreter: variables, control flow and calculation. Everything else goes to the host as events. |
| `crates/engine` | Runs a game without a window: images, effects, waits, buttons and choices. |
| `crates/render` | Software compositor: sprites, layers, blending and transitions. |
| `crates/text` | Fonts, line breaking, ruby and the waits inside text. |
| `crates/audio` | Sound decoding and mixing. |
| `crates/player` | The `nscript` program: a window and an audio device around the engine. |

Every directory under `crates/` joins the workspace automatically.

## Playing a game

```sh
cargo run --release -p nscript-player -- <game folder>
```

Click, Enter or Space goes on, holding Ctrl skips, and F11 changes to full screen. On Linux,
building needs the ALSA headers (`libasound2-dev` on Debian and Ubuntu).

## Working on it

```sh
cargo test --workspace
cargo clippy --workspace --all-targets
cargo fmt --all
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
