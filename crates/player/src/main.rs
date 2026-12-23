// SPDX-License-Identifier: GPL-2.0-or-later

//! Plays a game in a window.

mod font;
mod screen;
mod sound;
mod view;

use std::{
    env,
    error::Error,
    fs,
    path::PathBuf,
    process::ExitCode,
    sync::Arc,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use nscript_audio::SoundBank;
use nscript_engine::{Engine, Folder, Input, Key, Request, Waiting};
use nscript_script::ArgValue;
use nscript_text::Font;
use winit::{
    application::ApplicationHandler,
    dpi::{LogicalSize, PhysicalPosition},
    event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop, OwnedDisplayHandle},
    keyboard::{Key as WindowKey, NamedKey},
    window::{Fullscreen, Window, WindowId},
};

use crate::{screen::Screen, sound::SoundPlayer, view::View};

const USAGE: &str = "\
Usage: nscript [options] [game directory]

  --fullscreen         start in full screen (F11 or Alt+Enter changes it)
  --no-gpu             draw without the graphics card
  --mute               open no audio device
  --font <file>        font for games that have no default.ttf
  --saves <folder>     where saves go, if not to the game directory
  --soundfont <file>   instruments for MIDI music, in SF2 format";

/// The shortest time between two pictures.
const FRAME: Duration = Duration::from_millis(16);
/// Errors in one update after which the window gets its turn.
const MAX_ERRORS: usize = 100;

struct Options {
    directory: PathBuf,
    fullscreen: bool,
    no_gpu: bool,
    mute: bool,
    font: Option<PathBuf>,
    saves: Option<PathBuf>,
    soundfont: Option<PathBuf>,
}

impl Options {
    /// `None` if the arguments are wrong or ask for help.
    fn parse(mut args: impl Iterator<Item = String>) -> Option<Self> {
        let mut options = Self {
            directory: ".".into(),
            fullscreen: false,
            no_gpu: false,
            mute: false,
            font: None,
            saves: None,
            soundfont: None,
        };
        let mut has_directory = false;
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--fullscreen" => options.fullscreen = true,
                "--no-gpu" => options.no_gpu = true,
                "--mute" => options.mute = true,
                "--font" => options.font = Some(args.next()?.into()),
                "--saves" => options.saves = Some(args.next()?.into()),
                "--soundfont" => options.soundfont = Some(args.next()?.into()),
                _ if arg.starts_with('-') || has_directory => return None,
                _ => {
                    options.directory = arg.into();
                    has_directory = true;
                }
            }
        }
        Some(options)
    }
}

struct Player {
    engine: Engine,
    sound: Option<SoundPlayer>,
    start: Instant,
    title: String,
    fullscreen: bool,
    alt_held: bool,
    display: OwnedDisplayHandle,
    screen: Option<Screen>,
    use_card: bool,
    last_drawn: Option<Instant>,
}

impl Player {
    fn game_size(&self) -> (u32, u32) {
        let screen = self.engine.screen();
        (screen.width(), screen.height())
    }

    fn open_window(&mut self, event_loop: &ActiveEventLoop) -> Result<(), Box<dyn Error>> {
        let (width, height) = self.game_size();
        let attributes = Window::default_attributes()
            .with_title(&self.title)
            .with_inner_size(LogicalSize::new(width, height));
        let window = Arc::new(event_loop.create_window(attributes)?);
        let screen = Screen::new(window, self.display.clone(), self.use_card)?;
        self.screen = Some(screen);
        self.apply_fullscreen();
        Ok(())
    }

    fn set_fullscreen(&mut self, fullscreen: bool) {
        self.fullscreen = fullscreen;
        self.engine.set_fullscreen(fullscreen);
        self.apply_fullscreen();
    }

    /// Not every system lets a program move the pointer.
    fn move_cursor(&self, x: i32, y: i32) -> Result<(), Box<dyn Error>> {
        if let Some(Screen { window, .. }) = &self.screen {
            let size = window.inner_size();
            let game = self.game_size();
            let (x, y) = View::new(game, (size.width, size.height)).to_window(game, x, y);
            window.set_cursor_position(PhysicalPosition::new(x, y))?;
        }
        Ok(())
    }

    fn apply_fullscreen(&self) {
        if let Some(Screen { window, .. }) = &self.screen {
            window.set_fullscreen(self.fullscreen.then_some(Fullscreen::Borderless(None)));
        }
    }

    fn update(&mut self) {
        let now = self.start.elapsed().as_millis() as u64;
        let finished = self.sound.as_mut().map(SoundPlayer::take_finished_channels);
        for channel in finished.unwrap_or_default() {
            self.engine.sound_ended(channel);
        }
        for _ in 0..MAX_ERRORS {
            match self.engine.update(now) {
                Ok(()) => break,
                Err(e) => eprintln!("line {}: {e}", self.engine.vm().line()),
            }
        }
        for request in self.engine.take_requests() {
            self.carry_out(request);
        }
    }

