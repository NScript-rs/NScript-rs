// SPDX-License-Identifier: GPL-2.0-or-later

//! Shows pictures in a window, on the graphics card if there is one.

use std::{error::Error, num::NonZeroU32, sync::Arc};

use nscript_gpu::Screen as CardScreen;
use nscript_host::{View, translate_with};
use nscript_render::{Rect, Surface};
use softbuffer::Context;
use winit::{event_loop::OwnedDisplayHandle, window::Window};

pub struct Screen {
    pub window: Arc<Window>,
    display: OwnedDisplayHandle,
    output: Output,
}

enum Output {
    Card(Box<CardScreen>),
    Memory(softbuffer::Surface<OwnedDisplayHandle, Arc<Window>>),
}

impl Screen {
    /// `use_card` is off if the player does not want the graphics card.
    pub fn new(
        window: Arc<Window>,
        display: OwnedDisplayHandle,
        use_card: bool,
    ) -> Result<Self, Box<dyn Error>> {
        let size = window.inner_size();
        let card = use_card.then(|| {
            // A driver that computes on the processor is slower than the other way.
            CardScreen::new(Arc::clone(&window), size.width, size.height, false)
        });
        let output = match card {
            Some(Ok(screen)) => Output::Card(Box::new(screen)),
            Some(Err(e)) => {
                eprintln!(
                    "{}",
                    translate_with("drawing without a graphics card: {}", e)
                );
                memory(&display, &window)?
            }
            None => memory(&display, &window)?,
        };
        Ok(Self {
            window,
            display,
            output,
        })
    }

    pub fn show(&mut self, picture: &Surface) -> Result<(), Box<dyn Error>> {
        let size = self.window.inner_size();
        let (Some(width), Some(height)) =
            (NonZeroU32::new(size.width), NonZeroU32::new(size.height))
        else {
            // Minimised.
            return Ok(());
        };
        let game = (picture.width(), picture.height());
        let view = View::new(game, (size.width, size.height));
        if let Output::Card(screen) = &mut self.output {
            screen.resize(size.width, size.height);
            let [x, y, w, h] = [view.x, view.y, view.width, view.height].map(|n| n as i32);
            self.window.pre_present_notify();
            match screen.show_surface(picture, Rect::new(x, y, w, h)) {
                Ok(true) => return Ok(()),
                Ok(false) => {
                    self.window.request_redraw();
                    return Ok(());
                }
                Err(e) => eprintln!("{}", translate_with("the graphics card failed: {}", e)),
            }
            self.output = memory(&self.display, &self.window)?;
        }
        if let Output::Memory(screen) = &mut self.output {
            screen.resize(width, height)?;
            let mut buffer = screen.buffer_mut()?;
            view.draw(picture, &mut buffer, size.width);
            self.window.pre_present_notify();
            buffer.present()?;
        }
        Ok(())
    }
}

fn memory(
    display: &OwnedDisplayHandle,
    window: &Arc<Window>,
) -> Result<Output, softbuffer::SoftBufferError> {
    let context = Context::new(display.clone())?;
    let surface = softbuffer::Surface::new(&context, Arc::clone(window))?;
    Ok(Output::Memory(surface))
}
