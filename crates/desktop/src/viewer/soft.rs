//! Draws without a graphics card. Each window pixel takes the nearest place
//! in the picture's colour and a mix of four in its brightness, and the rows
//! are shared out between a few threads.

use std::num::NonZeroU32;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;

use farhand_platform::{Frame, PixelFormat};
use winit::window::Window;

use super::paint::{Layer, Place};
use super::planes::{PlaneBytes, planes};

pub struct Soft {
    surface: softbuffer::Surface<Arc<Window>, Arc<Window>>,
    /// Kept to draw it again when only the window or the overlay changed.
    frame: Option<Frame>,
    threads: usize,
}

fn failed(error: softbuffer::SoftBufferError) -> String {
    format!("The window can't be drawn: {error}")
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
        let sources = self.frame.as_ref().map(planes).transpose()?;
        let size = self.frame.as_ref().map(|frame| (frame.width, frame.height));
        let work = sources.zip(size).map(|((format, planes), size)| Picture {
            format,
            planes,
            columns: spots(place.picture.x, place.picture.w, width, size.0),
            rows: spots(place.picture.y, place.picture.h, height, size.1),
        });
        let layer = layer.lock().unwrap_or_else(PoisonError::into_inner);
        let over = (layer.size == place.window).then_some(&*layer);

        let width = width as usize;
        let share = (height as usize).div_ceil(self.threads);
        thread::scope(|scope| {
            for (n, rows) in buffer.chunks_mut(width * share).enumerate() {
                let work = &work;
                scope.spawn(move || {
                    for (row, out) in rows.chunks_mut(width).enumerate() {
                        let y = n * share + row;
                        match work {
                            Some(picture) => picture.row(y, out),
                            None => out.fill(0),
                        }
                        if let Some(layer) = over {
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

/// Where in the picture each window pixel along one side falls: the first of
/// two neighbours, and how much of the second, out of 256.
fn spots(start: f32, size: f32, window: u32, picture: u32) -> Vec<Option<(usize, u32)>> {
    let last = picture.saturating_sub(1);
    (0..window)
        .map(|n| {
            let part = (n as f32 + 0.5 - start) / size;
            if !(0.0..1.0).contains(&part) {
                return None;
            }
            let place = (part * picture as f32 - 0.5).clamp(0.0, last as f32);
            Some((place as usize, (place.fract() * 256.0) as u32))
        })
        .collect()
}

struct Picture<'a> {
    format: PixelFormat,
    planes: Vec<PlaneBytes<'a>>,
    columns: Vec<Option<(usize, u32)>>,
    rows: Vec<Option<(usize, u32)>>,
}

impl Picture<'_> {
    fn row(&self, y: usize, out: &mut [u32]) {
        let Some((top, down)) = self.rows[y] else {
            out.fill(0);
            return;
        };
        let line = |plane: &PlaneBytes<'_>, row: usize| plane.stride * row;
        let luma = &self.planes[0];
        let upper = &luma.bytes[line(luma, top)..];
        // The last row has none below it.
        let lower = luma.bytes.get(line(luma, top + usize::from(down > 0))..);
        let lower = lower.unwrap_or(upper);
        let split = self.format == PixelFormat::I420;
        let u = &self.planes[1].bytes[line(&self.planes[1], top / 2)..];
        let v = if split {
            &self.planes[2].bytes[line(&self.planes[2], top / 2)..]
        } else {
            &u[1..]
        };
        let pace = if split { 1 } else { 2 };
        for (out, column) in out.iter_mut().zip(&self.columns) {
            let Some((left, right)) = *column else {
                *out = 0;
                continue;
            };
            let next = left + usize::from(right > 0);
            let mix =
                |line: &[u8]| u32::from(line[left]) * (256 - right) + u32::from(line[next]) * right;
            let luma = (mix(upper) * (256 - down) + mix(lower) * down) >> 16;
            let place = left / 2 * pace;
            *out = rgb(luma as i32, u[place].into(), v[place].into());
        }
    }
}

/// BT.709, limited range, to 0x00RRGGBB.
fn rgb(y: i32, u: i32, v: i32) -> u32 {
    let y = (y - 16) * 76_309 + 32_768;
    let (u, v) = (u - 128, v - 128);
    let part = |value: i32| (value >> 16).clamp(0, 255) as u32;
    part(y + v * 117_489) << 16 | part(y - u * 13_975 - v * 34_925) << 8 | part(y + u * 138_438)
}

/// Puts one row of the overlay over one of the window.
fn blend(out: &mut [u32], over: &[u8]) {
    for (out, over) in out.iter_mut().zip(over.chunks_exact(4)) {
        let rest = 255 - u32::from(over[3]);
        if rest == 255 {
            continue;
        }
        let part = |shift: u32, over: u8| {
            let under = *out >> shift & 0xFF;
            ((under * rest + 127) / 255 + u32::from(over)).min(255) << shift
        };
        *out = part(16, over[0]) | part(8, over[1]) | part(0, over[2]);
    }
}

#[cfg(test)]
#[path = "soft_tests.rs"]
mod tests;
