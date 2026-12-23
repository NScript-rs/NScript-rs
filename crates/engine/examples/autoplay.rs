// SPDX-License-Identifier: GPL-2.0-or-later

//! Plays a game by itself, without a window, and saves pictures of it.
//!
//! `cargo run -p nscript-engine --example autoplay -- <game directory> <output directory> [choices]`
//!
//! `choices` is a list of numbers with commas between them. Each choice or set of buttons takes
//! the next one, counted from 1, and the first when the list is used up. A picture is saved
//! when the screen has changed at a choice, or has changed much at another wait. It stops
//! after 20,000 waits.

use std::{env, error::Error, fs::File, io::BufWriter, path::Path};

use image::{ExtendedColorType, ImageEncoder, codecs::png::PngEncoder};
use nscript_engine::{Engine, Input, Waiting};
use nscript_formats::{GameDir, GameFiles, ScriptOptions, archive::ArchiveSetOptions};
use nscript_render::Surface;
use nscript_script::{Dialect, Encoding};
use nscript_vm::Vm;

const MAX_WAITS: usize = 20_000;

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = env::args().skip(1).collect();
    let [root, out, rest @ ..] = args.as_slice() else {
        return Err("usage: autoplay <game directory> <output directory> [choices]".into());
    };
    let choices = rest
        .first()
        .map_or("", String::as_str)
        .split(',')
        .filter(|c| !c.is_empty());
    let choices: Vec<usize> = choices.map(str::parse).collect::<Result<_, _>>()?;
    let mut choices = choices.into_iter();

    let dir = GameDir::new(root, encoding_rs::SHIFT_JIS);
    let options = ScriptOptions {
        prefer_utf8: true,
        ..Default::default()
    };
    let script = dir.load_script(None, &options)?;
    let encoding = if script.declared_utf8 {
        Encoding::Utf8
    } else {
        Encoding::ShiftJis
    };
    let dialect = Dialect::detect(&script.bytes, encoding);
    let vm = Vm::new(script.bytes, dialect, 1)?;
    let files = GameFiles::open(dir, &ArchiveSetOptions::default())?;
    let mut engine = Engine::new(vm, Box::new(files));

    let mut now = 0;
    let mut pictures = 0;
    let mut shown: Option<Surface> = None;
    for _ in 0..MAX_WAITS {
        if let Err(e) = engine.update(now) {
            println!("line {}: {e}", engine.vm().line());
            continue;
        }
        for request in engine.take_requests() {
            println!("line {}: {request:?}", engine.vm().line());
        }
        let waiting = engine.waiting();
        let is_choice = matches!(waiting, Waiting::Button(_));
        if waiting != Waiting::Time {
            let screen = engine.screen();
            let least = if is_choice {
                1
            } else {
                screen.pixels().len() / 10
            };
            if shown
                .as_ref()
                .is_none_or(|old| changed_pixels(old, screen) >= least)
            {
                pictures += 1;
                let line = engine.vm().line();
                let path = Path::new(out).join(format!("{pictures:04}-line{line}.png"));
                save(screen, &path)?;
                shown = Some(screen.clone());
            }
        }
        match waiting {
            Waiting::Ended => {
                println!("ended");
                break;
            }
            Waiting::Time => {
                now = engine.next_change().unwrap_or(now).max(now + 16);
            }
            Waiting::Click => engine.input(Input::Click),
            Waiting::Button(buttons) => {
                let mut buttons = buttons;
                buttons.sort_by_key(|(number, _)| *number);
                let choice = choices.next().unwrap_or(1).max(1) - 1;
                let (number, area) = match buttons.get(choice) {
                    Some((number, area)) => (*number, Some(*area)),
                    None => (0, None),
                };
                println!(
                    "line {}: chose {number} of {}",
                    engine.vm().line(),
                    buttons.len()
                );
                let (x, y) = area.map_or((-1, -1), |a| (a.x + a.w / 2, a.y + a.h / 2));
                engine.input(Input::Move { x, y });
                engine.input(Input::Click);
            }
            _ => break,
        }
    }
    let ignored: Vec<_> = engine
        .ignored_commands()
        .map(String::from_utf8_lossy)
        .collect();
    println!(
        "{pictures} pictures, {} seconds of play, not carried out: {ignored:?}",
        now / 1000
    );
    Ok(())
}

fn changed_pixels(a: &Surface, b: &Surface) -> usize {
    a.pixels()
        .iter()
        .zip(b.pixels())
        .filter(|(a, b)| a != b)
        .count()
}

fn save(screen: &Surface, path: &Path) -> Result<(), Box<dyn Error>> {
    let rgb: Vec<u8> = screen
        .pixels()
        .iter()
        .flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8])
        .collect();
    let file = BufWriter::new(File::create(path)?);
    let encoder = PngEncoder::new(file);
    encoder.write_image(
        &rgb,
        screen.width(),
        screen.height(),
        ExtendedColorType::Rgb8,
    )?;
    Ok(())
}
