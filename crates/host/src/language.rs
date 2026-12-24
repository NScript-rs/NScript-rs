// SPDX-License-Identifier: GPL-2.0-or-later

//! What the programs say themselves, in English, Simplified Chinese and Japanese.
//!
//! The key is the English text. Errors about single commands of a script stay in English,
//! because they name parts of the language.

use std::sync::atomic::{AtomicU8, Ordering::Relaxed};

static LANGUAGE: AtomicU8 = AtomicU8::new(ENGLISH);

const ENGLISH: u8 = 0;
const CHINESE: u8 = 1;
const JAPANESE: u8 = 2;

/// Chooses the language by its code, such as `ja-JP`. Unknown ones mean English.
pub fn set_language(code: &str) {
    let first = code.split(['-', '_', '.']).next().unwrap_or_default();
    let language = match first.to_ascii_lowercase().as_str() {
        "zh" => CHINESE,
        "ja" => JAPANESE,
        _ => ENGLISH,
    };
    LANGUAGE.store(language, Relaxed);
}

/// The text in the chosen language.
pub fn translate(english: &'static str) -> &'static str {
    look_up(english, LANGUAGE.load(Relaxed))
}

/// The same, with `value` in the place of `{}`.
pub fn translate_with(english: &'static str, value: impl ToString) -> String {
    translate(english).replacen("{}", &value.to_string(), 1)
}

fn look_up(english: &'static str, language: u8) -> &'static str {
    let found = TEXTS.iter().find(|(key, ..)| *key == english);
    match (found, language) {
        (Some((_, chinese, _)), CHINESE) => chinese,
        (Some((.., japanese)), JAPANESE) => japanese,
        _ => english,
    }
}

/// English, Simplified Chinese, Japanese.
const TEXTS: &[(&str, &str, &str)] = &[
    (
        "This game is no longer there.",
        "找不到此游戏。",
        "このゲームは見つかりません。",
    ),
    (
        "This game is closed.",
        "此游戏已关闭。",
        "このゲームは終了しています。",
    ),
    (
        "There is no such import.",
        "找不到此导入任务。",
        "この取り込みは見つかりません。",
    ),
    (
        "Nothing is being received.",
        "没有正在接收的内容。",
        "受信していません。",
    ),
    (
        "Open the page in the app again.",
        "请在应用中重新打开接收画面。",
        "アプリで受信画面を開き直してください。",
    ),
    (
        "Please type the whole address that the app shows.",
        "请输入应用中显示的完整地址。",
        "アプリに表示されたアドレスをすべて入力してください。",
    ),
    (
        "The file has no name.",
        "文件没有名称。",
        "ファイル名がありません。",
    ),
    (
        "Please start again.",
        "请重新开始。",
        "最初からやり直してください。",
    ),
    (
        "Unsafe file name: {}",
        "不安全的文件名：{}",
        "安全でないファイル名です：{}",
    ),
    (
        "The app was closed.",
        "应用已关闭。",
        "アプリが閉じられました。",
    ),
    (
        "The connection broke.",
        "连接已中断。",
        "接続が切れました。",
    ),
    (
        "The engine stopped: {}",
        "引擎已停止：{}",
        "エンジンが停止しました：{}",
    ),
    ("instruments: {}", "音色库：{}", "音源：{}"),
    ("no sound: {}", "没有声音：{}", "音声を出せません：{}"),
    (
        "The picture cannot be shown: {}",
        "无法显示画面：{}",
        "画面を表示できません：{}",
    ),
    (
        "The kept place cannot be read.",
        "无法读取上次的位置。",
        "前回の場所を読み込めません。",
    ),
    (
        "There are no saves of an NScripter game in this file.",
        "此文件中没有 NScripter 游戏的存档。",
        "このファイルに NScripter のセーブデータはありません。",
    ),
    (
        "This file is not a zip, 7z or rar archive.",
        "此文件不是 zip、7z 或 rar 压缩包。",
        "zip・7z・rar の圧縮ファイルではありません。",
    ),
    (
        "There is no NScripter game in it. A game has a script file such as 0.txt or nscript.dat.",
        "其中没有 NScripter 游戏。游戏应包含 0.txt 或 nscript.dat 等脚本文件。",
        "NScripter のゲームが見つかりません。ゲームには 0.txt や nscript.dat などのスクリプトがあります。",
    ),
    (
        "The script cannot be read: {}",
        "无法读取脚本：{}",
        "スクリプトを読めません：{}",
    ),
    (
        "{} is not a font",
        "{} 不是字体文件",
        "{} はフォントではありません",
    ),
    (
        "cannot open the game in {}",
        "无法打开 {} 中的游戏",
        "{} のゲームを開けません",
    ),
    (
        "cannot open a window: {}",
        "无法打开窗口：{}",
        "ウィンドウを開けません：{}",
    ),
    ("cannot draw: {}", "无法绘制画面：{}", "描画できません：{}"),
    (
        "drawing without a graphics card: {}",
        "不使用显卡绘制：{}",
        "グラフィックカードなしで描画します：{}",
    ),
    (
        "the graphics card failed: {}",
        "显卡出错：{}",
        "グラフィックカードのエラー：{}",
    ),
    (
        "Press Enter to close this window.",
        "按 Enter 键关闭此窗口。",
        "Enter キーを押すとウィンドウを閉じます。",
    ),
    (
        USAGE,
        "\
用法：nscript [选项] [游戏文件夹]

不指定文件夹时，运行当前文件夹或本程序所在文件夹中的游戏。

  --fullscreen         全屏启动（用 F11 或 Alt+Enter 切换）
  --no-gpu             不使用显卡绘制
  --mute               不打开音频设备
  --font <文件>        没有 default.ttf 的游戏所用的字体
  --saves <文件夹>     存档位置，默认为游戏文件夹
  --soundfont <文件>   MIDI 音乐的音色库（SF2 格式）",
        "\
使い方：nscript [オプション] [ゲームのフォルダ]

フォルダを省くと、現在のフォルダか、このプログラムと同じフォルダのゲームを開きます。

  --fullscreen             全画面で始める（F11 か Alt+Enter で切り替え）
  --no-gpu                 グラフィックカードを使わずに描画する
  --mute                   音声を出さない
  --font <ファイル>        default.ttf のないゲームで使うフォント
  --saves <フォルダ>       セーブデータの場所（省くとゲームのフォルダ）
  --soundfont <ファイル>   MIDI 音楽の音源（SF2 形式）",
    ),
];

/// How to call the desktop player.
pub const USAGE: &str = "\
Usage: nscript [options] [game directory]

Without a directory it plays the game in the current one, or in the one of this program.

  --fullscreen         start in full screen (F11 or Alt+Enter changes it)
  --no-gpu             draw without the graphics card
  --mute               open no audio device
  --font <file>        font for games that have no default.ttf
  --saves <folder>     where saves go, if not to the game directory
  --soundfont <file>   instruments for MIDI music, in SF2 format";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn translations_keep_the_place_of_the_value() {
        for (english, chinese, japanese) in TEXTS {
            for other in [chinese, japanese] {
                assert_eq!(english.matches("{}").count(), other.matches("{}").count());
            }
        }
        assert_eq!(look_up("Please start again.", CHINESE), "请重新开始。");
        assert_eq!(look_up("not in the table", JAPANESE), "not in the table");
    }
}
