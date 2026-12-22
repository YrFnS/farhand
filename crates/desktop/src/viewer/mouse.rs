//! The mouse and the keyboard over a viewer's window: some of it is for the
//! overlay, the rest goes to the host.

use farhand_proto::{InputEvent, Key, PointerButton};
use winit::event::{ElementState, KeyEvent, MouseButton, MouseScrollDelta};
use winit::keyboard::PhysicalKey;

use super::screen::Screen;
use super::twins::Twins;
use crate::input::keys;
use crate::input::router::{Outcome, Press};

#[derive(Default)]
pub struct Mouse {
    pub at: (f32, f32),
    pub over_ui: bool,
    /// A button went down on the overlay: it follows until it is up.
    ui_drag: bool,
    /// Down at the host.
    pub held: Vec<PointerButton>,
    /// Movement goes to the host instead of places.
    pub locked: bool,
    /// Only while X11 holds the pointer.
    pub twins: Option<Twins>,
}

fn button(button: MouseButton) -> Option<PointerButton> {
    match button {
        MouseButton::Left => Some(PointerButton::Left),
        MouseButton::Right => Some(PointerButton::Right),
        MouseButton::Middle => Some(PointerButton::Middle),
        MouseButton::Back => Some(PointerButton::Back),
        MouseButton::Forward => Some(PointerButton::Forward),
        MouseButton::Other(_) => None,
    }
}

/// In notches, positive right and down. winit says which way the page moves,
/// which is the other way round.
pub fn notches(delta: MouseScrollDelta, scale: f64) -> (f32, f32) {
    /// About what a notch moves a page, for touchpads that count in pixels.
    const NOTCH: f64 = 50.0;
    match delta {
        MouseScrollDelta::LineDelta(x, y) => (-x, -y),
        MouseScrollDelta::PixelDelta(by) => (
            (-by.x / (NOTCH * scale)) as f32,
            (-by.y / (NOTCH * scale)) as f32,
        ),
    }
}

impl Screen {
    pub fn pointer_moved(&mut self, at: (f32, f32)) {
        self.mouse.at = at;
        if self.mouse.locked {
            return;
        }
        let ui = self.mouse.ui_drag || (self.mouse.held.is_empty() && self.overlay.hits(at));
        if ui {
            self.overlay.moved(at);
        } else if self.mouse.over_ui {
            self.overlay.left();
        }
        if ui != self.mouse.over_ui {
            self.mouse.over_ui = ui;
            self.show_pointer(ui);
        }
        if ui {
            return;
        }
        let (place, _) = self.view.point(at.0, at.1);
        if self.view.zoom() > 1.0 {
            self.place();
        }
        self.send(InputEvent::PointerTo {
            screen: self.screen_id(),
            x: place.0,
            y: place.1,
        });
    }

    pub fn pointer_left(&mut self) {
        if self.mouse.over_ui && !self.mouse.ui_drag {
            self.mouse.over_ui = false;
            self.overlay.left();
        }
    }

    pub fn mouse_button(&mut self, which: MouseButton, state: ElementState) {
        let down = state == ElementState::Pressed;
        if self.mouse.ui_drag || (down && !self.mouse.locked && self.overlay.hits(self.mouse.at)) {
            self.mouse.ui_drag = down;
            self.overlay.button(self.mouse.at, which, state);
            return;
        }
        let Some(button) = button(which) else {
            return;
        };
        if down {
            if self.overlay.ui.get_panel() != 0 {
                self.overlay.ui.set_panel(0);
            }
            // A click on a bar isn't one on the picture.
            let at = self.mouse.at;
            if !self.mouse.locked && !self.view.point(at.0, at.1).1 {
                return;
            }
            self.mouse.held.push(button);
        } else {
            let before = self.mouse.held.len();
            self.mouse.held.retain(|held| *held != button);
            if self.mouse.held.len() == before {
                return;
            }
        }
        self.send(InputEvent::Button { button, down });
    }

    pub fn wheel(&mut self, delta: MouseScrollDelta) {
        if !self.mouse.locked && self.mouse.over_ui {
            self.overlay.wheel(self.mouse.at, delta);
            return;
        }
        let (dx, dy) = notches(delta, self.window.scale_factor());
        if self.router.zooming() {
            self.zoom(-dy);
        } else {
            self.send(InputEvent::Scroll { dx, dy });
        }
    }

    pub fn zoom(&mut self, steps: f32) {
        self.view.zoom_by(steps);
        self.view.point(self.mouse.at.0, self.mouse.at.1);
        self.place();
    }

    pub fn typed(&mut self, event: &KeyEvent) {
        let PhysicalKey::Code(code) = event.physical_key else {
            return;
        };
        if let Some(key) = keys::from_code(code) {
            self.press(Press {
                key,
                down: event.state == ElementState::Pressed,
                repeat: event.repeat,
                text: event.text.as_deref(),
            });
        }
    }

    /// From the system's keyboard hook, for keys that never reach a window.
    pub fn hooked(&mut self, key: Key, down: bool) {
        self.press(Press {
            key,
            down,
            repeat: false,
            text: None,
        });
    }

    fn press(&mut self, press: Press<'_>) {
        match self.router.press(press) {
            Outcome::Send(events) => {
                for event in events {
                    self.send(event);
                }
            }
            Outcome::Local(act, first) => {
                for event in first {
                    self.send(event);
                }
                self.local(act);
            }
            Outcome::Nothing => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use winit::dpi::PhysicalPosition;

    use super::*;

    #[test]
    fn a_wheel_counts_in_notches_down_and_right() {
        // One notch towards the hand: winit says the page moves up.
        let wheel = MouseScrollDelta::LineDelta(0.0, -1.0);
        assert_eq!(notches(wheel, 1.0), (0.0, 1.0));
        let touchpad = MouseScrollDelta::PixelDelta(PhysicalPosition::new(0.0, 25.0));
        assert_eq!(notches(touchpad, 1.0), (0.0, -0.5));
        assert_eq!(notches(touchpad, 2.0), (0.0, -0.25));
    }
}
