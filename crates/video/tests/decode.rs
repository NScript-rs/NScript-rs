// SPDX-License-Identifier: GPL-2.0-or-later

//! `clip.mpg` is 0.48 s of ffmpeg's `testsrc2` at 48x32 and 25 pictures a second, with
//! I, P and B pictures and a 440 Hz tone that starts 10 ms early:
//!
//! ```sh
//! ffmpeg -f lavfi -i testsrc2=size=48x32:rate=25 -f lavfi -i sine=frequency=440:sample_rate=48000 \
//!     -t 0.48 -c:v mpeg1video -g 6 -bf 2 -b:v 200k -c:a mp2 -b:a 64k -ac 1 -packetsize 512 -f mpeg clip.mpg
//! ffmpeg -i clip.mpg -an -c:v copy -f mpeg1video clip.m1v
//! ffmpeg -i clip.mpg -an -vf "select=eq(n\,0)+eq(n\,2)+eq(n\,3)+eq(n\,11)" -fps_mode passthrough \
//!     -f rawvideo -pix_fmt yuv420p clip.yuv
//! ```

use nscript_video::{Frame, Movie, MovieError, Plane};

const CLIP: &[u8] = include_bytes!("data/clip.mpg");
const BARE: &[u8] = include_bytes!("data/clip.m1v");
/// The planes of the pictures in [`KEPT`], as ffmpeg decodes them.
const EXPECTED: &[u8] = include_bytes!("data/clip.yuv");
/// An I, a B, a P and the last picture.
const KEPT: [usize; 4] = [0, 2, 3, 11];
const WIDTH: usize = 48;
const HEIGHT: usize = 32;
const PICTURE_LEN: usize = WIDTH * HEIGHT * 3 / 2;

fn open(data: &[u8]) -> Movie {
    Movie::open(data.to_vec()).expect("opens")
}

fn visible(plane: Plane) -> Vec<u8> {
    plane
        .data
        .chunks(plane.stride)
        .take(plane.height as usize)
        .flat_map(|row| &row[..plane.width as usize])
        .copied()
        .collect()
}

fn planes(frame: &Frame) -> Vec<u8> {
    [frame.y(), frame.cb(), frame.cr()]
        .into_iter()
        .flat_map(visible)
        .collect()
}

fn all_pictures(movie: &mut Movie) -> Vec<(u64, Vec<u8>)> {
    let mut pictures = Vec::new();
    while let Some(frame) = movie.next_frame() {
        pictures.push((frame.time_ms(), planes(&frame)));
        assert!(pictures.len() < 1000, "no end");
    }
    assert!(movie.next_frame().is_none());
    pictures
}

#[test]
fn properties() {
    let movie = open(CLIP);
    assert_eq!((movie.width(), movie.height()), (48, 32));
    assert_eq!(movie.picture_rate(), 25.0);
    assert_eq!(movie.duration_ms(), 480);
    assert_eq!(movie.sound_delay_ms(), -10);
}

#[test]
fn pictures_are_those_of_ffmpeg() {
    for data in [CLIP, BARE] {
        let pictures = all_pictures(&mut open(data));
        let times: Vec<u64> = pictures.iter().map(|p| p.0).collect();
        assert_eq!(times, (0..12).map(|i| i * 40).collect::<Vec<_>>());
        for (&index, expected) in KEPT.iter().zip(EXPECTED.chunks(PICTURE_LEN)) {
            let differences = pictures[index].1.iter().zip(expected);
            let differences: Vec<u8> = differences.map(|(a, b)| a.abs_diff(*b)).collect();
            let sum: u32 = differences.iter().map(|&d| u32::from(d)).sum();
            assert!(
                differences.iter().all(|&d| d <= 3),
                "picture {index}: {:?}",
                differences.iter().max()
            );
            assert!(sum < PICTURE_LEN as u32 / 2, "picture {index}: {sum}");
        }
    }
}

#[test]
fn rewinding_starts_over() {
    let mut movie = open(CLIP);
    let first = all_pictures(&mut movie);
    movie.rewind();
    assert_eq!(all_pictures(&mut movie), first);
    // Also from the middle.
    movie.rewind();
    for _ in 0..5 {
        movie.next_frame();
    }
    movie.rewind();
    assert_eq!(all_pictures(&mut movie), first);
}

#[test]
fn surfaces_are_bt601() {
    let mut movie = open(CLIP);
    while let Some(frame) = movie.next_frame() {
        let surface = frame.to_surface();
        assert_eq!((surface.width(), surface.height()), (48, 32));
        let (y, cb, cr) = (visible(frame.y()), visible(frame.cb()), visible(frame.cr()));
        for (i, &pixel) in surface.pixels().iter().enumerate() {
            let chroma = i / WIDTH / 2 * (WIDTH / 2) + i % WIDTH / 2;
            let luma = 1.164 * (f32::from(y[i]) - 16.0);
            let (u, v) = (f32::from(cb[chroma]) - 128.0, f32::from(cr[chroma]) - 128.0);
            let expected = [
                luma + 1.596 * v,
                luma - 0.392 * u - 0.813 * v,
                luma + 2.017 * u,
            ];
            let [alpha, actual @ ..] = pixel.to_be_bytes();
            assert_eq!(alpha, 255);
            for (actual, expected) in actual.into_iter().zip(expected) {
                let off = f32::from(actual) - expected.clamp(0.0, 255.0);
                assert!(off.abs() <= 3.0, "{actual} {expected}");
            }
        }
    }
}

