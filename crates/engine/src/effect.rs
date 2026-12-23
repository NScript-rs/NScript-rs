// SPDX-License-Identifier: GPL-2.0-or-later

//! Screen effects while they run.

use std::collections::HashMap;

use nscript_render::{Mask, PluginEffect, Quake, Surface, Transition, TransitionKind};
use nscript_script::ArgValue;

/// An effect as a command names it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Effect {
    pub number: i32,
    pub duration: i32,
    pub mask: Option<Vec<u8>>,
}

/// The effects that `effect` defines.
#[derive(Clone, Debug, Default)]
pub(crate) struct Effects(HashMap<i32, Effect>);

impl Effects {
    pub fn define(&mut self, id: i32, effect: Effect) {
        // The first definition wins, as in ONScripter.
        self.0.entry(id).or_insert(effect);
    }

    /// The effect that an argument stands for. An undefined number is drawn at once.
    pub fn resolve(&self, arg: Option<&ArgValue>) -> Effect {
        let Some(ArgValue::Effect {
            number,
            duration,
            mask,
        }) = arg
        else {
            return Effect::default();
        };
        match duration {
            Some(duration) => Effect {
                number: *number,
                duration: *duration,
                mask: mask.clone(),
            },
            None if matches!(number, 0 | 1) => Effect {
                number: *number,
                ..Effect::default()
            },
            None => self.0.get(number).cloned().unwrap_or(Effect {
                number: 1,
                ..Effect::default()
            }),
        }
    }
}

#[derive(Clone, Debug)]
enum Kind {
    Transition(TransitionKind, Option<Surface>),
    Quake(Quake, i32),
    Plugin(Box<PluginEffect>),
}

/// An effect that is on the screen.
#[derive(Clone, Debug)]
pub(crate) struct Running {
    kind: Kind,
    from: Surface,
    to: Surface,
    start: u64,
    duration: u32,
}

impl Running {
    /// A change from one picture to another. Unknown numbers, such as 99 for a DLL, are a
    /// crossfade.
    pub fn transition(
        number: i32,
        mask: Option<Surface>,
        from: Surface,
        to: Surface,
        start: u64,
        duration: u32,
    ) -> Self {
        let kind = u32::try_from(number)
            .ok()
            .and_then(TransitionKind::from_number);
        Self::new(
            Kind::Transition(kind.unwrap_or(TransitionKind::Crossfade), mask),
            from,
            to,
            start,
            duration,
        )
    }

    /// A change by a plug-in, for effect 99.
    pub fn plugin(
        plugin: PluginEffect,
        from: Surface,
        to: Surface,
        start: u64,
        duration: u32,
    ) -> Self {
        Self::new(Kind::Plugin(Box::new(plugin)), from, to, start, duration)
    }

    fn new(kind: Kind, from: Surface, to: Surface, start: u64, duration: u32) -> Self {
        Self {
            kind,
            from,
            to,
            start,
            duration,
        }
    }

    /// A shake of the present picture.
    pub fn quake(
        quake: Quake,
        amplitude: i32,
        picture: Surface,
        start: u64,
        duration: i32,
    ) -> Self {
        let duration = duration.max(amplitude.saturating_mul(4)).max(0) as u32;
        Self {
            kind: Kind::Quake(quake, amplitude),
            from: Surface::new(0, 0, 0),
            to: picture,
            start,
            duration,
        }
    }

    /// Makes the next frame the last one.
    pub fn finish(&mut self) {
        self.duration = 0;
    }

    /// Draws the frame for `now`. Returns whether it was the last one.
    pub fn draw(&mut self, screen: &mut Surface, now: u64, random: impl FnMut() -> u32) -> bool {
        let elapsed = u32::try_from(now.saturating_sub(self.start)).unwrap_or(u32::MAX);
        match &mut self.kind {
            Kind::Transition(kind, mask) => {
                let transition = Transition {
                    kind: *kind,
                    mask: mask.as_ref().map(Mask),
                    area: screen.rect(),
                };
                transition.draw(screen, &self.from, &self.to, elapsed, self.duration);
            }
            Kind::Quake(quake, amplitude) => {
                quake.draw(screen, &self.to, *amplitude, elapsed, self.duration, random);
            }
            Kind::Plugin(plugin) => {
                plugin.draw(screen, &self.from, &self.to, elapsed, self.duration);
            }
        }
        elapsed >= self.duration
            || matches!(self.kind, Kind::Transition(TransitionKind::Instant, _))
    }
}
