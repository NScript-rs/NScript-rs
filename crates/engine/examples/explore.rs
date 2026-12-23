// SPDX-License-Identifier: GPL-2.0-or-later

//! Plays as much of a game as it can by itself, fast, to find script errors.
//!
//! `cargo run --release -p nscript-engine --example explore -- <game directory> <output directory> <font file> [seconds] [buttons] [seed]`
//!
//! It holds down the skip key. Every other start tries the buttons and choices that led to new
//! text before. The starts between keep to a character of their own, which likes some answers
//! and not others: many routes open only to one who answers alike all the time.
//! When the game ends, or nothing new comes for long, it starts again with the saves and the
//! global variables of the last time. It stops after the given time, 10 minutes if left out,
//! or when several starts in a row show nothing new. It saves a picture at every 200th new
//! text and prints each error once. `buttons` are the numbers of the buttons that lead past the
//! title, with commas between them. Another
//! `seed`, a number, makes other choices. `seen.txt` lists the byte positions of the text that was
//! shown.

use std::{
    cell::RefCell,
    collections::{BTreeMap, HashMap, HashSet, VecDeque},
    env,
    error::Error,
    fs::{self, File},
    hash::{DefaultHasher, Hash, Hasher},
    io::{self, BufWriter},
    path::Path,
    rc::Rc,
    time::{Duration, Instant},
};

use image::{ExtendedColorType, ImageEncoder, codecs::png::PngEncoder};
use nscript_engine::{Engine, Input, MemoryStorage, Request, SaveTime, Storage, Waiting};
use nscript_render::Surface;
use nscript_text::Font;

/// Clicks without new text after which the game starts again.
const MAX_IDLE: usize = 12000;
/// Starts without new text after which there is nothing left to find.
const MAX_STARTS: usize = 30;
/// New texts for each picture.
const PICTURE_EVERY: usize = 200;

/// The file with the global variables. One in the output directory is used and then updated, so
/// that another run can go on from there.
const GLOBALS: &str = "gloval.sav";

const THE_END: &str = "the end";

/// Files that outlive the engine.
#[derive(Clone, Default)]
struct Shared(Rc<RefCell<MemoryStorage>>);

impl Storage for Shared {
    fn read(&mut self, name: &[u8]) -> Option<Vec<u8>> {
        self.0.borrow_mut().read(name)
    }
    fn write(&mut self, name: &[u8], data: &[u8]) -> io::Result<()> {
        // Loading a game would only lead back to old text.
        if name.to_ascii_lowercase().starts_with(b"save") {
            return Ok(());
        }
        self.0.borrow_mut().write(name, data)
    }
    fn saved_at(&mut self, name: &[u8]) -> Option<SaveTime> {
        self.0.borrow_mut().saved_at(name)
    }
}

/// How often a button was pressed and how much new text came after it, where older finds count
/// less.
#[derive(Default)]
struct Record {
    presses: f64,
    gain: f64,
}

impl Record {
    /// A button that was never pressed is worth a try.
    fn value(&self) -> f64 {
        (self.gain + 20.0) / (self.presses + 1.0)
    }
}

/// The line that waits, the last text before it, and the number of the button. Many scripts
/// have one line that waits for all of their choices, so the line alone says too little.
type Button = (usize, usize, i32);

/// Everything found out so far.
#[derive(Default)]
struct Notes {
    seen: HashSet<usize>,
    buttons: HashMap<Button, Record>,
    recent: VecDeque<Button>,
    /// Lines and numbers of the buttons that end the game.
    exits: HashSet<(usize, i32)>,
    last_text: usize,
    random: u32,
    /// The character that chooses in this start, if any.
    character: Option<u64>,
    /// How often each button was pressed in this start.
    presses: HashMap<Button, i32>,
    problems: BTreeMap<String, usize>,
    ignored: BTreeMap<String, usize>,
}

impl Notes {
    /// Text at this place of the script was shown.
    fn text(&mut self, offset: usize) {
        self.last_text = offset;
        if self.seen.insert(offset) {
            for button in &self.recent {
                self.buttons.entry(*button).or_default().gain += 1.0;
            }
        }
    }

    /// Chooses the most promising button. 0 is a click beside all of them.
    fn choose(&mut self, line: usize, numbers: impl Iterator<Item = i32>) -> i32 {
        let mut best = (0, 0.0);
        let text = self.last_text;
        for number in std::iter::once(0).chain(numbers) {
            if self.exits.contains(&(line, number)) {
                continue;
            }
            let value = self
                .buttons
                .get(&(line, text, number))
                .map_or(20.0, Record::value);
            // Some chance, so that choices are not always combined in the same way.
            self.random = self
                .random
                .wrapping_mul(1_664_525)
                .wrapping_add(1_013_904_223);
            let mut value = value * (0.5 + f64::from(self.random >> 16) / 65536.0);
            if let Some(character) = self.character {
                let presses = self
                    .presses
                    .get(&(line, text, number))
                    .copied()
                    .unwrap_or(0);
                value = liking(character, (line, text, number)) / f64::from(1 + presses).powi(2);
            }
            if value > best.1 {
                best = (number, value);
            }
        }
        let record = self.buttons.entry((line, text, best.0)).or_default();
        record.presses += 1.0;
        record.gain /= 2.0;
        *self.presses.entry((line, text, best.0)).or_default() += 1;
        self.recent.push_back((line, text, best.0));
        if self.recent.len() > 4 {
            self.recent.pop_front();
        }
        best.0
    }
}

