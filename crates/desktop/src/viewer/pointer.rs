//! Who draws the pointer over the picture. Drawn by this PC it is where the
//! hand is at once; in the picture it is a round trip and a frame late.

use farhand_proto::{Platform, PointerLook};
use winit::window::{CursorGrabMode, CursorIcon};

use super::screen::Screen;
use super::twins::Twins;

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

    /// What this window shows, if anything.
    fn shows(self, look: PointerLook) -> Option<CursorIcon> {
        if self.locked {
            None
        } else if self.own || !self.control || self.phone {
            Some(CursorIcon::Default)
        } else if self.apart() {
            icon(look)
        } else {
            None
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
    look: PointerLook,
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
        let shows = case.shows(self.pointer.look);
        if let Some(icon) = shows {
            self.window.set_cursor(icon);
        }
        self.window.set_cursor_visible(shows.is_some());
    }

    pub(super) fn pointer_looks(&mut self, look: PointerLook) {
        self.pointer.look = look;
        self.show_pointer();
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
                self.toast("This desktop doesn't let farhand keep the pointer.");
                return;
            }
            let x11 = cfg!(target_os = "linux") && !locked;
            self.mouse.twins = x11.then(Twins::default);
            self.toast("Game mouse is on. Ctrl+Alt+Shift+M turns it off.");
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
