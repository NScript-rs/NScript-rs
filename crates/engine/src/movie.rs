// SPDX-License-Identifier: GPL-2.0-or-later

//! Movies, which cover the screen until they end or the player clicks.

use nscript_render::{Rect, Surface, resize, rgb};
use nscript_vm::Result;

use crate::{Assets, Engine, Request, args::Args, engine::Wait, sounds};

/// A movie on the screen.
pub(crate) struct Playing {
    movie: nscript_video::Movie,
    area: Rect,
    /// When the first picture was due.
    start: u64,
    /// When the picture after the present one is due.
    pub next: u64,
    pub click_ends: bool,
    is_loop: bool,
    /// `mpegplay` shows the scene again at the end.
    restores: bool,
}

impl Engine {
    /// Carries out a command that is about movies. Returns whether it is one.
    pub(crate) fn movie_command(&mut self, name: &str, a: Args<'_>) -> Result<bool> {
        let is_movie = match name {
            "movie" => true,
            "mpegplay" | "avi" => false,
            _ => return Ok(false),
        };
        if is_movie && a.is_word(0, b"stop") {
            // No movie plays while the script runs.
            return Ok(true);
        }
        let file = a.bytes(0);
        let position = (1..a.len()).find(|&i| is_movie && a.bytes(i) == b"pos");
        let area = match position {
            Some(i) => Rect::new(a.int(i + 1), a.int(i + 2), a.int(i + 3), a.int(i + 4)),
            None => self.screen.rect(),
        };
        // Some scripts put these words in quotation marks.
        let has = |word: &[u8]| is_movie && (1..a.len()).any(|i| a.bytes(i) == word);
        // A movie beside the running script plays before it instead, so it must end.
        let is_beside = has(b"async");
        let click_ends = is_beside || has(b"click") || (!is_movie && a.int(1) == 1);
        let is_loop = has(b"loop") && !is_beside;
        let has_sound = !has(b"nosound");

        let mut file = file.to_vec();
        let mut data = self.files.read(&file);
        if data.is_none()
            && let Some(found) = self.files.find_elsewhere(&file)
        {
            data = self.files.read(&found);
            file = found;
        }
        let opened = data
            .ok_or("the file is missing".into())
            .and_then(|data| nscript_video::Movie::open(data).map_err(|e| e.to_string()));
        let movie = match opened {
            Ok(movie) => movie,
            Err(e) => {
                let file = self.decode(&file);
                self.requests
                    .push(Request::Warning(format!("cannot play {file}: {e}")));
                return Ok(true);
            }
        };
        // ONScripter left such movies to the player of the phone, which keeps their shape.
        let mut area = area;
        if position.is_none() && movie.has_square_pixels() {
            area = fit(movie.width(), movie.height(), area);
            self.screen.fill(self.screen.rect(), rgb(0, 0, 0));
        }
        if has_sound {
            self.sounds.stop_music();
            self.requests.push(sounds::request("playstop", &[]));
            self.requests.push(Request::MovieSound { file, is_loop });
        }
        self.wait = Wait::Movie(Box::new(Playing {
            movie,
            area,
            start: self.now,
            next: self.now,
            click_ends,
            is_loop,
            restores: !is_movie,
        }));
        Ok(true)
    }

    /// Shows the picture that is due now.
    pub(crate) fn advance_movie(&mut self) {
        let now = self.now;
        let Wait::Movie(playing) = &mut self.wait else {
            return;
        };
        while playing.next <= now {
            let Some(frame) = playing.movie.next_frame() else {
                if playing.is_loop && playing.next > playing.start {
                    playing.movie.rewind();
                    playing.start = playing.next;
                    continue;
                }
                return self.end_movie();
            };
            playing.next = (playing.start + frame.end_ms()).max(playing.next + 1);
            // Every picture has to be decoded, but the late ones are not shown.
            if playing.next > now {
                show(&mut self.screen, frame.to_surface(), playing.area);
            }
        }
    }

    pub(crate) fn end_movie(&mut self) {
        let Wait::Movie(playing) = std::mem::replace(&mut self.wait, Wait::Nothing) else {
            return;
        };
        self.requests.push(Request::MovieEnd);
        if playing.restores {
            self.redraw_all();
        }
    }
}

/// The largest place of this shape in the middle of `area`.
fn fit(width: u32, height: u32, area: Rect) -> Rect {
    let [width, height, w, h] = [width.into(), height.into(), area.w.into(), area.h.into()];
    let (new_w, new_h): (i64, i64) = match width * h < w * height {
        true => (width * h / height, h),
        false => (w, height * w / width),
    };
    let (left, top) = ((w - new_w) / 2, (h - new_h) / 2);
    let [left, top, new_w, new_h] = [left, top, new_w, new_h].map(|n| n as i32);
    Rect::new(area.x + left, area.y + top, new_w, new_h)
}

fn show(screen: &mut Surface, picture: Surface, area: Rect) {
    let clip = screen.rect();
    // No screen is larger, whatever the script says.
    let (width, height) = (area.w.clamp(1, 8192), area.h.clamp(1, 8192));
    let size = (width as u32, height as u32);
    let picture = match (picture.width(), picture.height()) == size {
        true => picture,
        false => resize(&picture, size.0, size.1),
    };
    screen.copy_from(&picture, picture.rect(), area.x, area.y, clip);
}
