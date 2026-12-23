// SPDX-License-Identifier: GPL-2.0-or-later

//! Random inputs for comparing the fast drawing code with simple versions of it.

use crate::{Rect, Surface};

pub(crate) struct Random(pub u64);

impl Random {
    pub fn next(&mut self) -> u32 {
        self.0 = self
            .0
            .wrapping_mul(0x5851_f42d_4c95_7f2d)
            .wrapping_add(0x1405_7b7e_f767_814f);
        (self.0 >> 32) as u32
    }

    pub fn below(&mut self, limit: u32) -> u32 {
        self.next() % limit
    }

    pub fn pick<T: Copy>(&mut self, values: &[T]) -> T {
        values[self.below(values.len() as u32) as usize]
    }

    /// A side of a surface: often 0, 1 or small.
    pub fn side(&mut self) -> u32 {
        match self.below(8) {
            0 => self.below(2),
            1 => self.below(200),
            _ => self.below(40),
        }
    }

    /// Every byte takes every value, with the ends more often.
    pub fn pixel(&mut self) -> u32 {
        let bytes = std::array::from_fn(|_| match self.below(6) {
            0 => 0,
            1 => 255,
            _ => self.next() as u8,
        });
        u32::from_le_bytes(bytes)
    }

    pub fn surface(&mut self, width: u32, height: u32) -> Surface {
        let pixels = (0..width * height).map(|_| self.pixel()).collect();
        Surface::from_pixels(width, height, pixels).unwrap()
    }

    /// A rectangle around an area of `width` by `height`, sometimes far outside.
    pub fn rect(&mut self, width: u32, height: u32) -> Rect {
        let mut value = |side: u32| match self.below(12) {
            0 => i32::MIN,
            1 => i32::MAX,
            _ => self.below(2 * side + 9) as i32 - side as i32 / 2 - 4,
        };
        Rect::new(value(width), value(height), value(width), value(height))
    }
}
