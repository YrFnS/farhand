//! Draws without a graphics card. Each window pixel takes the nearest place
//! in the picture's colour and a mix of four in its brightness, and the rows
//! are shared out between a few threads.

use std::num::NonZeroU32;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;

use farhand_platform::Frame;
use winit::window::Window;

use super::paint::{Layer, Place};
use super::rows::{Picture, Room, blend};
use crate::lang::tr;

pub struct Soft {
    surface: softbuffer::Surface<Arc<Window>, Arc<Window>>,
    /// Kept to draw it again when only the window or the overlay changed.
    frame: Option<Frame>,
    threads: usize,
}

fn failed(error: softbuffer::SoftBufferError) -> String {
    tr!("The window can't be drawn: {why}", why = error)
}

impl Soft {
    /// On the window's thread. After that it works on any one thread.
    pub fn new(window: &Arc<Window>) -> Result<Self, String> {
        let context = softbuffer::Context::new(Arc::clone(window)).map_err(failed)?;
        let surface = softbuffer::Surface::new(&context, Arc::clone(window)).map_err(failed)?;
        let threads = thread::available_parallelism().map_or(1, |n| (n.get() / 2).clamp(1, 4));
        Ok(Self {
            surface,
            frame: None,
            threads,
        })
    }

    pub fn blank(&mut self) {
        self.frame = None;
    }

    pub fn draw(
        &mut self,
        frame: Option<Frame>,
        place: Place,
        layer: &Mutex<Layer>,
    ) -> Result<bool, String> {
        if frame.is_some() {
            self.frame = frame;
        }
        let (width, height) = place.window;
        let (Some(w), Some(h)) = (NonZeroU32::new(width), NonZeroU32::new(height)) else {
            return Ok(false);
        };
        self.surface.resize(w, h).map_err(failed)?;
        let mut buffer = self.surface.buffer_mut().map_err(failed)?;
        let work = self.frame.as_ref();
        let work = work.map(|frame| Picture::new(frame, place)).transpose()?;
        let layer = layer.lock().unwrap_or_else(PoisonError::into_inner);
        let over = (layer.size == place.window).then_some(&*layer);

        let width = width as usize;
        let share = (height as usize).div_ceil(self.threads);
        thread::scope(|scope| {
            for (n, rows) in buffer.chunks_mut(width * share).enumerate() {
                let work = &work;
                scope.spawn(move || {
                    let mut room = Room::default();
                    for (row, out) in rows.chunks_mut(width).enumerate() {
                        let y = n * share + row;
                        match work {
                            Some(picture) => picture.row(y, &mut room, out),
                            None => out.fill(0),
                        }
                        if let Some(layer) = over.filter(|layer| layer.rows[y]) {
                            blend(out, &layer.pixels[y * width * 4..][..width * 4]);
                        }
                    }
                });
            }
        });
        drop(layer);
        buffer.present().map_err(failed)?;
        Ok(true)
    }
}
