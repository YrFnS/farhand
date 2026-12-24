//! A mouse and a keyboard of our own, which the desktop treats like the ones
//! that are plugged in.

mod keyboard;
mod keycodes;
mod keymap;
mod pointer;

use std::sync::Arc;
use std::time::{Duration, Instant};

use farhand_platform::{Error, InputSink, Result};
use farhand_proto::{InputEvent, ScreenId, SystemKey};
use wayland_client::protocol::wl_keyboard::{self, WlKeyboard};
use wayland_client::protocol::wl_seat::{self, Capability, WlSeat};
use wayland_client::{Connection, Dispatch, QueueHandle, WEnum};
use wayland_protocols_misc::zwp_virtual_keyboard_v1::client::zwp_virtual_keyboard_manager_v1::ZwpVirtualKeyboardManagerV1;
use wayland_protocols_misc::zwp_virtual_keyboard_v1::client::zwp_virtual_keyboard_v1::ZwpVirtualKeyboardV1;
use wayland_protocols_wlr::virtual_pointer::v1::client::zwlr_virtual_pointer_manager_v1::ZwlrVirtualPointerManagerV1;
use wayland_protocols_wlr::virtual_pointer::v1::client::zwlr_virtual_pointer_v1::ZwlrVirtualPointerV1;

use crate::hyprland::{self, Languages};
use crate::outputs::{Names, Output, Outputs};
use crate::place::Place;
use crate::wire::{Link, ignore_events, lacking};
use keyboard::Keyboard;
use keymap::Layout;
use pointer::Pointer;

/// How long the last releases may take to arrive when the sink goes away.
const GOODBYE: Duration = Duration::from_secs(1);

/// What the desktop says about the person's own keyboard.
#[derive(Default)]
struct Desk {
    has_keyboard: bool,
    layout: Option<String>,
}

ignore_events!(Desk: ZwlrVirtualPointerManagerV1, ZwlrVirtualPointerV1,
    ZwpVirtualKeyboardManagerV1, ZwpVirtualKeyboardV1);

#[cfg(any(test, feature = "testing"))]
pub(crate) use keymap::read as read_layout;

pub struct LinuxInput {
    // Before the connection, which they say their last words over.
    keyboard: Option<Keyboard>,
    pointer: Option<Pointer>,
    languages: Option<Languages>,
    outputs: Outputs,
    names: Arc<Names>,
    link: Link<Desk>,
}

impl LinuxInput {
    pub(crate) fn open(place: &Place, names: Arc<Names>) -> Result<Self> {
        let mut link = Link::open(place, Desk::default())?;
        let seat: WlSeat = link
            .bind(5)
            .ok_or_else(|| lacking("use a mouse and keyboard"))?;
        let keyboards: ZwpVirtualKeyboardManagerV1 = link.bind(1).ok_or_else(|| lacking("type"))?;
        let mut outputs = Outputs::default();
        let screen = outputs.refresh(&mut link)?.first().cloned();
        // Before the first question, so that no switch is missed in between.
        let languages = place.hyprland.as_deref().map(Languages::follow);
        // Asked before our own keyboard exists, or the desktop could answer
        // with that one's.
        let layout = desktop_layout(&mut link, &seat, place)?;
        let pointer = Pointer::open(&link, &seat, screen.as_ref(), place.hyprland.is_none())?;
        let proxy = keyboards.create_virtual_keyboard(&seat, &link.handle(), ());
        let keyboard = Keyboard::new(proxy, layout)?;
        // Hyprland and Sway end the connection when they don't allow it.
        link.sync().map_err(|e| match e {
            Error::Lost(why) => Error::NotAllowed(format!(
                "The desktop refused farhand's mouse and keyboard. {why}"
            )),
            Error::Unsupported(_) | Error::NotAllowed(_) | Error::Failed(_) => e,
        })?;
        Ok(Self {
            keyboard: Some(keyboard),
            pointer: Some(pointer),
            languages,
            outputs,
            names,
            link,
        })
    }

    fn screen(&mut self, id: ScreenId) -> Result<Output> {
        let known = self.outputs.refresh(&mut self.link)?;
        if let Some(pointer) = &mut self.pointer {
            pointer.keep(known);
        }
        self.names
            .find(id, known)
            .ok_or_else(|| Error::Failed("That screen isn't there any more.".into()))
    }

