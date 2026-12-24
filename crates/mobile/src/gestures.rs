// SPDX-License-Identifier: GPL-2.0-or-later

//! Turns touches into the mouse and key input that games know.

use nscript_engine::Input;
use nscript_render::Rect;

/// How long a finger must rest to skip.
const HOLD_MS: u64 = 500;
/// Longest touch of two fingers that still is a tap.
const TWO_FINGER_TAP_MS: u64 = 600;
/// A finger that moves less than this rests, in points.
const REST: f32 = 12.0;
const SWIPE: f32 = 48.0;
/// A slower movement is a finger that has drifted.
const SWIPE_MS: u64 = 500;
/// A tap this near to a button counts as a tap on it.
const NEAR: f32 = 22.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Down,
    Move,
    Up,
    /// The system took the touch away.
    Cancel,
}

#[derive(Clone, Copy, Debug)]
pub struct Touch {
    pub phase: Phase,
    pub finger: i32,
    /// In game pixels. It can be outside the picture.
    pub x: f32,
    pub y: f32,
}

/// What the game is doing when a touch comes.
#[derive(Clone, Debug, Default)]
pub struct Situation {
    /// Where its buttons and choices are, if it waits for one.
    pub buttons: Vec<Rect>,
    /// The game shows text, and a click beside the buttons goes on. They are small ones around
    /// the text then, for its log or to save.
    pub in_text: bool,
    /// A page of the right-click menu is open.
    pub in_menu: bool,
    pub automatic: bool,
    /// Game pixels in a point of the phone.
    pub pixels_per_point: f32,
}

#[derive(Clone, Copy, Debug)]
struct Finger {
    id: i32,
    start: (f32, f32),
    at: (f32, f32),
    since: u64,
    has_moved: bool,
    /// The left button is down in the game.
    pressed: bool,
    skipping: bool,
}

#[derive(Debug, Default)]
pub struct Gestures {
    finger: Option<Finger>,
    fingers_down: Vec<i32>,
    /// When the second finger came, and whether the touch can still be a tap.
    second: Option<(u64, bool)>,
}

impl Gestures {
    /// When [`Gestures::tick`] has something to do.
    pub fn next_tick(&self) -> Option<u64> {
        let finger = self.finger.filter(|f| !f.has_moved && !f.pressed);
        let waits = finger.filter(|f| !f.skipping && self.second.is_none());
        waits.map(|f| f.since + HOLD_MS)
    }

    /// A finger that has rested long enough starts to skip.
    pub fn tick(&mut self, now: u64) -> Option<Input> {
        if self.next_tick().is_none_or(|time| now < time) {
            return None;
        }
        self.finger.as_mut()?.skipping = true;
        Some(Input::Skip(true))
    }

    /// Ends all touches, for example because the app goes to the background.
    pub fn cancel(&mut self) -> Vec<Input> {
        let was_skipping = self.finger.is_some_and(|f| f.skipping);
        *self = Self::default();
        was_skipping
            .then_some(Input::Skip(false))
            .into_iter()
            .collect()
    }

    pub fn touch(&mut self, touch: Touch, now: u64, game: &Situation) -> Vec<Input> {
        match touch.phase {
            Phase::Down => self.down(touch, now, game),
            Phase::Move => self.moved(touch, game),
            Phase::Up => self.up(touch, now, game),
            Phase::Cancel => self.cancel(),
        }
    }

    fn down(&mut self, touch: Touch, now: u64, game: &Situation) -> Vec<Input> {
        self.fingers_down.push(touch.finger);
        if let Some(finger) = self.finger {
            // More than two fingers mean nothing.
            let is_tap = self.fingers_down.len() == 2 && !finger.has_moved && !finger.skipping;
            self.second = Some((now, is_tap));
            return Vec::new();
        }
        if self.second.is_some() {
            return Vec::new();
        }
        let at = (touch.x, touch.y);
        let button = near_button(at, game);
        self.finger = Some(Finger {
            id: touch.finger,
            start: at,
            at,
            since: now,
            has_moved: false,
            pressed: button.is_some(),
            skipping: false,
        });
        let mut input = vec![pointer(button.unwrap_or(at))];
        if button.is_some() && !game.automatic {
            input.push(Input::MouseDown);
        }
        input
    }

    fn moved(&mut self, touch: Touch, game: &Situation) -> Vec<Input> {
        let Some(finger) = self.finger.as_mut().filter(|f| f.id == touch.finger) else {
            return Vec::new();
        };
        finger.at = (touch.x, touch.y);
        let (dx, dy) = (touch.x - finger.start.0, touch.y - finger.start.1);
        finger.has_moved |= dx.hypot(dy) > REST * game.pixels_per_point;
        if !finger.has_moved || finger.skipping || self.second.is_some() {
            return Vec::new();
        }
        vec![pointer(near_button(finger.at, game).unwrap_or(finger.at))]
    }

