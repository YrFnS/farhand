//! The buttons and messages over the picture.

use std::rc::Rc;

use slint::platform::software_renderer::{
    MinimalSoftwareWindow, PremultipliedRgbaColor, RepaintBufferType,
};
use slint::platform::{PointerEventButton, WindowEvent};
use slint::{ComponentHandle, LogicalPosition, PhysicalSize, PlatformError};
use winit::event::{ElementState, MouseButton, MouseScrollDelta};

use super::paint::Canvas;
use crate::{ViewerUi, shell};

pub struct Overlay {
    pub ui: ViewerUi,
    window: Rc<MinimalSoftwareWindow>,
    scale: f32,
}

impl Overlay {
    pub fn new() -> Result<Self, PlatformError> {
        let (window, ui) = shell::overlay(ViewerUi::new)?;
        ui.show()?;
        Ok(Self {
            ui,
            window,
            scale: 1.0,
        })
    }

    pub fn resize(&mut self, size: (u32, u32), scale: f32) {
        self.scale = scale;
        self.window.dispatch_event(WindowEvent::ScaleFactorChanged {
            scale_factor: scale,
        });
        self.window.set_size(PhysicalSize::new(size.0, size.1));
        self.window.request_redraw();
    }

    fn place(&self, at: (f32, f32)) -> LogicalPosition {
        LogicalPosition::new(at.0 / self.scale, at.1 / self.scale)
    }

    /// Whether a place in the window is one of ours.
    pub fn hits(&self, at: (f32, f32)) -> bool {
        let place = self.place(at);
        self.ui.invoke_hits(place.x, place.y)
    }

    pub fn moved(&self, at: (f32, f32)) {
        let position = self.place(at);
        self.window
            .dispatch_event(WindowEvent::PointerMoved { position });
    }

    pub fn left(&self) {
        self.window.dispatch_event(WindowEvent::PointerExited);
    }

    pub fn button(&self, at: (f32, f32), button: MouseButton, state: ElementState) {
        let position = self.place(at);
        let button = match button {
            MouseButton::Left => PointerEventButton::Left,
            MouseButton::Right => PointerEventButton::Right,
            MouseButton::Middle => PointerEventButton::Middle,
            MouseButton::Back | MouseButton::Forward | MouseButton::Other(_) => return,
        };
        self.window.dispatch_event(match state {
            ElementState::Pressed => WindowEvent::PointerPressed { position, button },
            ElementState::Released => WindowEvent::PointerReleased { position, button },
        });
    }

    pub fn wheel(&self, at: (f32, f32), delta: MouseScrollDelta) {
        let (delta_x, delta_y) = match delta {
            MouseScrollDelta::LineDelta(x, y) => (x * 60.0, y * 60.0),
            MouseScrollDelta::PixelDelta(by) => {
                (by.x as f32 / self.scale, by.y as f32 / self.scale)
            }
        };
        self.window.dispatch_event(WindowEvent::PointerScrolled {
            position: self.place(at),
            delta_x,
            delta_y,
        });
    }

    /// Draws what changed, if anything did.
    pub fn draw(&self, canvas: &Canvas) {
        self.window.draw_if_needed(|renderer| {
            canvas.draw_layer(|layer| {
                let size = self.window.size();
                let whole = (size.width, size.height);
                let empty = layer.size != whole;
                // Slint counts on what it drew before still being there, also
                // when a screen's scale has changed.
                renderer.set_repaint_buffer_type(if empty {
                    RepaintBufferType::NewBuffer
                } else {
                    RepaintBufferType::ReusedBuffer
                });
                if empty {
                    layer.size = whole;
                    layer.pixels = vec![0; whole.0 as usize * whole.1 as usize * 4];
                    layer.rows = vec![false; whole.1 as usize];
                    layer.touch([0, 0, whole.0, whole.1]);
                }
                let pixels: &mut [PremultipliedRgbaColor] =
                    bytemuck::cast_slice_mut(&mut layer.pixels);
                let region = renderer.render(pixels, whole.0 as usize);
                let (from, size) = (region.bounding_box_origin(), region.bounding_box_size());
                let start = |n: i32| u32::try_from(n).unwrap_or(0);
                let (x, y) = (start(from.x), start(from.y));
                let drawn = layer.rows.iter_mut().zip(pixels.chunks(whole.0 as usize));
                for (used, row) in drawn.skip(y as usize).take(size.height as usize) {
                    *used = row.iter().any(|pixel| pixel.alpha > 0);
                }
                layer.touch([
                    x,
                    y,
                    (x + size.width).min(whole.0),
                    (y + size.height).min(whole.1),
                ]);
            });
        });
    }
}