    fn act(&mut self, event: &InputEvent) -> Result<()> {
        let screen = match event {
            InputEvent::PointerTo { screen, .. } | InputEvent::Touch { screen, .. } => {
                Some(self.screen(*screen)?)
            }
            InputEvent::PointerBy { .. }
            | InputEvent::Button { .. }
            | InputEvent::Scroll { .. }
            | InputEvent::Key { .. }
            | InputEvent::Text(_)
            | InputEvent::System(_)
            | InputEvent::ReleaseAll => None,
        };
        let (Some(pointer), Some(keyboard)) = (&mut self.pointer, &mut self.keyboard) else {
            return Ok(());
        };
        let link = &self.link;
        match event {
            InputEvent::PointerTo { x, y, .. } => {
                if let Some(screen) = &screen {
                    pointer.to(link, screen, (*x, *y));
                }
            }
            InputEvent::Touch {
                id, phase, x, y, ..
            } => {
                if let Some(screen) = &screen {
                    pointer.touch(link, (*id, *phase), screen, (*x, *y));
                }
            }
            InputEvent::PointerBy { dx, dy } => pointer.by(*dx, *dy),
            InputEvent::Button { button, down } => pointer.button(*button, *down),
            InputEvent::Scroll { dx, dy } => pointer.scroll(*dx, *dy),
            InputEvent::Key { key, down } => {
                let code = keycodes::code(*key).ok_or_else(|| {
                    Error::Failed("This PC doesn't know the key that was pressed.".into())
                })?;
                keyboard.key(code, *down)?;
            }
            InputEvent::Text(text) => keyboard.text(text, || link.flush())?,
            InputEvent::System(key) => {
                if let Some(code) = keycodes::system(*key) {
                    keyboard.tap(code)?;
                }
                if *key == SystemKey::Lock {
                    // Few people bind the key for it.
                    crate::power::lock();
                }
            }
            InputEvent::ReleaseAll => {
                pointer.release_all();
                keyboard.release_all()?;
            }
        }
        Ok(())
    }
}

impl InputSink for LinuxInput {
    fn send(&mut self, event: &InputEvent) -> Result<()> {
        // Hears whether a screen was turned or unplugged.
        self.link.pump()?;
        let switched = self.languages.as_mut().and_then(Languages::switched);
        if let (Some(language), Some(keyboard)) = (switched, &mut self.keyboard) {
            keyboard.language(language);
        }
        let done = self.act(event);
        self.link.flush()?;
        done
    }
}

/// Also when the session's thread panics.
impl Drop for LinuxInput {
    fn drop(&mut self) {
        self.pointer = None;
        self.keyboard = None;
        // Waits until the desktop has read them.
        _ = self.link.sync_within(GOODBYE);
    }
}

fn desktop_layout(link: &mut Link<Desk>, seat: &WlSeat, place: &Place) -> Result<Layout> {
    link.sync()?;
    if link.state.has_keyboard {
        let keyboard = seat.get_keyboard(&link.handle(), ());
        link.wait(Instant::now() + Duration::from_millis(500), |desk| {
            desk.layout.is_some()
        })?;
        keyboard.release();
    }
    let known = place.hyprland.as_deref().and_then(hyprland::main_keyboard);
    Layout::of_desktop(link.state.layout.take(), known.as_ref())
}

impl Dispatch<WlSeat, ()> for Desk {
    fn event(
        desk: &mut Self,
        _: &WlSeat,
        event: wl_seat::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_seat::Event::Capabilities {
            capabilities: WEnum::Value(has),
        } = event
        {
            desk.has_keyboard = has.contains(Capability::Keyboard);
        }
    }
}

impl Dispatch<WlKeyboard, ()> for Desk {
    fn event(
        desk: &mut Self,
        _: &WlKeyboard,
        event: wl_keyboard::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_keyboard::Event::Keymap {
            format: WEnum::Value(wl_keyboard::KeymapFormat::XkbV1),
            fd,
            size,
        } = event
        {
            desk.layout = keymap::read(fd, size);
        }
    }
}

#[cfg(test)]
#[path = "../input_tests.rs"]
mod tests;