#[test]
fn sound() {
    let movie = open(CLIP);
    let mut source = movie.sound(48000).expect("has sound").expect("decodes");
    let mut frames = vec![[0.0f32; 2]; 48000];
    let count = source.read(&mut frames);
    // 0.48 s and the padding of whole frames of 1152.
    assert!((23040..26000).contains(&count), "{count}");
    let tone = &frames[2000..22000];
    let loudest = tone.iter().map(|f| f[0].abs()).fold(0.0, f32::max);
    assert!((0.1..0.15).contains(&loudest), "{loudest}");
    let rises = tone.windows(2).filter(|w| w[0][0] < 0.0 && w[1][0] >= 0.0);
    // 440 Hz for 20000 frames at 48 kHz.
    assert!((182..=184).contains(&rises.count()));

    assert!(open(BARE).sound(48000).is_none());
}

#[test]
fn odd_sizes_show_only_the_picture() {
    // The clip decoded as 47x31: the same macroblocks, less of them visible.
    let mut data = BARE.to_vec();
    data[4..7].copy_from_slice(&[0x02, 0xf0, 0x1f]);
    let mut movie = open(&data);
    let frame = movie.next_frame().expect("a picture");
    assert_eq!((frame.y().width, frame.y().height), (47, 31));
    assert_eq!((frame.cb().width, frame.cb().height), (24, 16));
    let surface = frame.to_surface();
    let mut whole = open(BARE);
    let whole = whole.next_frame().expect("a picture").to_surface();
    for y in 0..31 {
        for x in 0..47 {
            assert_eq!(surface.pixel(x, y), whole.pixel(x, y));
        }
    }
}

fn error(data: &[u8]) -> MovieError {
    Movie::open(data.to_vec()).err().expect("an error")
}

#[test]
fn errors() {
    assert_eq!(error(b""), MovieError::Unknown);
    assert_eq!(error(&[0; 100]), MovieError::Unknown);
    assert_eq!(error(b"RIFF....AVI "), MovieError::Unknown);
    // Pack headers of MPEG-2 and of MPEG-1 with nothing after it.
    assert_eq!(error(&[0, 0, 1, 0xba, 0x44, 0, 4, 0]), MovieError::Mpeg2);
    assert_eq!(error(&[0, 0, 1, 0xba, 0x21, 0, 1, 0]), MovieError::NoVideo);
    // A video stream that is followed by an MPEG-2 extension.
    let mut mpeg2 = BARE[..12].to_vec();
    mpeg2.extend([0, 0, 1, 0xb5, 0x14, 0x8a, 0, 1]);
    assert_eq!(error(&mpeg2), MovieError::Mpeg2);
    assert!(matches!(error(&BARE[..6]), MovieError::BadHeader(_)));
    let mut no_size = BARE.to_vec();
    no_size[4..7].fill(0);
    assert!(matches!(error(&no_size), MovieError::BadHeader(_)));
    let mut no_rate = BARE.to_vec();
    no_rate[7] &= 0xf0;
    assert!(matches!(error(&no_rate), MovieError::BadHeader(_)));
}

/// Decodes whatever opens, and checks that it ends.
fn try_damaged(data: Vec<u8>) {
    let most = data.len();
    let Ok(mut movie) = Movie::open(data) else {
        return;
    };
    let small = movie.width() * movie.height() < 100_000;
    let mut count = 0;
    while let Some(frame) = movie.next_frame() {
        if small {
            frame.to_surface();
        }
        count += 1;
        assert!(count <= most, "more pictures than bytes");
        if !small && count > 3 {
            break;
        }
    }
    if let Some(Ok(mut source)) = movie.sound(8000) {
        let mut out = [[0.0; 2]; 512];
        let mut total = 0;
        while source.read(&mut out) == out.len() {
            total += out.len();
            assert!(total < 200_000, "sound without end");
        }
    }
}

#[test]
fn truncated_files() {
    for file in [CLIP, BARE] {
        for len in (0..file.len()).step_by(11).chain(0..64) {
            try_damaged(file[..len].to_vec());
        }
    }
}

struct Random(u64);

impl Random {
    fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % limit as u64) as usize
    }

    fn damage(&mut self, data: &mut Vec<u8>) {
        for _ in 0..=self.below(8) {
            let at = self.below(data.len());
            match self.below(5) {
                0 => data[at] ^= 1 << self.below(8),
                1 => data[at] = self.below(256) as u8,
                2 => {
                    let end = (at + self.below(64)).min(data.len() - 1);
                    data[at..end].fill([0, 0xff][self.below(2)]);
                }
                // A piece of the file at another place, with its start codes.
                3 => {
                    let from = self.below(data.len());
                    let piece = data[from..(from + self.below(200)).min(data.len())].to_vec();
                    data.splice(at..at, piece);
                }
                _ => {
                    let end = (at + self.below(100)).min(data.len() - 1);
                    data.drain(at..end);
                }
            }
        }
    }
}

#[test]
fn damaged_files() {
    let mut random = Random(0x9e37_79b9_7f4a_7c15);
    for file in [CLIP, BARE] {
        for _ in 0..1500 {
            let mut data = file.to_vec();
            random.damage(&mut data);
            try_damaged(data);
        }
    }
}

#[test]
fn a_huge_size_with_little_data() {
    let mut data = BARE.to_vec();
    data[4..7].copy_from_slice(&[0xff, 0xff, 0xff]);
    let mut movie = open(&data);
    assert_eq!((movie.width(), movie.height()), (4095, 4095));
    let frame = movie.next_frame().expect("a picture");
    assert_eq!(frame.to_surface().height(), 4095);
}
