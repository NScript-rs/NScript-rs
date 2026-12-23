# NScript-rs

A new engine, written in Rust, for running NScripter and ONScripter games. The aim is to
support the features of the original NScripter and of the relevant ONScripter branches,
with each variant handled as a profile over one shared core.

**Status:** early. Only the file format layer is being built. It cannot run games yet.

## Layout

| Crate | Purpose |
| --- | --- |
| `crates/formats` | Script files, archives and compression. No game logic. |

Planned: `script` (lexer and parser), `profile`, `vm`, `render`, `audio`, `plugins` and the
host applications. Every directory under `crates/` joins the workspace automatically.

## Working on it

```sh
cargo test --workspace
cargo clippy --workspace --all-targets
cargo fmt --all
```

Do not commit game data. Tests that need a real game read its location from an
environment variable and are ignored by default.

## Licence

GPL-2.0-or-later. See [LICENSE](LICENSE). Some modules are ported from ONScripter, which has
the same licence. Those modules name their source and keep its copyright notice.
