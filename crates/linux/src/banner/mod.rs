//! A strip at the top of every screen, above all windows, full-screen ones
//! too. It never takes the keyboard.
//!
//! Layer shell is made for this, and Hyprland, Sway and KDE have it. What is
//! on the strip is drawn by whoever opened it.

mod panel;

use std::io::{PipeWriter, Write, pipe};
use std::os::fd::{AsFd, OwnedFd};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Mutex, PoisonError};
use std::thread::{Builder, JoinHandle};

use farhand_platform::{Error, Result};
use wayland_client::protocol::wl_compositor::WlCompositor;

use crate::outputs::Outputs;
use crate::place::Place;
use crate::wire::{Link, Woke, lacking};
use panel::{Desk, Painted, Panels};

/// What happened on the strip. Places are in its own units, not pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BannerEvent {
    /// How many pixels a unit should have from now on. Always the first.
    Scale(u32),
    Pointer(f32, f32),
    /// The main button, where the pointer was last.
    Button(bool),
    Left,
}

/// A finished picture for the strip, four bytes a pixel: blue, green, red,
/// alpha, with the colours already multiplied by it. Its size is a multiple
/// of `scale`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BannerPicture {
    pub width: u32,
    pub height: u32,
    pub scale: u32,
    pub pixels: Vec<u8>,
}

/// The strip goes when this is dropped.
pub struct Banner {
    pictures: Mutex<Sender<BannerPicture>>,
    /// Closing it ends the thread, and a byte in it says that there is a new
    /// picture.
    wake: Mutex<Option<PipeWriter>>,
    thread: Option<JoinHandle<()>>,
}

pub type OnBanner = Box<dyn Fn(BannerEvent) + Send>;

impl Banner {
    /// `name` is for the person's own rules in the desktop's settings.
    /// `on_event` is called from another thread.
    pub(crate) fn open(place: &Place, name: &str, on_event: OnBanner) -> Result<Self> {
        let mut link = Link::open(place, Desk::new(on_event))?;
        let panels = Panels::open(&mut link, name)?;
        let failed = |e: std::io::Error| Error::Failed(format!("The strip can't start: {e}."));
        let (woken, wake) = pipe().map_err(failed)?;
        let (pictures, received) = channel();
        let worker = Worker {
            link,
            panels,
            outputs: Outputs::default(),
            pictures: received,
            woken: woken.into(),
        };
        let thread = Builder::new()
            .name("banner".into())
            .spawn(move || {
                // Without the desktop there is nothing to show it on.
                _ = worker.run();
            })
            .map_err(failed)?;
        Ok(Self {
            pictures: Mutex::new(pictures),
            wake: Mutex::new(Some(wake)),
            thread: Some(thread),
        })
    }

    pub fn show(&self, picture: BannerPicture) {
        // Both fail only once the desktop has ended.
        _ = self
            .pictures
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .send(picture);
        let mut wake = self.wake.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(wake) = wake.as_mut() {
            _ = wake.write_all(&[1]);
        }
    }
}

impl Drop for Banner {
    fn drop(&mut self) {
        *self.wake.lock().unwrap_or_else(PoisonError::into_inner) = None;
        if let Some(thread) = self.thread.take() {
            _ = thread.join();
        }
    }
}

struct Worker {
    link: Link<Desk>,
    panels: Panels,
    outputs: Outputs,
    pictures: Receiver<BannerPicture>,
    woken: OwnedFd,
}

impl Worker {
    fn run(mut self) -> Result<()> {
        loop {
            let outputs = self.outputs.refresh(&mut self.link)?;
            self.panels.keep(&mut self.link, outputs);
            if matches!(self.link.step(None, Some(self.woken.as_fd()))?, Woke::Other) {
                let mut byte = [0; 64];
                match rustix::io::read(&self.woken, &mut byte) {
                    // The strip isn't wanted any more.
                    Ok(0) | Err(_) => return Ok(()),
                    Ok(_) => {}
                }
                // Only the newest is of interest.
                if let Some(picture) = self.pictures.try_iter().last() {
                    let painted = Painted::new(&self.link, &picture)?;
                    self.panels.paint(&self.link, painted);
                }
            }
        }
    }
}

fn compositor(link: &Link<Desk>) -> Result<WlCompositor> {
    link.bind(4).ok_or_else(|| lacking("show its strip"))
}

#[cfg(test)]
#[path = "../banner_tests.rs"]
mod tests;
