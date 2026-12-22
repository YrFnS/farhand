//! A mouse of our own.

use std::collections::BTreeSet;
use std::time::Instant;

use farhand_platform::Result;
use farhand_proto::{PointerButton, TouchPhase};
use wayland_client::Proxy;
use wayland_client::protocol::wl_output::Transform;
use wayland_client::protocol::wl_pointer::{Axis, AxisSource, ButtonState};
use wayland_client::protocol::wl_seat::WlSeat;
use wayland_protocols_wlr::virtual_pointer::v1::client::zwlr_virtual_pointer_manager_v1::ZwlrVirtualPointerManagerV1;
use wayland_protocols_wlr::virtual_pointer::v1::client::zwlr_virtual_pointer_v1::ZwlrVirtualPointerV1;

use super::Desk;
use crate::outputs::Output;
use crate::wire::{Link, lacking};

/// How far one notch of a wheel scrolls: the degrees it turns, by custom.
const NOTCH: f64 = 15.0;
/// Fine enough for any screen.
const STEPS: f64 = (1 << 24) as f64;

pub struct Pointer {
    manager: ZwlrVirtualPointerManagerV1,
    seat: WlSeat,
    /// For everything but places.
    main: ZwlrVirtualPointerV1,
    /// One for each screen that was pointed at, since a place is always on
    /// the screen its pointer was made for.
    on_screens: Vec<(Output, ZwlrVirtualPointerV1)>,
    /// Whether places are given on the screen as it was built. Hyprland takes
    /// them as people see it, Sway and the others don't.
    as_built: bool,
    /// Pixels to one unit of movement, on the screen last pointed at.
    scale: f64,
    held: BTreeSet<u32>,
    /// The one finger that acts as the mouse.
    finger: Option<u8>,
    started: Instant,
}

impl Pointer {
    pub fn open(
        link: &Link<Desk>,
        seat: &WlSeat,
        screen: Option<&Output>,
        as_built: bool,
    ) -> Result<Self> {
        let manager = link
            .bind::<ZwlrVirtualPointerManagerV1>(2)
            // Version 2 is the first that can point at one screen.
            .filter(|manager| manager.version() >= 2)
            .ok_or_else(|| lacking("move the mouse"))?;
        let main = manager.create_virtual_pointer(Some(seat), &link.handle(), ());
        Ok(Self {
            manager,
            seat: seat.clone(),
            main,
            on_screens: Vec::new(),
            as_built,
            scale: screen.map_or(1.0, |screen| screen.info().scale()),
            held: BTreeSet::new(),
            finger: None,
            started: Instant::now(),
        })
    }

    fn time(&self) -> u32 {
        self.started.elapsed().as_millis() as u32
    }

    pub fn to(&mut self, link: &Link<Desk>, screen: &Output, (x, y): (f32, f32)) {
        let info = screen.info();
        self.scale = info.scale();
        let time = self.time();
        let known = self
            .on_screens
            .iter()
            .position(|on| on.0.proxy == screen.proxy);
        let at = known.unwrap_or_else(|| {
            let pointer = self.manager.create_virtual_pointer_with_output(
                Some(&self.seat),
                Some(&screen.proxy),
                &link.handle(),
                (),
            );
            self.on_screens.push((screen.clone(), pointer));
            self.on_screens.len() - 1
        });
        let pointer = &self.on_screens[at].1;
        let (width, height) = info.size();
        let (mut x, mut y) = (inside(x, width), inside(y, height));
        if self.as_built {
            (x, y) = built(info.transform, x, y);
        }
        let steps = |part: f64| (part * STEPS) as u32;
        pointer.motion_absolute(time, steps(x), steps(y), steps(1.0), steps(1.0));
        pointer.frame();
    }

    pub fn by(&self, dx: f32, dy: f32) {
        let (dx, dy) = (f64::from(dx), f64::from(dy));
        if dx.is_finite() && dy.is_finite() {
            let most = |d: f64| (d / self.scale).clamp(-1e5, 1e5);
            self.main.motion(self.time(), most(dx), most(dy));
            self.main.frame();
        }
    }

    pub fn button(&mut self, button: PointerButton, down: bool) {
        self.press(code(button), down);
    }

