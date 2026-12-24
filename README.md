# NScript-rs

[![Build](https://github.com/NScript-rs/NScript-rs/actions/workflows/apps.yml/badge.svg?branch=main)](https://github.com/NScript-rs/NScript-rs/actions/workflows/apps.yml)
[![Release](https://img.shields.io/github/v/release/NScript-rs/NScript-rs)](https://github.com/NScript-rs/NScript-rs/releases/latest)
[![Web version](https://img.shields.io/website?url=https%3A%2F%2Fnscript-rs.github.io%2Fweb%2F&label=web)](https://nscript-rs.github.io/web/)
[![License](https://img.shields.io/badge/license-GPL--2.0--or--later-blue)](LICENSE)

**English** | [简体中文](README.zh-CN.md)

A new engine, written in Rust, for playing NScripter, ONScripter and Ponscripter games on Windows,
macOS, Linux, Android, iOS and the web.

**Status:** early. Nine real games start and play through their first scenes, but none has been
played to its end yet. Typing text into a game does not work yet, nor do movies other than MPEG-1
and plain MPEG-4 (Simple Profile, in MP4 files).

## Screenshots

<table>
  <tr><th colspan="2">うみねこのなく頃に咲</th></tr>
  <tr>
    <td align="center"><img src="docs/screenshots/umineko-saku-linux.webp" width="400" alt="Title screen"></td>
    <td align="center"><img src="docs/screenshots/umineko-saku-windows.webp" width="400" alt="Three characters and text"></td>
  </tr>
  <tr><th>Linux</th><th>Windows (Wine)</th></tr>
  <tr><th colspan="2">ひぐらしのなく頃に</th></tr>
  <tr>
    <td align="center"><img src="docs/screenshots/higurashi-windows.webp" width="400" alt="Title screen"></td>
    <td align="center"><img src="docs/screenshots/higurashi-web.webp" width="400" alt="Choosing a chapter"></td>
  </tr>
  <tr><th>Windows (Wine)</th><th>Web</th></tr>
  <tr><th colspan="2">うみねこのなく頃に羽</th></tr>
  <tr>
    <td align="center"><img src="docs/screenshots/umineko-hane-linux.webp" width="400" alt="Title screen"></td>
    <td align="center"><img src="docs/screenshots/umineko-hane-web.webp" width="400" alt="A character and text, with the touch controls"></td>
  </tr>
  <tr><th>Linux</th><th>Web (phone size)</th></tr>
  <tr><th colspan="2">Narcissu 2</th></tr>
  <tr>
    <td align="center"><img src="docs/screenshots/narcissu2-linux.webp" width="400" alt="Title screen"></td>
    <td align="center"><img src="docs/screenshots/narcissu2-web.webp" width="400" alt="Rain and text, with the touch controls"></td>
  </tr>
  <tr><th>Linux</th><th>Web (phone size)</th></tr>
</table>

The games belong to their makers and are not part of this repository.

## Play

- **Web:** open the [web version](https://nscript-rs.github.io/web/) in Safari 17, Chrome, Edge or
  Firefox and add your game. It stays in the browser's private storage and is not sent anywhere.
  Safari deletes it after seven days without a visit, unless the page is on the Home Screen.
- **Windows, macOS, Linux:** get the program from the
  [releases](https://github.com/NScript-rs/NScript-rs/releases) and run `nscript <game folder>`, or
  put it into the game's folder and start it there.
- **Android 9+:** install the APK from the releases.
- **iOS 17+:** sign the IPA from the releases with your own Apple ID.

| Key | Action |
| --- | --- |
| Click, Enter, Space | Go on |
| Hold Ctrl | Skip |
| Right click, Escape | Menu |
| A | Turn the pages by itself |
| F10 | Menu bar, in games that have one |
| F11 | Full screen |

Options: `--font <file>` chooses the font for games without a `default.ttf`, `--saves <folder>` another place for saves, and `--no-gpu`
draws without the graphics card. Saves have the format of the original engines, in both directions.

## Build

```sh
cargo run --release -p nscript-player -- <game folder>
```

See [docs/development.md](docs/development.md) for the other platforms, the tests and the layout of
the code.

## Licence

GPL-2.0-or-later. See [LICENSE](LICENSE). Some modules are ported from ONScripter, which has the
same licence. They name their source and keep its copyright notice.