    fn up(&mut self, touch: Touch, now: u64, game: &Situation) -> Vec<Input> {
        self.fingers_down.retain(|&id| id != touch.finger);
        if let Some((_, _)) = self.second {
            return self.end_two_fingers(now);
        }
        let Some(finger) = self.finger.take_if(|f| f.id == touch.finger) else {
            return Vec::new();
        };
        if finger.skipping {
            return vec![Input::Skip(false)];
        }
        let at = (touch.x, touch.y);
        // Around the text, only a touch that began on a button means one.
        if let Some(button) = near_button(at, game).filter(|_| finger.pressed || !game.in_text) {
            return vec![pointer(button), Input::Click];
        }
        if !finger.has_moved {
            return vec![pointer(finger.start), Input::Click];
        }
        // A finger that slid off a button changed its mind.
        let (dx, dy) = (at.0 - finger.start.0, at.1 - finger.start.1);
        let is_swipe = now < finger.since + SWIPE_MS
            && dy.abs() > SWIPE * game.pixels_per_point
            && dy.abs() > 2.0 * dx.abs();
        match is_swipe && !finger.pressed {
            true if dy > 0.0 => vec![Input::WheelUp],
            // Outside the old pages this would turn the page, which a tap does.
            true if game.in_menu => vec![Input::WheelDown],
            _ => Vec::new(),
        }
    }

    fn end_two_fingers(&mut self, now: u64) -> Vec<Input> {
        if !self.fingers_down.is_empty() {
            return Vec::new();
        }
        let first = self.finger.take();
        let second = self.second.take();
        if first.is_some_and(|f| f.skipping) {
            return vec![Input::Skip(false)];
        }
        let is_tap = second.is_some_and(|(at, is_tap)| is_tap && now < at + TWO_FINGER_TAP_MS)
            && first.is_some_and(|f| !f.has_moved);
        is_tap.then_some(Input::RightClick).into_iter().collect()
    }
}

fn pointer((x, y): (f32, f32)) -> Input {
    Input::Move {
        x: x.floor() as i32,
        y: y.floor() as i32,
    }
}

