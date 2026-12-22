//! While a viewer has the keyboard, the compositor can be asked to let it
//! have the shortcuts too. Wayland only, and the compositor may keep some.

use raw_window_handle::{HasDisplayHandle, HasWindowHandle, RawDisplayHandle, RawWindowHandle};
use wayland_client::backend::{Backend, ObjectId};
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::wl_registry::{self, WlRegistry};
use wayland_client::protocol::wl_seat::{self, WlSeat};
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::{Connection, Dispatch, EventQueue, Proxy, QueueHandle};
use wayland_protocols::wp::keyboard_shortcuts_inhibit::zv1::client::{
    zwp_keyboard_shortcuts_inhibit_manager_v1::{self, ZwpKeyboardShortcutsInhibitManagerV1},
    zwp_keyboard_shortcuts_inhibitor_v1::{self, ZwpKeyboardShortcutsInhibitorV1},
};
use winit::window::Window;

struct Quiet;

/// None of these tells anything this file needs.
macro_rules! ignore {
    ($($proxy:ty, $data:ty, $event:ty;)*) => {
        $(impl Dispatch<$proxy, $data> for Quiet {
            fn event(
                _: &mut Self,
                _: &$proxy,
                _: $event,
                _: &$data,
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
            }
        })*
    };
}

ignore! {
    WlRegistry, GlobalListContents, wl_registry::Event;
    WlSeat, (), wl_seat::Event;
    ZwpKeyboardShortcutsInhibitManagerV1, (), zwp_keyboard_shortcuts_inhibit_manager_v1::Event;
    ZwpKeyboardShortcutsInhibitorV1, (), zwp_keyboard_shortcuts_inhibitor_v1::Event;
}

struct Way {
    connection: Connection,
    queue: EventQueue<Quiet>,
    manager: ZwpKeyboardShortcutsInhibitManagerV1,
    seat: WlSeat,
    surface: WlSurface,
    held: Option<ZwpKeyboardShortcutsInhibitorV1>,
}

/// Must be dropped before the window it was made for.
pub struct Grab(Option<Way>);

impl Grab {
    pub fn new(window: &Window) -> Self {
        Self(Way::open(window))
    }

    /// Whether the shortcuts go to the window now.
    pub fn set(&mut self, on: bool) -> bool {
        let Some(way) = &mut self.0 else {
            return false;
        };
        if on && way.held.is_none() {
            let handle = way.queue.handle();
            way.held = Some(
                way.manager
                    .inhibit_shortcuts(&way.surface, &way.seat, &handle, ()),
            );
        }
        if !on && let Some(held) = way.held.take() {
            held.destroy();
        }
        // Neither can fail alone: winit notices a broken connection too.
        let _ = way.queue.dispatch_pending(&mut Quiet);
        let _ = way.connection.flush();
        on
    }
}

impl Drop for Grab {
    fn drop(&mut self) {
        self.set(false);
        if let Some(way) = &self.0 {
            way.manager.destroy();
            let _ = way.connection.flush();
        }
    }
}

impl Way {
    fn open(window: &Window) -> Option<Self> {
        let RawDisplayHandle::Wayland(display) = window.display_handle().ok()?.as_raw() else {
            return None;
        };
        let RawWindowHandle::Wayland(surface) = window.window_handle().ok()?.as_raw() else {
            return None;
        };
        // SAFETY: the pointer is winit's open connection. It stays open while
        // the window lives, and `Grab` is dropped before the window. This
        // backend doesn't close a connection that it didn't open.
        let backend = unsafe { Backend::from_foreign_display(display.display.as_ptr().cast()) };
        let connection = Connection::from_backend(backend);
        let (globals, queue) = registry_queue_init::<Quiet>(&connection).ok()?;
        let handle = queue.handle();
        let manager = globals.bind(&handle, 1..=1, ()).ok()?;
        let seat = globals.bind(&handle, 1..=1, ()).ok()?;
        // SAFETY: the pointer is the window's `wl_surface` on this same
        // connection, and the window outlives this `Grab`.
        let id =
            unsafe { ObjectId::from_ptr(WlSurface::interface(), surface.surface.as_ptr().cast()) };
        let surface = WlSurface::from_id(&connection, id.ok()?).ok()?;
        Some(Self {
            connection,
            queue,
            manager,
            seat,
            surface,
            held: None,
        })
    }
}