    fn carry_out(&mut self, request: Request) {
        let result = match request {
            Request::Title(title) => {
                self.title = self.engine.decode(&title);
                if let Some(Screen { window, .. }) = &self.screen {
                    window.set_title(&self.title);
                }
                Ok(())
            }
            Request::Sound { command, args } => {
                let result = match &mut self.sound {
                    Some(sound) => {
                        sound.command(command, &args, &mut |name| self.engine.read_file(name))
                    }
                    None => Ok(()),
                };
                // Otherwise a script could wait for ever for the end of a sound.
                if let (true, true, Some(ArgValue::Int(channel))) = (
                    self.sound.is_none() || result.is_err(),
                    command.starts_with("dwave"),
                    args.first(),
                ) {
                    self.engine.sound_ended(channel.value);
                }
                result
            }
            Request::ButtonSound { channel, file } => match &mut self.sound {
                Some(sound) => {
                    sound.play_channel(channel, &file, &mut |name| self.engine.read_file(name))
                }
                None => Ok(()),
            },
            Request::MovieSound { file, is_loop } => {
                match (&mut self.sound, self.engine.read_file(&file)) {
                    (Some(sound), Some(data)) => sound.play_movie(data, is_loop),
                    _ => Ok(()),
                }
            }
            Request::MovieEnd => {
                if let Some(sound) = &mut self.sound {
                    sound.end_movie();
                }
                Ok(())
            }
            Request::Warning(message) => Err(message.into()),
            Request::Fullscreen(fullscreen) => {
                self.set_fullscreen(fullscreen);
                Ok(())
            }
            Request::MoveCursor { x, y } => self.move_cursor(x, y),
            other => Err(format!("not supported yet: {other:?}").into()),
        };
        if let Err(e) = result {
            eprintln!("line {}: {e}", self.engine.vm().line());
        }
    }

    fn draw(&mut self) -> Result<(), Box<dyn Error>> {
        if let Some(screen) = &mut self.screen {
            screen.show(self.engine.screen())?;
        }
        self.last_drawn = Some(Instant::now());
        Ok(())
    }

    fn input(&mut self, input: Input) {
        self.engine.input(input);
    }

    fn key(&mut self, key: &WindowKey, pressed: bool, repeat: bool) {
        match key {
            WindowKey::Named(NamedKey::Control) => return self.input(Input::Skip(pressed)),
            WindowKey::Named(NamedKey::Alt) => self.alt_held = pressed,
            _ => {}
        }
        let is_fullscreen_key = match key {
            WindowKey::Named(NamedKey::F11) => true,
            WindowKey::Named(NamedKey::Enter) => self.alt_held,
            _ => false,
        };
        if is_fullscreen_key {
            if pressed && !repeat {
                self.set_fullscreen(!self.fullscreen);
            }
            return;
        }
        let key = match key {
            WindowKey::Named(NamedKey::Enter) => Key::Enter,
            WindowKey::Named(NamedKey::Space) => Key::Space,
            WindowKey::Named(NamedKey::Escape) => Key::Escape,
            WindowKey::Named(NamedKey::ArrowUp) => Key::Up,
            WindowKey::Named(NamedKey::ArrowDown) => Key::Down,
            WindowKey::Named(NamedKey::ArrowLeft) => Key::Left,
            WindowKey::Named(NamedKey::ArrowRight) => Key::Right,
            WindowKey::Named(NamedKey::PageUp) => Key::PageUp,
            WindowKey::Named(NamedKey::PageDown) => Key::PageDown,
            WindowKey::Named(NamedKey::Tab) => Key::Tab,
            WindowKey::Named(NamedKey::Insert) => Key::Insert,
            WindowKey::Named(NamedKey::Shift) => Key::Shift,
            WindowKey::Named(NamedKey::F1) => Key::F(1),
            WindowKey::Named(NamedKey::F2) => Key::F(2),
            WindowKey::Named(NamedKey::F3) => Key::F(3),
            WindowKey::Named(NamedKey::F4) => Key::F(4),
            WindowKey::Named(NamedKey::F5) => Key::F(5),
            WindowKey::Named(NamedKey::F6) => Key::F(6),
            WindowKey::Named(NamedKey::F7) => Key::F(7),
            WindowKey::Named(NamedKey::F8) => Key::F(8),
            WindowKey::Named(NamedKey::F9) => Key::F(9),
            WindowKey::Named(NamedKey::F10) => Key::F(10),
            WindowKey::Named(NamedKey::F12) => Key::F(12),
            WindowKey::Character(c) if c.eq_ignore_ascii_case("s") => Key::S,
            WindowKey::Character(c) if c.eq_ignore_ascii_case("a") => Key::A,
            WindowKey::Character(c) => match c.as_bytes() {
                [digit @ b'0'..=b'9'] => Key::Digit(digit - b'0'),
                [letter] if letter.is_ascii_alphabetic() => {
                    Key::Letter(letter.to_ascii_uppercase())
                }
                _ => return,
            },
            _ => return,
        };
        self.input(match pressed {
            true => Input::Press(key),
            false => Input::Release(key),
        });
    }
}

