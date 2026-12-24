// SPDX-License-Identifier: GPL-2.0-or-later

//! Plays one game, on a thread of its own where there are threads.

#[cfg_attr(target_family = "wasm", path = "player/here.rs")]
mod thread;

use std::{
    collections::VecDeque,
    error::Error,
    fs,
    path::PathBuf,
    sync::{
        Arc, Condvar, Mutex, MutexGuard, PoisonError,
        mpsc::{self, Sender},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use nscript_audio::SoundBank;
use nscript_engine::{Engine, Input, Request, Waiting};
use nscript_host::{SoundPlayer, Stream, View};
use nscript_render::{Surface, SurfaceKey, resize};
use nscript_script::{ArgValue, Encoding};
use nscript_text::Font;
use serde::Serialize;

use crate::{
    gestures::{Gestures, Phase, Situation, Touch},
    library::{self, Places},
    screen::{Screen, Target},
};
use nscript_host::{translate, translate_with};
use thread::Runner;
#[cfg(target_family = "wasm")]
pub use thread::{render_sound, step};

/// The shortest time between two pictures.
const FRAME: Duration = Duration::from_millis(16);
/// How often to look for sounds that have ended.
const SOUND_CHECK: Duration = Duration::from_millis(100);
/// How often to keep the place in the game, in case the phone stops the app.
const KEEP: Duration = Duration::from_secs(20);
/// How long a game may take to come to the place where it goes on.
const MAX_RESUME: Duration = Duration::from_secs(8);
/// Errors in one update after which the app gets its turn.
const MAX_ERRORS: usize = 100;
/// Finished pages that are kept.
const MAX_PAGES: usize = 300;
const MAX_LOG: usize = 300;
/// Width of the pictures for the list of games.
const PICTURE_WIDTH: u32 = 640;

pub struct Config {
    pub places: Places,
    /// Fonts for Japanese, then for Chinese.
    pub fonts: [Option<PathBuf>; 2],
    pub soundfont: Option<PathBuf>,
    pub encoding: Option<Encoding>,
    pub smooth: bool,
    /// Whether to skip new text too. Without it the game decides.
    pub skips_new_text: Option<bool>,
    /// Go on from where the player stopped.
    pub resumes: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Stage {
    #[default]
    Loading,
    Playing,
    /// The game closed itself.
    Ended,
    Failed,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum WaitsFor {
    #[default]
    Time,
    Click,
    Button,
}

/// What the app shows around the picture.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct State {
    /// Grows with every change.
    pub revision: u64,
    pub stage: Stage,
    pub title: String,
    pub width: u32,
    pub height: u32,
    /// The text on the screen.
    pub page: String,
    /// How many pages have ended since the game was opened.
    pub finished_pages: usize,
    pub waits_for: WaitsFor,
    pub is_automatic: bool,
    pub is_skipping: bool,
    /// A page of the right-click menu is open.
    pub menu_is_open: bool,
    /// Something that the player should know, or why the game failed.
    pub message: Option<String>,
}

#[derive(Default)]
struct Shared {
    state: Mutex<Kept>,
    changed: Condvar,
}

#[derive(Default)]
struct Kept {
    state: State,
    pages: VecDeque<String>,
    log: VecDeque<String>,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Kept> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn change(&self, change: impl FnOnce(&mut State)) {
        let mut kept = self.lock();
        let old = kept.state.clone();
        change(&mut kept.state);
        if kept.state != old {
            kept.state.revision += 1;
            self.changed.notify_all();
        }
    }

    fn log(&self, line: String) {
        let mut kept = self.lock();
        if kept.log.len() == MAX_LOG {
            kept.log.pop_front();
        }
        kept.log.push_back(line);
    }

    fn fail(&self, message: String) {
        self.log(message.clone());
        self.change(|state| {
            state.stage = Stage::Failed;
            state.message = Some(message);
        });
    }
}

pub enum Command {
    /// A touch in pixels of the phone, from the corner of the place for the picture.
    Touch {
        phase: Phase,
        finger: i32,
        x: f32,
        y: f32,
    },
    /// A new place for the picture. The answer comes when the old one is no longer used.
    Screen(Option<Target>, Sender<()>),
    Automatic(bool),
    Skip(bool),
    /// The right mouse button, which opens the menu of the game or goes back in it.
    Menu,
    HideText,
    /// The mouse, in the same pixels as a touch.
    Pointer {
        x: f32,
        y: f32,
    },
    /// A mouse button or a key.
    Input(Input),
    /// A tap that is not on the picture.
    Next,
    Smooth(bool),
    ClearMessage,
    /// The answer comes when everything is saved.
    Pause(Sender<()>),
    Resume,
}

/// A game that runs. It saves its place and stops when this is dropped.
pub struct Player {
    runner: Runner,
    shared: Arc<Shared>,
}

impl Player {
    pub fn start(config: Config) -> Self {
        let shared = Arc::new(Shared::default());
        let runner = Runner::start(config, &shared);
        Self { runner, shared }
    }

    /// Does nothing if the game has ended.
    pub fn send(&self, command: Command) {
        self.runner.send(command);
    }

    /// Waits until the game has carried out a command that gives an answer.
    pub fn send_and_wait(&self, command: impl FnOnce(Sender<()>) -> Command) {
        let (done, answer) = mpsc::channel();
        self.send(command(done));
        // An error means that the game has ended, and with it every use of the screen.
        _ = answer.recv();
    }

    /// The state when it is newer than `revision`, or after the longest wait.
    pub fn state(&self, revision: u64, longest: Duration) -> State {
        let kept = self.shared.lock();
        // Without threads nothing changes while one waits.
        if cfg!(target_family = "wasm") {
            return kept.state.clone();
        }
        let is_old = |kept: &mut Kept| kept.state.revision <= revision;
        let result = self
            .shared
            .changed
            .wait_timeout_while(kept, longest, is_old);
        let (kept, _) = result.unwrap_or_else(PoisonError::into_inner);
        kept.state.clone()
    }

    /// The pages before the present one, the oldest first.
    pub fn pages(&self) -> Vec<String> {
        self.shared.lock().pages.iter().cloned().collect()
    }

    pub fn log(&self) -> Vec<String> {
        self.shared.lock().log.iter().cloned().collect()
    }
}

struct Game {
    engine: Engine,
    places: Places,
    shared: Arc<Shared>,
    sound: Option<SoundPlayer>,
    stream: Option<Stream>,
    clock: Clock,
    gestures: Gestures,
    screen: Option<Screen>,
    /// Size of the place for the picture, and pixels in a point.
    place: (u32, u32, f32),
    smooth: bool,
    /// What the screen shows.
    shown: Option<SurfaceKey>,
    has_cover: bool,
    is_paused: bool,
    kept_at: Instant,
    kept_pages: usize,
}

/// The time of the game, which stands still while the app is in the background.
struct Clock {
    before: u64,
    since: Option<Instant>,
}

impl Clock {
    fn now(&self) -> u64 {
        self.before
            + self
                .since
                .map_or(0, |since| since.elapsed().as_millis() as u64)
    }

    fn stop(&mut self) {
        self.before = self.now();
        self.since = None;
    }

    fn go(&mut self) {
        self.since.get_or_insert_with(Instant::now);
    }
}

fn open(config: Config, shared: &Arc<Shared>) -> Result<Game, Box<dyn Error>> {
    let time = SystemTime::now().duration_since(UNIX_EPOCH);
    let seed = time.map_or(1, |time| time.as_nanos() as u64);
    let mut fonts = config.fonts;
    let mut engine = Engine::open_as(&config.places.game, config.encoding, seed, |encoding| {
        if encoding == Encoding::Gbk {
            fonts.reverse();
        }
        let data = fonts
            .iter()
            .flatten()
            .filter_map(|path| fs::read(path).ok());
        data.filter_map(Font::new).collect()
    })?;
    if let Some(skips) = config.skips_new_text {
        engine.set_skips_new_text(skips);
    }
    let bank = config.soundfont.and_then(|path| {
        let bank = fs::read(path).ok().map(|data| SoundBank::new(&data))?;
        bank.inspect_err(|e| shared.log(translate_with("instruments: {}", e)))
            .ok()
    });
    let device = nscript_host::open_device(bank);
    let device = device.inspect_err(|e| shared.log(translate_with("no sound: {}", e)));
    let (sound, stream) = device.ok().unzip();
    let size = (engine.screen().width(), engine.screen().height());
    shared.change(|state| (state.width, state.height) = size);
    let mut game = Game {
        engine,
        has_cover: config.places.cover().exists(),
        places: config.places,
        shared: Arc::clone(shared),
        sound,
        stream,
        clock: Clock {
            before: 0,
            since: None,
        },
        gestures: Gestures::default(),
        screen: None,
        place: (size.0, size.1, 1.0),
        smooth: config.smooth,
        shown: None,
        is_paused: false,
        kept_at: Instant::now(),
        kept_pages: 0,
    };
    if config.resumes {
        match fs::read(game.places.snapshot()) {
            Ok(snapshot) => game.resume(&snapshot)?,
            Err(e) => shared.log(format!("cannot go on: {e}")),
        }
    }
    game.clock.go();
    shared.change(|state| state.stage = Stage::Playing);
    Ok(game)
}

impl Game {
    /// How long there is nothing to do. `None` is until the next command.
    fn sleep(&self, last_drawn: Instant) -> Option<Duration> {
        if self.is_paused {
            return None;
        }
        let now = self.clock.now();
        let change = self.engine.next_change();
        let next = change.into_iter().chain(self.gestures.next_tick()).min();
        let wait = next.map(|next| Duration::from_millis(next.saturating_sub(now)));
        let check = self.sound.as_ref().map(|_| SOUND_CHECK);
        let wait = wait.into_iter().chain(check).min();
        wait.map(|wait| wait.max(FRAME.saturating_sub(last_drawn.elapsed())))
    }

    /// Brings everything up to the present time. Returns whether the game goes on.
    fn step(&mut self) -> bool {
        self.update();
        if self.engine.waiting() == Waiting::Ended {
            self.engine.save_globals();
            self.shared.change(|state| state.stage = Stage::Ended);
            return false;
        }
        self.draw();
        self.report();
        self.keep_sometimes();
        true
    }

    fn update(&mut self) {
        let now = self.clock.now();
        if let Some(input) = self.gestures.tick(now) {
            self.engine.input(input);
        }
        if self.sound.as_ref().is_some_and(SoundPlayer::is_lost) {
            self.reopen_sound();
        }
        nscript_host::report_finished_sounds(&mut self.engine, &mut self.sound);
        self.run(now);
        for request in self.engine.take_requests() {
            let rest = nscript_host::carry_out_sound(&mut self.engine, &mut self.sound, request);
            match rest {
                Ok(None) => {}
                Ok(Some(rest)) => self.carry_out(rest),
                Err(e) => self.log_error(&e),
            }
        }
    }

    fn run(&mut self, now: u64) {
        for _ in 0..MAX_ERRORS {
            match self.engine.update(now) {
                Ok(()) => break,
                Err(e) => self.log_error(&e),
            }
        }
    }

    fn log_error(&self, e: &dyn std::fmt::Display) {
        self.shared
            .log(format!("line {}: {e}", self.engine.vm().line()));
    }

    /// Requests that are not about sound.
    fn carry_out(&self, request: Request) {
        match request {
            Request::Title(title) => {
                let title = self.engine.decode(&title);
                self.shared.change(|state| state.title = title);
            }
            Request::Warning(message) => {
                self.log_error(&message);
                self.shared.change(|state| state.message = Some(message));
            }
            // A phone has no windows and no pointer.
            Request::Fullscreen(_) | Request::MoveCursor { .. } => {}
            other => self.log_error(&format!("not supported yet: {other:?}")),
        }
    }

    fn reopen_sound(&mut self) {
        self.stream = None;
        if let Some(sound) = &self.sound {
            match sound.reopen() {
                Ok(stream) => self.stream = Some(stream),
                Err(e) => {
                    self.shared.log(translate_with("no sound: {}", &e));
                    self.sound = None;
                }
            }
        }
    }

    fn view(&self) -> View {
        let picture = self.engine.screen();
        let place = (self.place.0, self.place.1);
        View::new((picture.width(), picture.height()), place)
    }

    fn command(&mut self, command: Command) {
        match command {
            Command::Touch {
                phase,
                finger,
                x,
                y,
            } => self.touch(phase, finger, x, y),
            Command::Pointer { x, y } => {
                let picture = self.engine.screen();
                let size = (picture.width(), picture.height());
                let (x, y) = self.view().to_game(size, x.into(), y.into());
                self.engine.input(Input::Move { x, y });
            }
            Command::Input(input) => self.engine.input(input),
            Command::Screen(target, _done) => self.set_screen(target),
            Command::Automatic(on) => self.engine.set_automatic(on),
            Command::Skip(on) => self.engine.set_skipping(on),
            Command::Menu => self.engine.input(Input::RightClick),
            Command::HideText => _ = self.engine.hide_text(),
            Command::Next => {
                self.engine.input(Input::Move { x: -1, y: -1 });
                self.engine.input(Input::Click);
            }
            Command::Smooth(smooth) => {
                self.smooth = smooth;
                self.shown = None;
                if let Some(screen) = &mut self.screen {
                    screen.set_smooth(smooth);
                }
            }
            Command::ClearMessage => self.shared.change(|state| state.message = None),
            Command::Pause(_done) => self.pause(),
            Command::Resume => self.go_on(),
        }
    }

    fn touch(&mut self, phase: Phase, finger: i32, x: f32, y: f32) {
        let picture = self.engine.screen();
        let view = self.view();
        let scale = picture.width() as f32 / view.width as f32;
        let buttons = match self.engine.waiting() {
            Waiting::Button(buttons) => buttons.into_iter().map(|(_, area)| area).collect(),
            _ => Vec::new(),
        };
        let situation = Situation {
            buttons,
            in_text: self.engine.waits_in_text(),
            in_menu: self.engine.menu_is_open(),
            automatic: self.engine.is_automatic(),
            pixels_per_point: scale * self.place.2,
        };
        let touch = Touch {
            phase,
            finger,
            x: (x - view.x as f32) * scale,
            y: (y - view.y as f32) * scale,
        };
        for input in self.gestures.touch(touch, self.clock.now(), &situation) {
            self.engine.input(input);
        }
    }

    fn set_screen(&mut self, target: Option<Target>) {
        // The old one must be gone before the phone takes its window away.
        self.screen = None;
        self.shown = None;
        let Some(target) = target else {
            return;
        };
        self.place = (target.width, target.height, target.scale);
        match Screen::open(target, self.smooth) {
            Ok(screen) => {
                self.screen = Some(screen);
                self.draw();
            }
            Err(e) => {
                let message = translate_with("The picture cannot be shown: {}", &e);
                self.shared.log(message.clone());
                self.shared.change(|state| state.message = Some(message));
            }
        }
    }

    fn draw(&mut self) {
        let picture = self.engine.screen();
        let key = picture.key();
        if self.shown.as_ref() == Some(&key) {
            return;
        }
        let Some(screen) = &mut self.screen else {
            return;
        };
        match screen.show(self.engine.screen()) {
            Ok(true) => self.shown = Some(key),
            // Try again with the next picture.
            Ok(false) => {}
            Err(e) => {
                self.shared.log(format!("cannot draw: {e}"));
                self.screen = None;
            }
        }
    }

    /// Tells the app what has changed.
    fn report(&mut self) {
        let waiting = self.engine.waiting();
        // Some games wait for a button on a black screen first.
        if !self.has_cover
            && matches!(waiting, Waiting::Button(_))
            && !is_empty(self.engine.screen())
        {
            self.has_cover = true;
            self.write_picture(self.places.cover());
        }
        let finished = self.engine.take_finished_pages();
        let page = self.engine.page_text();
        if !finished.is_empty() {
            let pages = &mut self.shared.lock().pages;
            pages.extend(
                finished
                    .iter()
                    .filter(|page| !page.trim().is_empty())
                    .cloned(),
            );
            let extra = pages.len().saturating_sub(MAX_PAGES);
            pages.drain(..extra);
        }
        let engine = &self.engine;
        self.shared.change(|state| {
            state.finished_pages += finished.len();
            // While the menu is open the text stays as it was.
            if let Some(page) = page {
                state.page = page;
            }
            state.waits_for = match waiting {
                Waiting::Click => WaitsFor::Click,
                Waiting::Button(_) => WaitsFor::Button,
                _ => WaitsFor::Time,
            };
            state.is_automatic = engine.is_automatic();
            state.is_skipping = engine.is_skipping();
            state.menu_is_open = engine.menu_is_open();
        });
    }

    fn pause(&mut self) {
        if self.is_paused {
            return;
        }
        self.is_paused = true;
        for input in self.gestures.cancel() {
            self.engine.input(input);
        }
        self.engine.set_automatic(false);
        self.engine.set_skipping(false);
        self.clock.stop();
        if let Some(stream) = &self.stream {
            _ = stream.pause();
        }
        self.report();
        self.keep();
    }

    fn go_on(&mut self) {
        if !self.is_paused {
            return;
        }
        self.is_paused = false;
        self.clock.go();
        self.shown = None;
        // Another app can have taken the device in the meantime.
        let plays = self
            .stream
            .as_ref()
            .is_none_or(|stream| stream.play().is_ok());
        if !plays {
            self.reopen_sound();
        }
    }

    fn keep_sometimes(&mut self) {
        let pages = self.shared.lock().state.finished_pages;
        if pages != self.kept_pages && self.kept_at.elapsed() > KEEP {
            self.keep();
        }
    }

    /// Writes down where the player is.
    fn keep(&mut self) {
        self.kept_at = Instant::now();
        self.kept_pages = self.shared.lock().state.finished_pages;
        self.engine.save_globals();
        for request in self.engine.take_requests() {
            if let Request::Warning(message) = request {
                self.shared.log(message);
            }
        }
        // Before the first text the old place is worth more.
        if let Some(snapshot) = self.engine.snapshot() {
            if let Err(e) = library::write_whole(&self.places.snapshot(), &snapshot) {
                self.shared.log(format!("cannot keep the place: {e}"));
            }
            if !self.engine.menu_is_open() {
                self.write_picture(self.places.last_picture());
            }
        }
    }

    fn write_picture(&self, path: PathBuf) {
        let result = png(self.engine.screen());
        let result = result.and_then(|data| Ok(library::write_whole(&path, &data)?));
        if let Err(e) = result {
            self.shared.log(format!("{}: {e}", path.display()));
        }
    }

    /// Runs the game quickly to its first stop, where it can be loaded, and goes on from the
    /// snapshot.
    fn resume(&mut self, snapshot: &[u8]) -> Result<(), Box<dyn Error>> {
        let start = Instant::now();
        let mut now = 0;
        self.engine.set_drawing(false);
        loop {
            self.run(now);
            for request in self.engine.take_requests() {
                self.carry_out_silently(request);
            }
            let is_at_stop = matches!(
                self.engine.waiting(),
                Waiting::Click | Waiting::Button(_) | Waiting::Ended
            );
            if self.engine.has_started() && (is_at_stop || start.elapsed() > MAX_RESUME) {
                break;
            }
            if start.elapsed() > 2 * MAX_RESUME {
                break;
            }
            if is_at_stop {
                self.engine.input(Input::Click);
            }
            now = self.engine.next_change().unwrap_or(now).max(now + 1);
        }
        self.engine.take_texts();
        self.engine.take_finished_pages();
        self.clock.before = now + 1;
        let is_restored = self.engine.restore(snapshot);
        self.engine.set_drawing(true);
        match is_restored {
            Ok(true) => {}
            Ok(false) => self
                .shared
                .log(translate("The kept place cannot be read.").into()),
            Err(e) => self.log_error(&e),
        }
        Ok(())
    }

    /// Of the sounds before the player's place only the volumes matter.
    fn carry_out_silently(&mut self, request: Request) {
        let is_setting = |command: &str| command.ends_with("vol") || command.contains("fade");
        match &request {
            Request::Sound { command, .. } if is_setting(command) => {
                _ = nscript_host::carry_out_sound(&mut self.engine, &mut self.sound, request);
            }
            Request::Sound { command, args } if command.starts_with("dwave") => {
                if let Some(ArgValue::Int(channel)) = args.first() {
                    self.engine.sound_ended(channel.value);
                }
            }
            Request::Title(_) => self.carry_out(request),
            _ => {}
        }
    }
}

/// Whether a picture has only one colour.
fn is_empty(picture: &Surface) -> bool {
    let pixels = picture.pixels();
    pixels.iter().all(|pixel| Some(pixel) == pixels.first())
}

/// A small copy of a picture as a file.
fn png(picture: &Surface) -> Result<Vec<u8>, Box<dyn Error>> {
    let width = picture.width().min(PICTURE_WIDTH);
    let height = (picture.height() * width / picture.width().max(1)).max(1);
    let small = resize(picture, width, height);
    let rgb = small.pixels().iter().flat_map(|pixel| {
        let [_, r, g, b] = pixel.to_be_bytes();
        [r, g, b]
    });
    let image = image::RgbImage::from_raw(width, height, rgb.collect()).ok_or("no picture")?;
    let mut out = std::io::Cursor::new(Vec::new());
    image.write_to(&mut out, image::ImageFormat::Png)?;
    Ok(out.into_inner())
}