    fn press(&mut self, button: u32, down: bool) {
        if self.held.contains(&button) == down {
            return;
        }
        let state = if down {
            self.held.insert(button);
            ButtonState::Pressed
        } else {
            self.held.remove(&button);
            ButtonState::Released
        };
        self.main.button(self.time(), button, state);
        self.main.frame();
    }

    pub fn scroll(&self, dx: f32, dy: f32) {
        let time = self.time();
        let mut moved = false;
        for (axis, notches) in [(Axis::HorizontalScroll, dx), (Axis::VerticalScroll, dy)] {
            let notches = f64::from(notches);
            if !notches.is_finite() || notches == 0.0 {
                continue;
            }
            let notches = notches.clamp(-1000.0, 1000.0);
            let whole = notches.round();
            // Whole notches are a wheel, which programs count. Parts are a
            // trackpad, which they follow smoothly.
            let source = if (notches - whole).abs() < 1e-3 {
                self.main
                    .axis_discrete(time, axis, whole * NOTCH, whole as i32);
                AxisSource::Wheel
            } else {
                self.main.axis(time, axis, notches * NOTCH);
                AxisSource::Continuous
            };
            // Desktops take it as the source of the axis before it.
            self.main.axis_source(source);
            moved = true;
        }
        if moved {
            self.main.frame();
        }
    }

    /// These desktops have no touch screen a program can offer, so the first
    /// finger holds the left button and the others do nothing.
    pub fn touch(
        &mut self,
        link: &Link<Desk>,
        (id, phase): (u8, TouchPhase),
        screen: &Output,
        place: (f32, f32),
    ) {
        let left = code(PointerButton::Left);
        match phase {
            TouchPhase::Down if self.finger.is_none() => {
                self.finger = Some(id);
                self.to(link, screen, place);
                self.press(left, true);
            }
            TouchPhase::Move if self.finger == Some(id) => self.to(link, screen, place),
            TouchPhase::Up if self.finger == Some(id) => {
                self.to(link, screen, place);
                self.lift();
            }
            TouchPhase::Cancel if self.finger == Some(id) => self.lift(),
            TouchPhase::Down | TouchPhase::Move | TouchPhase::Up | TouchPhase::Cancel => {}
        }
    }

    fn lift(&mut self) {
        self.finger = None;
        self.press(code(PointerButton::Left), false);
    }

    pub fn release_all(&mut self) {
        self.finger = None;
        while let Some(button) = self.held.first().copied() {
            self.press(button, false);
        }
    }

    /// Forgets the pointers of screens that left.
    pub fn keep(&mut self, screens: &[Output]) {
        self.on_screens.retain(|(output, pointer)| {
            let stays = screens.iter().any(|screen| screen.proxy == output.proxy);
            if !stays {
                pointer.destroy();
            }
            stays
        });
    }
}

impl Drop for Pointer {
    fn drop(&mut self) {
        self.release_all();
        self.keep(&[]);
        self.main.destroy();
    }
}

/// A fraction of a side, kept half a pixel inside it: the far edge itself is
/// on the next screen.
fn inside(part: f32, side: u32) -> f64 {
    let last = 1.0 - 0.5 / f64::from(side.max(1));
    let part = if part.is_finite() {
        f64::from(part)
    } else {
        0.0
    };
    part.clamp(0.0, last)
}

/// A place on the upright picture as one on the screen before it was turned.
fn built(transform: Transform, x: f64, y: f64) -> (f64, f64) {
    match transform {
        Transform::Normal => (x, y),
        Transform::_90 => (y, 1.0 - x),
        Transform::_180 => (1.0 - x, 1.0 - y),
        Transform::_270 => (1.0 - y, x),
        Transform::Flipped => (1.0 - x, y),
        Transform::Flipped90 => (y, x),
        Transform::Flipped180 => (x, 1.0 - y),
        Transform::Flipped270 => (1.0 - y, 1.0 - x),
        _ => (x, y),
    }
}

/// From `linux/input-event-codes.h`.
fn code(button: PointerButton) -> u32 {
    match button {
        PointerButton::Left => 0x110,
        PointerButton::Right => 0x111,
        PointerButton::Middle => 0x112,
        PointerButton::Back => 0x113,
        PointerButton::Forward => 0x114,
    }
}
