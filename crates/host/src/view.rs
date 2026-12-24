// SPDX-License-Identifier: GPL-2.0-or-later

//! Fitting the game's picture into the window.

use nscript_render::{Surface, resize};

/// Where the picture is in the window: as large as fits, in the middle, in its own shape.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct View {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl View {
    pub fn new(game: (u32, u32), window: (u32, u32)) -> Self {
        let [gw, gh, ww, wh] = [game.0, game.1, window.0, window.1].map(|n| u64::from(n.max(1)));
        let (width, height) = if ww * gh > wh * gw {
            ((wh * gw / gh).max(1), wh)
        } else {
            (ww, (ww * gh / gw).max(1))
        };
        Self {
            x: ((ww - width) / 2) as u32,
            y: ((wh - height) / 2) as u32,
            width: width as u32,
            height: height as u32,
        }
    }

    /// The game pixel under a window pixel. It can be outside the picture.
    pub fn to_game(self, game: (u32, u32), x: f64, y: f64) -> (i32, i32) {
        let scale = |at: f64, start: u32, size: u32, game: u32| {
            ((at - f64::from(start)) * f64::from(game) / f64::from(size)).floor() as i32
        };
        (
            scale(x, self.x, self.width, game.0),
            scale(y, self.y, self.height, game.1),
        )
    }

    /// The window pixel in the middle of a game pixel.
    pub fn to_window(self, game: (u32, u32), x: i32, y: i32) -> (f64, f64) {
        let scale = |at: i32, start: u32, size: u32, game: u32| {
            f64::from(start) + (f64::from(at) + 0.5) * f64::from(size) / f64::from(game.max(1))
        };
        (
            scale(x, self.x, self.width, game.0),
            scale(y, self.y, self.height, game.1),
        )
    }

    /// Draws the picture into a window of the given width, with black around it.
    pub fn draw(self, picture: &Surface, window: &mut [u32], window_width: u32) {
        let resized;
        let picture = if (picture.width(), picture.height()) == (self.width, self.height) {
            picture
        } else {
            resized = resize(picture, self.width, self.height);
            &resized
        };
        window.fill(0);
        let rows = window
            .chunks_exact_mut(window_width as usize)
            .skip(self.y as usize);
        let (start, width) = (self.x as usize, self.width as usize);
        for (row, line) in rows.zip(picture.pixels().chunks_exact(width)) {
            for (out, pixel) in row[start..start + width].iter_mut().zip(line) {
                // The highest byte must be 0 on some systems.
                *out = pixel & 0x00ff_ffff;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_shape() {
        let view = View::new((640, 480), (1920, 1080));
        assert_eq!(
            view,
            View {
                x: 240,
                y: 0,
                width: 1440,
                height: 1080
            }
        );
        assert_eq!(view.to_game((640, 480), 240.0, 0.0), (0, 0));
        assert_eq!(view.to_game((640, 480), 1679.0, 1079.0), (639, 479));
        assert_eq!(view.to_game((640, 480), 0.0, 540.0), (-107, 240));
        assert_eq!(View::new((640, 480), (640, 960)).y, 240);
        let (x, y) = view.to_window((640, 480), 100, 50);
        assert_eq!(view.to_game((640, 480), x, y), (100, 50));
    }

    #[test]
    fn draws_inside_the_window() {
        let picture = Surface::new(2, 2, 0xff12_3456);
        let mut window = vec![1; 4 * 2];
        View::new((2, 2), (4, 2)).draw(&picture, &mut window, 4);
        assert_eq!(
            window,
            [0, 0x12_3456, 0x12_3456, 0, 0, 0x12_3456, 0x12_3456, 0]
        );
        let mut window = vec![1; 3 * 4];
        View::new((2, 2), (3, 4)).draw(&picture, &mut window, 3);
        assert_eq!(window.iter().filter(|&&p| p != 0).count(), 9);
    }
}
