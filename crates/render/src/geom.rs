// SPDX-License-Identifier: GPL-2.0-or-later

/// A rectangle in pixels. It is empty if `w` or `h` is not positive.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }

    pub const fn is_empty(self) -> bool {
        self.w <= 0 || self.h <= 0
    }

    /// The common area, or `None` if there is none. Never overflows.
    pub fn intersect(self, other: Self) -> Option<Self> {
        let x = self.x.max(other.x);
        let y = self.y.max(other.y);
        let right = self.x.saturating_add(self.w);
        let right = right.min(other.x.saturating_add(other.w));
        let bottom = self.y.saturating_add(self.h);
        let bottom = bottom.min(other.y.saturating_add(other.h));
        (right > x && bottom > y).then(|| Self::new(x, y, right - x, bottom - y))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn intersections() {
        let screen = Rect::new(0, 0, 640, 480);
        assert_eq!(
            Rect::new(-10, 470, 20, 20).intersect(screen),
            Some(Rect::new(0, 470, 10, 10))
        );
        assert_eq!(Rect::new(640, 0, 5, 5).intersect(screen), None);
        assert_eq!(Rect::new(5, 5, 0, 5).intersect(screen), None);
        assert_eq!(Rect::new(5, 5, -3, 5).intersect(screen), None);
        assert_eq!(Rect::new(i32::MAX, 0, i32::MAX, 5).intersect(screen), None);
    }
}