/// The place itself if it is on a button, or the nearest place on a button that is near. A tap
/// on the text must not open the log because its button is near, so there it has to be exact.
fn near_button((x, y): (f32, f32), game: &Situation) -> Option<(f32, f32)> {
    let near = if game.in_text { 0.0 } else { NEAR };
    let nearest = game.buttons.iter().filter(|b| b.w > 0 && b.h > 0).map(|b| {
        let clamp =
            |at: f32, start: i32, size: i32| at.clamp(start as f32, (start + size) as f32 - 1.0);
        let place = (clamp(x, b.x, b.w), clamp(y, b.y, b.h));
        let inside =
            b.x as f32 <= x && x < (b.x + b.w) as f32 && b.y as f32 <= y && y < (b.y + b.h) as f32;
        match inside {
            true => ((x, y), 0.0),
            false => (place, (place.0 - x).hypot(place.1 - y).max(0.01)),
        }
    });
    nearest
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .filter(|&(_, distance)| distance <= near * game.pixels_per_point)
        .map(|(place, _)| place)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn touch(phase: Phase, finger: i32, x: f32, y: f32) -> Touch {
        Touch {
            phase,
            finger,
            x,
            y,
        }
    }

    fn game(buttons: &[Rect]) -> Situation {
        Situation {
            buttons: buttons.to_vec(),
            pixels_per_point: 1.0,
            ..Situation::default()
        }
    }

    #[test]
    fn tap_and_hold() {
        let (mut g, game) = (Gestures::default(), game(&[]));
        g.touch(touch(Phase::Down, 0, 5.5, 6.0), 0, &game);
        assert_eq!(g.tick(499), None);
        let at = Input::Move { x: 5, y: 6 };
        let up = touch(Phase::Up, 0, 5.5, 6.0);
        assert_eq!(g.touch(up, 499, &game), [at, Input::Click]);

        g.touch(touch(Phase::Down, 0, 5.0, 6.0), 1000, &game);
        assert_eq!(g.next_tick(), Some(1500));
        assert_eq!(g.tick(1500), Some(Input::Skip(true)));
        assert_eq!(g.tick(1600), None);
        assert_eq!(g.touch(up, 3000, &game), [Input::Skip(false)]);
    }

    #[test]
    fn two_fingers_are_a_right_click() {
        let (mut g, game) = (Gestures::default(), game(&[]));
        g.touch(touch(Phase::Down, 0, 5.0, 6.0), 0, &game);
        g.touch(touch(Phase::Down, 1, 90.0, 6.0), 50, &game);
        assert_eq!(g.next_tick(), None);
        assert_eq!(g.touch(touch(Phase::Up, 0, 5.0, 6.0), 100, &game), []);
        let last = touch(Phase::Up, 1, 90.0, 6.0);
        assert_eq!(g.touch(last, 120, &game), [Input::RightClick]);
        // The next tap is an ordinary one.
        g.touch(touch(Phase::Down, 0, 5.0, 6.0), 200, &game);
        let taps = g.touch(touch(Phase::Up, 0, 5.0, 6.0), 250, &game);
        assert_eq!(taps.last(), Some(&Input::Click));
    }

    #[test]
    fn swipes() {
        let (mut g, mut game) = (Gestures::default(), game(&[]));
        let mut swipe = |from: f32, to: f32, game: &Situation| {
            g.touch(touch(Phase::Down, 0, 50.0, from), 0, game);
            g.touch(touch(Phase::Move, 0, 50.0, to), 50, game);
            g.touch(touch(Phase::Up, 0, 50.0, to), 90, game)
        };
        assert_eq!(swipe(10.0, 90.0, &game), [Input::WheelUp]);
        assert_eq!(swipe(90.0, 10.0, &game), []);
        assert_eq!(swipe(10.0, 40.0, &game), []);
        game.in_menu = true;
        assert_eq!(swipe(90.0, 10.0, &game), [Input::WheelDown]);
    }

    #[test]
    fn slow_movements_are_no_swipes() {
        let (mut g, game) = (Gestures::default(), game(&[]));
        g.touch(touch(Phase::Down, 0, 50.0, 10.0), 0, &game);
        g.touch(touch(Phase::Move, 0, 50.0, 90.0), 300, &game);
        assert_eq!(g.touch(touch(Phase::Up, 0, 50.0, 90.0), 900, &game), []);
    }

    #[test]
    fn buttons_around_the_text() {
        let mut game = game(&[Rect::new(100, 100, 20, 10)]);
        game.in_text = true;
        let mut g = Gestures::default();
        // A tap on the text just above the button goes on.
        g.touch(touch(Phase::Down, 0, 105.0, 95.0), 0, &game);
        let tap = g.touch(touch(Phase::Up, 0, 105.0, 95.0), 50, &game);
        assert_eq!(tap, [Input::Move { x: 105, y: 95 }, Input::Click]);
        // Resting there skips, and lifting only ends that.
        g.touch(touch(Phase::Down, 0, 105.0, 95.0), 100, &game);
        assert_eq!(g.tick(600), Some(Input::Skip(true)));
        let up = g.touch(touch(Phase::Up, 0, 105.0, 105.0), 900, &game);
        assert_eq!(up, [Input::Skip(false)]);
        // Sliding onto it from the text means nothing.
        g.touch(touch(Phase::Down, 0, 105.0, 60.0), 1000, &game);
        g.touch(touch(Phase::Move, 0, 105.0, 105.0), 1100, &game);
        let up = g.touch(touch(Phase::Up, 0, 105.0, 105.0), 1200, &game);
        assert_eq!(up, []);
        // The button itself still works.
        let place = Input::Move { x: 105, y: 105 };
        let down = g.touch(touch(Phase::Down, 0, 105.0, 105.0), 2000, &game);
        assert_eq!(down, [place, Input::MouseDown]);
        let up = g.touch(touch(Phase::Up, 0, 105.0, 105.0), 2050, &game);
        assert_eq!(up, [place, Input::Click]);
    }

    #[test]
    fn buttons() {
        let game = game(&[Rect::new(100, 100, 20, 10), Rect::new(100, 120, 20, 10)]);
        let mut g = Gestures::default();
        // Just beside the first one.
        let first = Input::Move { x: 100, y: 105 };
        let down = g.touch(touch(Phase::Down, 0, 85.0, 105.0), 0, &game);
        assert_eq!(down, [first, Input::MouseDown]);
        assert_eq!(g.next_tick(), None);
        // Slide to the second one.
        let second = Input::Move { x: 110, y: 125 };
        let slide = g.touch(touch(Phase::Move, 0, 110.0, 125.0), 50, &game);
        assert_eq!(slide, [second]);
        let up = g.touch(touch(Phase::Up, 0, 110.0, 125.0), 60, &game);
        assert_eq!(up, [second, Input::Click]);
        // Slide off to choose nothing.
        g.touch(touch(Phase::Down, 0, 110.0, 125.0), 100, &game);
        g.touch(touch(Phase::Move, 0, 110.0, 300.0), 150, &game);
        assert_eq!(g.touch(touch(Phase::Up, 0, 110.0, 300.0), 160, &game), []);
        // Far away is beside the buttons.
        g.touch(touch(Phase::Down, 0, 10.0, 10.0), 200, &game);
        let up = g.touch(touch(Phase::Up, 0, 10.0, 10.0), 210, &game);
        assert_eq!(up, [Input::Move { x: 10, y: 10 }, Input::Click]);
    }
}
