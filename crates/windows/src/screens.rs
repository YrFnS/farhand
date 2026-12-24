//! The screens, where they are and what they are called.

use std::sync::{Arc, Mutex, PoisonError};

use farhand_platform::{Error, Result};
use farhand_proto::{Screen, ScreenId};
use windows::Win32::Foundation::{LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO, MONITORINFOEXW,
};
use windows::Win32::UI::WindowsAndMessaging::MONITORINFOF_PRIMARY;
use windows::core::BOOL;

use crate::geometry::Rect;
use crate::monitor_names::{self, Named};

/// One screen as Windows lays it out now.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Monitor {
    /// Like `\\.\DISPLAY1`. DXGI knows its outputs by the same name.
    device: String,
    rect: Rect,
    primary: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    pub id: ScreenId,
    pub name: String,
    pub device: String,
    pub rect: Rect,
    pub primary: bool,
}

/// Gives every monitor a number that stays the same until the app ends, also
/// when it is unplugged and comes back under another device name.
#[derive(Debug, Default)]
pub struct ScreenList {
    state: Mutex<State>,
}

#[derive(Debug, Default)]
struct State {
    /// What tells monitors apart, each at the place its number says.
    known: Vec<String>,
    /// As Windows last told them. It keeps them to itself while it shows its
    /// lock screen or an administrator's question.
    names: Vec<Named>,
    monitors: Vec<Monitor>,
    places: Arc<[Place]>,
}

impl ScreenList {
    /// Where the screens are now. Quick enough to ask for each movement of
    /// the pointer: names are looked up again only when something moved.
    pub fn places(&self) -> Arc<[Place]> {
        self.read(false)
    }

    pub fn screens(&self) -> Vec<Screen> {
        let screen = |place: &Place| Screen {
            id: place.id,
            name: place.name.clone(),
            width: place.rect.width.unsigned_abs(),
            height: place.rect.height.unsigned_abs(),
            primary: place.primary,
        };
        self.read(true).iter().map(screen).collect()
    }

    pub fn find(&self, id: ScreenId) -> Result<Place> {
        let places = self.places();
        let place = places.iter().find(|place| place.id == id);
        place
            .cloned()
            .ok_or_else(|| Error::Lost("that screen isn't connected any more".into()))
    }

    fn read(&self, names_too: bool) -> Arc<[Place]> {
        let monitors = monitors();
        // The lists are replaced whole, so a panic can't leave them half done.
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if names_too || state.monitors != monitors {
            state.update(monitors, monitor_names::read());
        }
        Arc::clone(&state.places)
    }
}

impl State {
    fn update(&mut self, monitors: Vec<Monitor>, names: Vec<Named>) {
        if !names.is_empty() {
            self.names = names;
        }
        self.places = name(&monitors, &self.names, &mut self.known);
        self.monitors = monitors;
    }
}

fn name(monitors: &[Monitor], names: &[Named], known: &mut Vec<String>) -> Arc<[Place]> {
    let place = |monitor: &Monitor| {
        let named = names.iter().find(|named| named.device == monitor.device);
        // The path belongs to the monitor at its socket, the device name only
        // to the order in which Windows found them.
        let path = named.map(|named| named.path.as_str());
        let path = path.filter(|path| !path.is_empty());
        let path = path.unwrap_or(&monitor.device);
        let number = known.iter().position(|known| known == path);
        let number = number.unwrap_or_else(|| {
            known.push(path.into());
            known.len() - 1
        });
        let name = named.map(|named| named.name.trim());
        let name = name.filter(|name| !name.is_empty());
        Place {
            // More monitors than fit were never plugged into one computer.
            id: ScreenId(number as u32),
            name: name.map_or_else(|| format!("Screen {}", number + 1), String::from),
            device: monitor.device.clone(),
            rect: monitor.rect,
            primary: monitor.primary,
        }
    };
    monitors.iter().map(place).collect()
}

/// The main screen first, the others from left to right.
fn monitors() -> Vec<Monitor> {
    let mut found: Vec<Monitor> = Vec::new();
    let list = LPARAM((&raw mut found).expose_provenance() as isize);
    // SAFETY: `add` gets `list` back and only while this call runs, during
    // which nothing else touches `found`. If it fails, the list is short.
    _ = unsafe { EnumDisplayMonitors(None, None, Some(add), list) };
    found.sort_by_key(|monitor| (!monitor.primary, monitor.rect.x, monitor.rect.y));
    found
}

unsafe extern "system" fn add(monitor: HMONITOR, _: HDC, _: *mut RECT, list: LPARAM) -> BOOL {
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    // SAFETY: the pointer is to a `MONITORINFOEXW` that says so in its size,
    // which is how the call takes one.
    let answered = unsafe { GetMonitorInfoW(monitor, (&raw mut info).cast::<MONITORINFO>()) };
    if answered.as_bool() {
        // SAFETY: `list` is the pointer to the vector in `monitors`, which
        // waits for this and doesn't use the vector meanwhile.
        let list: &mut Vec<Monitor> =
            unsafe { &mut *std::ptr::with_exposed_provenance_mut(list.0 as usize) };
        let area = info.monitorInfo.rcMonitor;
        list.push(Monitor {
            device: monitor_names::text(&info.szDevice),
            rect: Rect {
                x: area.left,
                y: area.top,
                width: area.right - area.left,
                height: area.bottom - area.top,
            },
            primary: info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
        });
    }
    // Go on to the next.
    BOOL(1)
}

#[cfg(test)]
#[path = "screens_tests.rs"]
mod tests;