/// How much this character likes a button, above 0 and at most 1.
fn liking(character: u64, button: Button) -> f64 {
    let mut hasher = DefaultHasher::new();
    (character, button).hash(&mut hasher);
    ((hasher.finish() >> 48) + 1) as f64 / 65536.0
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = env::args().skip(1).collect();
    let [root, out, font, rest @ ..] = args.as_slice() else {
        return Err(
            "usage: explore <game directory> <output directory> <font file> [seconds] [buttons] [seed]"
                .into(),
        );
    };
    let seconds = rest.first().map_or(Ok(600), |s| s.parse())?;
    let buttons = rest.get(1).map_or("", String::as_str).split(',');
    let buttons = buttons.filter(|b| !b.is_empty()).map(str::parse);
    let buttons: Vec<i32> = buttons.collect::<Result<_, _>>()?;
    let seed: u64 = rest.get(2).map_or(Ok(0), |s| s.parse())?;
    let end = Instant::now() + Duration::from_secs(seconds);
    let font = fs::read(font)?;
    let globals = Path::new(out).join(GLOBALS);
    let mut storage = Shared::default();
    if let Ok(data) = fs::read(&globals) {
        storage.write(GLOBALS.as_bytes(), &data)?;
    }
    let mut notes = Notes {
        random: seed as u32,
        ..Notes::default()
    };
    let (mut starts, mut useless) = (0, 0);
    while useless < MAX_STARTS && Instant::now() < end {
        let before = notes.seen.len();
        starts += 1;
        notes.character = (starts % 2 == 0).then_some(seed * 1000 + starts);
        notes.presses.clear();
        let mut engine = Engine::open(root.as_ref(), starts, |_| {
            Font::new(font.clone()).into_iter().collect()
        })?;
        engine.set_storage(Box::new(storage.clone()));
        let reason = play(&mut engine, &mut notes, &buttons, out.as_ref(), end)?;
        // Routes that open only after another one has ended need them.
        engine.save_globals();
        let found = notes.seen.len() - before;
        if reason == THE_END
            && let Some((line, _, number)) = notes.recent.back()
        {
            notes.exits.insert((*line, *number));
        }
        println!(
            "start {starts}: {reason} at line {}, {found} new texts",
            engine.vm().line()
        );
        useless = if found == 0 { useless + 1 } else { 0 };
        for name in engine.ignored_commands() {
            let name = String::from_utf8_lossy(name).into_owned();
            *notes.ignored.entry(name).or_default() += 1;
        }
    }
    if let Some(data) = storage.read(GLOBALS.as_bytes()) {
        fs::write(&globals, data)?;
    }
    println!("{} texts", notes.seen.len());
    let mut seen: Vec<_> = notes.seen.iter().collect();
    seen.sort();
    let seen: Vec<_> = seen.iter().map(ToString::to_string).collect();
    fs::write(Path::new(out).join("seen.txt"), seen.join("\n"))?;
    for (problem, count) in &notes.problems {
        println!("{count:6} {problem}");
    }
    println!("not carried out: {:?}", notes.ignored.keys());
    Ok(())
}

/// Plays until the game ends or nothing new comes, and says which.
fn play(
    engine: &mut Engine,
    notes: &mut Notes,
    first: &[i32],
    out: &Path,
    end: Instant,
) -> Result<&'static str, Box<dyn Error>> {
    let mut now = 0;
    let mut first = first.iter();
    let mut idle = 0;
    let mut texts = HashSet::new();
    engine.input(Input::Skip(true));
    engine.set_drawing(false);
    while Instant::now() < end {
        if let Err(e) = engine.update(now) {
            let problem = format!("line {}: {e}", engine.vm().line());
            *notes.problems.entry(problem).or_default() += 1;
            idle += 1;
        }
        for request in engine.take_requests() {
            if let Request::Warning(text) = request {
                *notes.problems.entry(text).or_default() += 1;
            }
        }
        let old_pictures = notes.seen.len() / PICTURE_EVERY;
        for offset in engine.take_texts() {
            if texts.insert(offset) {
                idle = 0;
            }
            notes.text(offset);
        }
        if notes.seen.len() / PICTURE_EVERY > old_pictures {
            let name = format!("{:06}-line{}.png", notes.seen.len(), engine.vm().line());
            engine.set_drawing(true);
            save(engine.screen(), &out.join(name))?;
            engine.set_drawing(false);
        }
        if idle > MAX_IDLE {
            return Ok("nothing new");
        }
        match engine.waiting() {
            Waiting::Ended => return Ok(THE_END),
            Waiting::Time => {
                // Effects need no pictures between.
                now = engine.next_change().unwrap_or(now).max(now + 1000);
            }
            Waiting::Click => {
                idle += 1;
                engine.input(Input::Click);
            }
            // The way out of the engine's own menus.
            Waiting::Button(_) if idle % 40 == 39 => {
                idle += 1;
                engine.input(Input::RightClick);
            }
            Waiting::Button(buttons) => {
                idle += 1;
                let numbers = buttons.iter().map(|(number, _)| *number);
                let number = match first.next() {
                    Some(number) => *number,
                    None => notes.choose(engine.vm().line(), numbers),
                };
                let area = buttons.iter().find(|(n, _)| *n == number);
                let (x, y) = area.map_or((-1, -1), |(_, a)| (a.x + a.w / 2, a.y + a.h / 2));
                engine.input(Input::Move { x, y });
                engine.input(Input::Click);
            }
            _ => return Ok("an unknown wait"),
        }
    }
    Ok("no time left")
}

fn save(screen: &Surface, path: &Path) -> Result<(), Box<dyn Error>> {
    let rgb: Vec<u8> = screen
        .pixels()
        .iter()
        .flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8])
        .collect();
    let encoder = PngEncoder::new(BufWriter::new(File::create(path)?));
    let (width, height) = (screen.width(), screen.height());
    Ok(encoder.write_image(&rgb, width, height, ExtendedColorType::Rgb8)?)
}
