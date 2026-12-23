// SPDX-License-Identifier: GPL-2.0-or-later
// Ported from ONScripter-EN (ONScripterLabel_effect.cpp), Copyright (c) 2001-2009 Ogapee. All
// rights reserved. Copyright (c) 2008-2011 "Uncle" Mion Sonozaki.

//! Effect 99: ONScripter-EN's replacements for NScripter's effect plug-ins.

use crate::{Surface, breakup::Breakup, cascade::Cascade, trig::Whirl};

/// A plug-in transition such as `breakup.dll/urb`. Make one for each screen size; it may be
/// used for one transition after another.
///
/// It draws on a [`Surface`] only. Another canvas can take the finished picture with
/// [`Canvas::put`](crate::Canvas::put).
#[derive(Debug, Clone)]
pub struct PluginEffect {
    width: u32,
    height: u32,
    kind: Kind,
}

#[derive(Debug, Clone)]
enum Kind {
    Breakup(Breakup),
    Cascade(Cascade),
    Trvswave,
    Whirl(Whirl),
}

impl PluginEffect {
    /// Reads the string of an effect 99, the plug-in's name and parameters after a `/`.
    ///
    /// `None` for a plug-in that is not known. ONScripter crossfades then.
    pub fn parse(string: &[u8], width: u32, height: u32) -> Option<Self> {
        let slash = string.iter().position(|&c| c == b'/');
        let params = slash.map_or(&[][..], |at| &string[at + 1..]);
        let kind = if string.starts_with(b"cascade.dll") {
            Kind::Cascade(Cascade::new(params))
        } else if string.starts_with(b"whirl.dll") {
            Kind::Whirl(Whirl::new(params))
        } else if string.starts_with(b"trvswave.dll") {
            Kind::Trvswave
        } else if string.starts_with(b"breakup.dll") {
            Kind::Breakup(Breakup::new(params))
        } else {
            return None;
        };
        Some(Self {
            width,
            height,
            kind,
        })
    }

    /// Draws the whole frame at `elapsed` of `duration` milliseconds, going from the picture
    /// `from` to `to`. What `screen` held before does not matter.
    ///
    /// From `duration` on the frame is `to`, and so it is if any of the three surfaces does not
    /// have the size given to [`PluginEffect::parse`].
    pub fn draw(
        &mut self,
        screen: &mut Surface,
        from: &Surface,
        to: &Surface,
        elapsed: u32,
        duration: u32,
    ) {
        let size = |s: &Surface| (s.width(), s.height()) == (self.width, self.height);
        if elapsed >= duration || !(size(screen) && size(from) && size(to)) {
            screen.copy_from(to, to.rect(), 0, 0, screen.rect());
            return;
        }
        if self.width == 0 || self.height == 0 {
            return;
        }
        let time = Time {
            elapsed: elapsed.into(),
            duration: duration.into(),
        };
        match &mut self.kind {
            Kind::Breakup(breakup) => breakup.draw(screen, from, to, time),
            Kind::Cascade(cascade) => cascade.draw(screen, from, to, time),
            Kind::Trvswave => crate::trig::trvswave(screen, from, to, time),
            Kind::Whirl(whirl) => whirl.draw(screen, from, to, time),
        }
    }
}

/// How far an effect is. `elapsed` is less than `duration`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Time {
    pub elapsed: u64,
    pub duration: u64,
}

impl Time {
    /// How far along `span` the effect is, rounded down.
    pub fn at(self, span: u64) -> u64 {
        span * self.elapsed / self.duration
    }
}

/// `b` over `a` with `alpha` from 1 to 256, as ONScripter's `BLEND_PIXEL_MASK` computes it for
/// these effects, including its wrapping arithmetic.
pub(crate) fn mix(a: u32, b: u32, alpha: u32) -> u32 {
    let channels = |mask: u32| {
        let base = a & mask;
        let step = (b & mask).wrapping_sub(base).wrapping_mul(alpha) >> 8;
        base.wrapping_add(step) & mask
    };
    0xff00_0000 | channels(0x00ff_00ff) | channels(0x0000_ff00)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Random;

    const STRINGS: [&[u8]; 14] = [
        b"breakup.dll/",
        b"breakup.dll/u",
        b"breakup.dll/urb",
        b"breakup.dll/llB",
        b"breakup.dll/lrP",
        b"cascade.dll/l",
        b"cascade.dll/r",
        b"cascade.dll/u",
        b"cascade.dll/di",
        b"cascade.dll/lx",
        b"trvswave.dll/h",
        b"whirl.dll/r",
        b"whirl.dll/llb",
        b"whirl.dll",
    ];

    #[test]
    fn unknown_plugins() {
        for string in [
            &b""[..],
            b"/",
            b"snow.dll",
            b"Whirl.dll/l",
            b"dll\\whirl.dll",
        ] {
            assert!(PluginEffect::parse(string, 4, 4).is_none());
        }
    }

    #[test]
    fn any_size_and_time() {
        let mut random = Random(5);
        for string in STRINGS {
            for _ in 0..12 {
                let (w, h) = (random.side(), random.side());
                let mut effect = PluginEffect::parse(string, w, h).unwrap();
                let (from, to) = (random.surface(w, h), random.surface(w, h));
                let mut screen = random.surface(w, h);
                let duration = random.pick(&[0, 1, 2, 7, 1000, u32::MAX]);
                for elapsed in [0, 1, duration / 3, duration / 2, duration.saturating_sub(1)] {
                    effect.draw(&mut screen, &from, &to, elapsed, duration);
                }
                effect.draw(&mut screen, &from, &to, duration, duration);
                assert_eq!(screen, to);
                // Surfaces of another size only get the second picture.
                let mut other = random.surface(w + 1, h);
                effect.draw(&mut other, &from, &to, 0, 100);
                assert_eq!(other.span(0, 0, 0), to.span(0, 0, 0));
            }
        }
    }

    #[test]
    fn long_thin_screens() {
        for (w, h) in [(5000, 1), (1, 5000)] {
            let (from, to) = (Surface::new(w, h, 1), Surface::new(w, h, 2));
            for string in STRINGS {
                let mut effect = PluginEffect::parse(string, w, h).unwrap();
                effect.draw(&mut from.clone(), &from, &to, 1, 3);
            }
        }
    }

    #[test]
    fn mixing_is_bit_exact() {
        assert_eq!(mix(0x0000_0000, 0x00ff_ffff, 256), 0xffff_ffff);
        assert_eq!(mix(0x00ff_ffff, 0, 256), 0xff00_0000);
        assert_eq!(mix(0x00ff_ffff, 0x00ff_ffff, 1), 0xffff_ffff);
        assert_eq!(mix(0x0010_2030, 0x0030_2010, 128), 0xff20_2020);
        // The wrapped difference of blue borrows from red.
        assert_eq!(mix(0x0000_00ff, 0, 1), 0xff00_00fe);
    }
}
