//! The strip above all windows: drawn here, shown by the desktop itself.

use std::rc::Rc;

use farhand_linux::{Banner, BannerEvent, BannerPicture};
use slint::platform::software_renderer::{
    MinimalSoftwareWindow, PremultipliedRgbaColor, RepaintBufferType,
};
use slint::platform::{PointerEventButton, WindowEvent};
use slint::{ComponentHandle, LogicalPosition, PhysicalSize};

use super::post;
use crate::{Strip, backend, shell};

pub struct Above {
    banner: Banner,
    window: Rc<MinimalSoftwareWindow>,
    /// 0 until the desktop has said it.
    scale: u32,
    pointer: LogicalPosition,
}

impl Above {
    pub fn open() -> Result<(Self, Strip), String> {
        let banner = backend::banner(Box::new(|event| {
            post(move |app| app.hosting.strip_event(event));
        }))
        .map_err(|error| error.to_string())?;
        let made = shell::overlay(Strip::new).and_then(|(window, ui)| {
            ui.set_bare(true);
            ui.show()?;
            Ok((window, ui))
        });
        let (window, ui) = made.map_err(|error| error.to_string())?;
        let above = Self {
            banner,
            window,
            scale: 0,
            pointer: LogicalPosition::default(),
        };
        Ok((above, ui))
    }

    pub fn event(&mut self, event: BannerEvent) {
        let button = PointerEventButton::Left;
        let event = match event {
            BannerEvent::Scale(scale) => {
                self.scale = scale;
                let scale_factor = scale as f32;
                WindowEvent::ScaleFactorChanged { scale_factor }
            }
            BannerEvent::Pointer(x, y) => {
                self.pointer = LogicalPosition::new(x, y);
                let position = self.pointer;
                WindowEvent::PointerMoved { position }
            }
            BannerEvent::Button(down) => {
                let position = self.pointer;
                if down {
                    WindowEvent::PointerPressed { position, button }
                } else {
                    WindowEvent::PointerReleased { position, button }
                }
            }
            BannerEvent::Left => WindowEvent::PointerExited,
        };
        self.window.dispatch_event(event);
    }

    pub fn draw(&self, ui: &Strip) {
        if self.scale == 0 {
            return;
        }
        // The text decides how wide it is.
        let size = PhysicalSize::new(
            ui.get_wide().ceil() as u32 * self.scale,
            ui.get_high().ceil() as u32 * self.scale,
        );
        if self.window.size() != size {
            self.window.set_size(size);
            self.window.request_redraw();
        }
        self.window.draw_if_needed(|renderer| {
            let count = size.width as usize * size.height as usize;
            let mut pixels = vec![PremultipliedRgbaColor::default(); count];
            // Every picture starts empty, so all of it is drawn each time.
            renderer.set_repaint_buffer_type(RepaintBufferType::NewBuffer);
            renderer.render(&mut pixels, size.width as usize);
            let bytes = pixels
                .iter()
                .flat_map(|p| [p.blue, p.green, p.red, p.alpha]);
            self.banner.show(BannerPicture {
                width: size.width,
                height: size.height,
                scale: self.scale,
                pixels: bytes.collect(),
            });
        });
    }
}
