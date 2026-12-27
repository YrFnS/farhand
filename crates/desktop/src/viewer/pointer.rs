//! Who draws the pointer over the picture. Drawn by this PC it is where the
//! hand is at once; in the picture it is a round trip and a frame late.

use farhand_proto::{Platform, PointerLook, PointerPicture};
use winit::window::{CursorGrabMode, CursorIcon, CustomCursor};

use super::cursor::drawn;
use super::screen::Screen;
use super::twins::Twins;
use crate::app;
use crate::lang::tr;

/// What the host said about it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Shape {
    Look(PointerLook),
    /// From one that can't name it.
    Picture(PointerPicture),
}

impl Default for Shape {
    fn default() -> Self {
        Self::Look(PointerLook::default())
    }
}

/// What this window shows.
#[derive(Debug, PartialEq, Eq)]
enum Shows<'a> {
    Nothing,
    Icon(CursorIcon),
    Picture(&'a PointerPicture),
}

/// What decides it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Case {
    /// The person's setting.
    here: bool,
    control: bool,
    /// A phone has no pointer.
    phone: bool,
    /// For games. Then only the host knows where the pointer is.
    locked: bool,
    /// Something of this window's own is under it, or there is no picture.
    own: bool,
}

impl Case {
    /// Whether pictures are to come without the pointer.
    fn apart(self) -> bool {
        self.here && self.control && !self.phone && !self.locked
    }

    fn shows(self, shape: &Shape) -> Shows<'_> {
        if self.locked {
            Shows::Nothing
        } else if self.own || !self.control || self.phone {
            Shows::Icon(CursorIcon::Default)
        } else if !self.apart() {
            Shows::Nothing
        } else {
            match shape {
                Shape::Look(look) => icon(*look).map_or(Shows::Nothing, Shows::Icon),
                Shape::Picture(picture) => Shows::Picture(picture),
            }
        }
    }
}

fn icon(look: PointerLook) -> Option<CursorIcon> {
    Some(match look {
        PointerLook::Arrow => CursorIcon::Default,
        PointerLook::Hidden => return None,
        PointerLook::Text => CursorIcon::Text,
        PointerLook::Hand => CursorIcon::Pointer,
        PointerLook::Cross => CursorIcon::Crosshair,
        PointerLook::Move => CursorIcon::Move,
        PointerLook::LeftRight => CursorIcon::EwResize,
        PointerLook::UpDown => CursorIcon::NsResize,
        PointerLook::Falling => CursorIcon::NwseResize,
        PointerLook::Rising => CursorIcon::NeswResize,
        PointerLook::Forbidden => CursorIcon::NotAllowed,
        PointerLook::Wait => CursorIcon::Wait,
        PointerLook::Busy => CursorIcon::Progress,
        PointerLook::Help => CursorIcon::Help,
    })
}

/// What the host was told and said.
#[derive(Default)]
pub struct Pointer {
    apart: bool,
    shape: Shape,
    /// The picture as a pointer of this PC, for a screen of this scale.
    made: Option<(f64, CustomCursor)>,
}

impl Screen {
    /// After anything that decides it has changed.
    pub(super) fn show_pointer(&mut self) {
        let host = self.host.as_ref().map(|host| host.platform);
        let case = Case {
            here: self.wants.pointer,
            control: self.rights.control,
            phone: host == Some(Platform::Android),
            locked: self.mouse.locked,
            own: self.mouse.over_ui
                || self.video.is_none()
                || !self.overlay.ui.get_message().is_empty(),
        };
        let apart = host.is_some() && case.apart();
        if apart != self.pointer.apart {
            self.pointer.apart = apart;
            self.with_peer(|peer| peer.set_pointer_apart(apart));
        }
        match case.shows(&self.pointer.shape) {
            Shows::Nothing => return self.window.set_cursor_visible(false),
            Shows::Icon(icon) => self.window.set_cursor(icon),
            Shows::Picture(picture) => match &self.pointer.made {
                Some((_, cursor)) => self.window.set_cursor(cursor.clone()),
                // Until then the last one stays.
                None => return self.make_pointer(picture),
            },
        }
        self.window.set_cursor_visible(true);
    }

    /// Only inside the event loop can one be made, which is a moment later.
    fn make_pointer(&self, picture: &PointerPicture) {
        let (id, scale) = (self.window.id(), self.window.scale_factor());
        let source = drawn(picture, scale);
        // An error means that the app is closing.
        _ = i_slint_backend_winit::invoke_from_active_event_loop(move |event_loop| {
            if let Ok(source) = source {
                let cursor = event_loop.create_custom_cursor(source);
                app::with(|app| app.viewers.pointer_made(id, scale, cursor));
            }
        });
    }

    pub(super) fn pointer_made(&mut self, scale: f64, cursor: CustomCursor) {
        // The window may have moved to another screen meanwhile.
        if scale == self.window.scale_factor() {
            self.pointer.made = Some((scale, cursor));
            self.show_pointer();
        }
    }

    pub(super) fn pointer_looks(&mut self, shape: Shape) {
        self.pointer.shape = shape;
        self.pointer.made = None;
        self.show_pointer();
    }

    /// The window may be on a screen of another scale.
    pub(super) fn fit_pointer(&mut self) {
        let now = self.window.scale_factor();
        if self.pointer.made.as_ref().is_some_and(|made| made.0 != now) {
            self.pointer.made = None;
            self.show_pointer();
        }
    }

    /// A new session starts with the pointer in its pictures.
    pub(super) fn forget_pointer(&mut self) {
        self.pointer = Pointer::default();
    }

    /// For games: movement instead of places, and the pointer stays inside.
    pub(super) fn lock_pointer(&mut self, on: bool) {
        if on == self.mouse.locked {
            return;
        }
        if on {
            let locked = self.window.set_cursor_grab(CursorGrabMode::Locked).is_ok();
            if !locked
                && self
                    .window
                    .set_cursor_grab(CursorGrabMode::Confined)
                    .is_err()
            {
                self.toast(&tr!("This desktop doesn't let farhand keep the pointer."));
                return;
            }
            let x11 = cfg!(target_os = "linux") && !locked;
            self.mouse.twins = x11.then(Twins::default);
            self.toast(&tr!("Game mouse is on. Ctrl+Alt+Shift+M turns it off."));
        } else {
            // Letting go can't fail in a way that anyone could act on.
            let _ = self.window.set_cursor_grab(CursorGrabMode::None);
        }
        self.mouse.locked = on;
        self.overlay.ui.set_pointer_locked(on);
        self.show_pointer();
    }
}

#[cfg(test)]
#[path = "pointer_tests.rs"]
mod tests;
