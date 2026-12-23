// SPDX-License-Identifier: GPL-2.0-or-later

//! Times the decoding of a movie: `cargo run --release -p nscript-video --example bench -- <file>`

use std::time::{Duration, Instant};

fn main() {
    let path = std::env::args().nth(1).expect("movie file");
    let data = std::fs::read(path).expect("cannot read");
    let start = Instant::now();
    let mut movie = nscript_video::Movie::open(data).expect("cannot open");
    println!(
        "{}x{} at {:.3}, {} ms, opened in {:?}",
        movie.width(),
        movie.height(),
        movie.picture_rate(),
        movie.duration_ms(),
        start.elapsed()
    );

    let mut decode = Vec::new();
    let mut convert = Vec::new();
    let mut both = Vec::new();
    loop {
        let start = Instant::now();
        let Some(frame) = movie.next_frame() else {
            break;
        };
        let decoded = start.elapsed();
        std::hint::black_box(frame.to_surface());
        let all = start.elapsed();
        decode.push(decoded);
        convert.push(all - decoded);
        both.push(all);
    }
    for (name, times) in [
        ("decode", &mut decode),
        ("convert", &mut convert),
        ("both", &mut both),
    ] {
        times.sort();
        let total: Duration = times.iter().sum();
        println!(
            "{name:8} {} pictures, average {:?}, 99% {:?}, slowest {:?}",
            times.len(),
            total / times.len() as u32,
            times[times.len() * 99 / 100],
            times[times.len() - 1]
        );
    }
}