impl ApplicationHandler for Player {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.screen.is_none()
            && let Err(e) = self.open_window(event_loop)
        {
            eprintln!("cannot open a window: {e}");
            event_loop.exit();
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => {
                if self.engine.close() {
                    event_loop.exit();
                }
            }
            WindowEvent::RedrawRequested => {
                if let Err(e) = self.draw() {
                    eprintln!("cannot draw: {e}");
                    event_loop.exit();
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                let game = self.game_size();
                if let Some(Screen { window, .. }) = &self.screen {
                    let size = window.inner_size();
                    let view = View::new(game, (size.width, size.height));
                    let (x, y) = view.to_game(game, position.x, position.y);
                    self.input(Input::Move { x, y });
                }
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Left,
                ..
            } => self.input(Input::MouseDown),
            WindowEvent::MouseInput {
                state: ElementState::Released,
                button,
                ..
            } => match button {
                MouseButton::Left => self.input(Input::Click),
                MouseButton::Right => self.input(Input::RightClick),
                MouseButton::Middle => self.input(Input::MiddleClick),
                _ => {}
            },
            WindowEvent::MouseWheel { delta, .. } => {
                let up = match delta {
                    MouseScrollDelta::LineDelta(_, y) => f64::from(y),
                    MouseScrollDelta::PixelDelta(p) => p.y,
                };
                if up > 0.0 {
                    self.input(Input::WheelUp);
                } else if up < 0.0 {
                    self.input(Input::WheelDown);
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                self.key(&event.logical_key, event.state.is_pressed(), event.repeat);
            }
            WindowEvent::Focused(false) => {
                // The release of a held key goes to another window.
                self.alt_held = false;
                self.input(Input::Skip(false));
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let now = Instant::now();
        let next_frame = self.last_drawn.map_or(now, |t| t + FRAME);
        if now < next_frame {
            return event_loop.set_control_flow(ControlFlow::WaitUntil(next_frame));
        }
        self.update();
        if self.engine.waiting() == Waiting::Ended {
            return event_loop.exit();
        }
        if let Some(Screen { window, .. }) = &self.screen {
            window.request_redraw();
        }
        let next = self
            .engine
            .next_change()
            .map(|ms| self.start + Duration::from_millis(ms));
        event_loop.set_control_flow(match next {
            Some(next) => ControlFlow::WaitUntil(next.max(now + FRAME)),
            None => ControlFlow::Wait,
        });
    }
}

fn run(options: Options) -> Result<(), Box<dyn Error>> {
    let seed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(1, |t| t.as_nanos() as u64);
    let font = match &options.font {
        Some(path) => {
            let font = Font::new(fs::read(path)?);
            Some(font.ok_or_else(|| format!("{} is not a font", path.display()))?)
        }
        None => None,
    };
    let mut engine = Engine::open(&options.directory, seed, |encoding| {
        let own = font.map(|font| vec![font]);
        own.unwrap_or_default()
            .into_iter()
            .chain(font::find(encoding))
            .collect()
    })
    .map_err(|e| {
        format!(
            "cannot open the game in {}: {e}",
            options.directory.display()
        )
    })?;
    if let Some(saves) = options.saves {
        let encoding = engine.vm().dialect().encoding;
        engine.set_storage(Box::new(Folder::new(saves, encoding)));
    }
    let bank = match &options.soundfont {
        Some(path) => Some(SoundBank::new(&fs::read(path)?)?),
        None => None,
    };
    let device = if options.mute {
        None
    } else {
        sound::open_device(bank)
            .inspect_err(|e| eprintln!("no sound: {e}"))
            .ok()
    };
    let (sound, _stream) = device.unzip();

    let event_loop = EventLoop::new()?;
    engine.set_fullscreen(options.fullscreen);
    let mut player = Player {
        engine,
        sound,
        start: Instant::now(),
        title: "NScript-rs".into(),
        fullscreen: options.fullscreen,
        alt_held: false,
        display: event_loop.owned_display_handle(),
        screen: None,
        use_card: !options.no_gpu,
        last_drawn: None,
    };
    let result = event_loop.run_app(&mut player);
    player.engine.save_globals();
    for request in player.engine.take_requests() {
        player.carry_out(request);
    }
    result?;
    Ok(())
}

fn main() -> ExitCode {
    let Some(options) = Options::parse(env::args().skip(1)) else {
        eprintln!("{USAGE}");
        keep_console_open();
        return ExitCode::from(2);
    };
    match run(options) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            keep_console_open();
            ExitCode::FAILURE
        }
    }
}

/// On Windows the console of a program opened from the desktop closes with it, before anyone
/// can read the error.
fn keep_console_open() {
    if cfg!(windows) {
        eprintln!("Press Enter to close this window.");
        // Without a console there is nothing to wait for.
        _ = std::io::stdin().read_line(&mut String::new());
    }
}
