// SPDX-License-Identifier: GPL-2.0-or-later

//! Does with the archive of a real game what a player does with a phone: adds it, reads some
//! pages, closes it and goes on. Prints the pages.
//!
//! `cargo run --release -p nscript-mobile --example session -- <archive> <empty folder> <font> [pages] [taps]`
//!
//! Taps are places in game pixels, such as `320,240 100,50`, for the first times that the
//! game waits for a button.

use std::{env, time::Instant};

use nscript_mobile::{call, nscript_touch};
use serde_json::{Value, json};

fn ask(request: Value) -> Value {
    let answer: Value = serde_json::from_str(&call(&request.to_string())).expect("JSON");
    match answer.get("error") {
        Some(e) => panic!("{}: {e}", request["call"]),
        None => answer["ok"].clone(),
    }
}

/// Reads until so many pages have ended. Returns the page that is then there.
fn read(game: &Value, pages: u64, taps: &[(f32, f32)]) -> Value {
    let mut taps = taps.iter();
    let start = Instant::now();
    let mut state = json!({ "revision": 0 });
    while start.elapsed().as_secs() < 60 {
        let revision = &state["revision"];
        state = ask(json!({"call": "state", "game": game, "revision": revision, "wait": 300}));
        if state["stage"] == "ended" || state["stage"] == "failed" {
            break;
        }
        if state["waitsFor"] == "time" {
            continue;
        }
        if state["finishedPages"].as_u64() >= Some(pages) && state["page"] != "" {
            break;
        }
        if state["waitsFor"] == "button"
            && let (Some(&(x, y)), Some(game)) = (taps.next(), game.as_u64())
        {
            // The buttons can still be on their way in.
            std::thread::sleep(std::time::Duration::from_millis(500));
            nscript_touch(game, 0, 0, x, y);
            nscript_touch(game, 2, 0, x, y);
            continue;
        }
        ask(json!({"call": "next", "game": game}));
    }
    state
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let [archive, folder, font, rest @ ..] = args.as_slice() else {
        panic!("wrong arguments");
    };
    let pages = rest
        .first()
        .map_or(5, |pages| pages.parse().expect("a number"));
    let taps = rest.get(1).map_or("", |taps| taps);
    let taps = taps
        .split_whitespace()
        .filter_map(|tap| tap.split_once(','));
    let number = |text: &str| text.parse().expect("a number");
    let taps: Vec<_> = taps.map(|(x, y)| (number(x), number(y))).collect();
    let folders = json!({"games": format!("{folder}/games"), "data": format!("{folder}/data")});
    let start = Instant::now();
    let mut library = ask(json!({"call": "library", "folders": folders}));
    if library == json!([]) {
        let import = ask(json!({
            "call": "startImport", "folders": folders, "path": archive, "name": "archive.zip",
        }));
        loop {
            let state = ask(json!({"call": "importState", "import": import}));
            if state["id"].is_string() || state["error"].is_string() {
                println!("{state} after {:?}", start.elapsed());
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
        library = ask(json!({"call": "library", "folders": folders}));
    }
    println!("{library:#}");
    let mut open = json!({
        "call": "open", "folders": folders, "id": library[0]["id"], "japaneseFont": font,
        "chineseFont": font,
    });
    // Without pages to read, it only goes on.
    let first = (pages > 0).then_some(false);
    for resumes in first.into_iter().chain([true]) {
        open["resumes"] = resumes.into();
        let start = Instant::now();
        let game = ask(open.clone());
        let state = match resumes {
            true => read(&game, 0, &[]),
            false => read(&game, pages, &taps),
        };
        println!("resumes: {resumes}, {:?}\n{state:#}", start.elapsed());
        println!("{:#}", ask(json!({"call": "pages", "game": game})));
        println!("{:#}", ask(json!({"call": "log", "game": game})));
        ask(json!({"call": "close", "game": game}));
    }
}
