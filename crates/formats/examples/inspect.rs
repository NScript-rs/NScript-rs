// SPDX-License-Identifier: GPL-2.0-or-later

//! Reports what a game directory holds and checks that every archived file decodes.
//!
//! `cargo run -p nscript-formats --example inspect -- <game directory> [key EXE]`

use nscript_formats::archive::{ArchiveSet, ArchiveSetOptions};
use nscript_formats::{GameDir, KeyTable, ScriptOptions};
use std::{collections::BTreeMap, env, error::Error, fs, process::ExitCode};

fn main() -> Result<ExitCode, Box<dyn Error>> {
    let mut args = env::args_os().skip(1);
    let Some(root) = args.next() else {
        eprintln!("usage: inspect <game directory> [key EXE]");
        return Ok(ExitCode::from(2));
    };
    let key_table = match args.next() {
        Some(exe) => Some(KeyTable::from_exe(&fs::read(exe)?)?),
        None => None,
    };
    let dir = GameDir::new(root, encoding_rs::SHIFT_JIS);

    match dir.load_script(key_table.as_ref(), &ScriptOptions::default()) {
        Ok(script) => {
            let lines = script.bytes.iter().filter(|&&b| b == b'\n').count();
            let first = script.bytes.split(|&b| b == b'\n').next().unwrap();
            println!("script: {} ({lines} lines)", script.files.join(", "));
            println!("  first line: {}", String::from_utf8_lossy(first));
        }
        Err(e) => println!("script: {e}"),
    }

    let options = ArchiveSetOptions {
        key_table,
        ..Default::default()
    };
    let mut archives = ArchiveSet::open(&dir, &options)?;
    let mut failures = 0;
    for (path, archive) in archives.iter_mut() {
        let mut kinds = BTreeMap::<String, usize>::new();
        println!("{}: {} files", path.display(), archive.entries().len());
        for i in 0..archive.entries().len() {
            let entry = archive.entries()[i].clone();
            *kinds.entry(format!("{:?}", entry.compression)).or_default() += 1;
            if let Err(e) = archive.read(i) {
                failures += 1;
                println!("  FAILED {}: {e}", String::from_utf8_lossy(&entry.name));
            }
        }
        println!("  {kinds:?}");
    }
    println!("{failures} files failed to decode");
    Ok(ExitCode::from(u8::from(failures > 0)))
}
