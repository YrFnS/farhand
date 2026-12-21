//! The full-screen pattern. Every click draws the next picture.

use std::num::NonZeroU32;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

use softbuffer::{Context, Surface};
use winit::application::ApplicationHandler;
use winit::event::{ElementState, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::{Key, NamedKey};
use winit::window::{Fullscreen, Window, WindowId};

use crate::Result;
use crate::tap::Taps;

/// Blocks this big keep the picture cheap enough to settle in a few frames
/// and still dear enough that a change stands out.
const BLOCK: u32 = 24;

type Picture = Surface<Rc<Window>, Rc<Window>>;

struct Flash {
    taps: Arc<Taps>,
    clicks: u32,
    shown: Option<(Rc<Window>, Picture)>,
    failed: Option<String>,
}

pub fn run(taps: Arc<Taps>) -> Result<()> {
    let mut flash = Flash {
        taps,
        clicks: 0,
        shown: None,
        failed: None,
    };
    EventLoop::new()?.run_app(&mut flash)?;
    match flash.failed {
        Some(error) => Err(error.into()),
        None => Ok(()),
    }
}

/// A grey for one block, different for every picture.
fn grey(picture: u32, column: u32, row: u32) -> u32 {
    let mut x = picture.wrapping_mul(0x9E37_79B9) ^ (column << 16) ^ row;
    x = (x ^ (x >> 15)).wrapping_mul(0x85EB_CA6B);
    x = (x ^ (x >> 13)).wrapping_mul(0xC2B2_AE35);
    let level = 40 + (x >> 24) * 176 / 256;
    level << 16 | level << 8 | level
}

impl Flash {
    fn open(&mut self, events: &ActiveEventLoop) -> Result<()> {
        let window = Rc::new(
            events.create_window(
                Window::default_attributes()
                    .with_title("Phase 0 speed test (Esc closes it)")
                    .with_fullscreen(Some(Fullscreen::Borderless(events.primary_monitor()))),
            )?,
        );
        let context = Context::new(window.clone()).map_err(|e| e.to_string())?;
        let surface = Surface::new(&context, window.clone()).map_err(|e| e.to_string())?;
        window.request_redraw();
        self.shown = Some((window, surface));
        Ok(())
    }

    fn draw(&mut self) -> Result<()> {
        let Some((window, surface)) = &mut self.shown else {
            return Ok(());
        };
        let size = window.inner_size();
        let (Some(width), Some(height)) =
            (NonZeroU32::new(size.width), NonZeroU32::new(size.height))
        else {
            return Ok(());
        };
        surface.resize(width, height).map_err(|e| e.to_string())?;
        let mut pixels = surface.buffer_mut().map_err(|e| e.to_string())?;
        for (y, line) in pixels.chunks_exact_mut(size.width as usize).enumerate() {
            for (column, block) in line.chunks_mut(BLOCK as usize).enumerate() {
                block.fill(grey(self.clicks, column as u32, y as u32 / BLOCK));
            }
        }
        window.pre_present_notify();
        pixels.present().map_err(|e| e.to_string())?;
        Ok(())
    }

    fn stop_on(&mut self, events: &ActiveEventLoop, result: Result<()>) {
        if let Err(error) = result {
            self.failed = Some(format!("the test window failed: {error}"));
            events.exit();
        }
    }
}

impl ApplicationHandler for Flash {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        if self.shown.is_none() {
            let opened = self.open(events);
            self.stop_on(events, opened);
        }
    }

    fn window_event(&mut self, events: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                ..
            } => {
                self.taps.clicked(Instant::now());
                self.clicks += 1;
                let drawn = self.draw();
                self.taps.drawn(Instant::now());
                self.stop_on(events, drawn);
            }
            WindowEvent::RedrawRequested => {
                let drawn = self.draw();
                self.stop_on(events, drawn);
            }
            WindowEvent::Resized(_) => {
                if let Some((window, _)) = &self.shown {
                    window.request_redraw();
                }
            }
            WindowEvent::KeyboardInput { event, .. }
                if event.logical_key == Key::Named(NamedKey::Escape) =>
            {
                events.exit();
            }
            WindowEvent::CloseRequested => events.exit(),
            _ => {}
        }
    }
}
