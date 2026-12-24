use std::fs::File;
use std::os::fd::AsFd;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use memmap2::MmapMut;
use rustix::fs::{MemfdFlags, ftruncate, memfd_create};
use wayland_client::protocol::wl_buffer::{self, WlBuffer};
use wayland_client::protocol::wl_compositor::WlCompositor;
use wayland_client::protocol::wl_keyboard::{self, KeyState, WlKeyboard};
use wayland_client::protocol::wl_pointer::{self, ButtonState, WlPointer};
use wayland_client::protocol::wl_seat::{self, Capability, WlSeat};
use wayland_client::protocol::wl_shm::{Format, WlShm};
use wayland_client::protocol::wl_shm_pool::WlShmPool;
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::{Connection, Dispatch, QueueHandle, WEnum};
use wayland_protocols::xdg::shell::client::xdg_surface::{self, XdgSurface};
use wayland_protocols::xdg::shell::client::xdg_toplevel::{self, XdgToplevel};
use wayland_protocols::xdg::shell::client::xdg_wm_base::{self, XdgWmBase};
use xkbcommon::xkb;

use crate::outputs::Outputs;
use crate::place::Place;
use crate::wire::{Link, ignore_events};

/// What the window was told, in the order it came.
#[derive(Debug, Clone, PartialEq)]
pub enum Seen {
    Motion(f64, f64),
    Button(u32, bool),
    /// Which axis, how far, and in how many 120ths of a notch.
    Axis(u32, f64),
    Notches(u32, i32),
    Source(u32),
    /// The key and what the window's own layout makes of it.
    Key(u32, bool, String),
    /// Pressed, locked, and the language.
    Modifiers(u32, u32, u32),
    Keymap,
}

#[derive(Default)]
struct Desk {
    seen: Vec<Seen>,
    size: Option<(i32, i32)>,
    configured: bool,
    seat: Option<WlSeat>,
    has: (bool, bool),
    focused: bool,
    keyboard: Option<xkb::State>,
}

ignore_events!(Desk: WlCompositor, WlShm, WlShmPool, WlSurface);

/// Fills one screen and writes down what the mouse and keyboard do.
pub struct Window {
    link: Link<Desk>,
    shm: WlShm,
    surface: WlSurface,
    sheets: Vec<Sheet>,
}

/// Memory to draw on. The desktop may hold one until it has the next.
struct Sheet {
    buffer: WlBuffer,
    map: MmapMut,
    size: (i32, i32),
    free: Arc<AtomicBool>,
}

// SAFETY: only the xkb state isn't Send by itself. Nothing else refers to it,
// and it may be used from any thread as long as that is one at a time.
unsafe impl Send for Window {}

impl Window {
    /// Fills this screen, or shares one with other windows.
    pub fn open<'a>(place: &Place, full: impl Into<Option<&'a str>>) -> Self {
        let mut link = Link::open(place, Desk::default()).unwrap();
        let handle = link.handle();
        let compositor: WlCompositor = link.bind(4).unwrap();
        let shell: XdgWmBase = link.bind(1).unwrap();
        let shm = link.bind(1).unwrap();
        link.state.seat = link.bind(8);
        let surface = compositor.create_surface(&handle, ());
        let role = shell.get_xdg_surface(&surface, &handle, ());
        let top = role.get_toplevel(&handle, ());
        top.set_title("test".into());
        if let Some(screen) = full.into() {
            let mut outputs = Outputs::default();
            let outputs = outputs.refresh(&mut link).unwrap();
            let output = outputs.iter().find(|o| o.info().name == screen).unwrap();
            top.set_fullscreen(Some(&output.proxy));
        }
        surface.commit();
        let mut window = Self {
            link,
            shm,
            surface,
            sheets: Vec::new(),
        };
        window.wait("an answer", |desk| desk.configured);
        // It is only told its size once there is something to see.
        window.fill(0);
        window.wait("a size", |desk| desk.size.is_some());
        window.fill(0xFF_FF_FF);
        window
    }

    fn wait(&mut self, what: &str, done: impl Fn(&Desk) -> bool) {
        let end = Instant::now() + Duration::from_secs(10);
        assert!(self.link.wait(end, done).unwrap(), "never came: {what}");
    }

    pub fn wait_for_size(&mut self, size: (u32, u32)) {
        let size = (size.0 as i32, size.1 as i32);
        self.wait("the new size", |desk| desk.size == Some(size));
        // Sway 1.12 centres a window that is still drawn in its old size.
        self.fill(0xFF_FF_FF);
    }

    pub fn size(&self) -> (i32, i32) {
        self.link.state.size.unwrap_or((64, 64))
    }

    /// Draws every pixel as `colour(x, y)`, red in the third byte, and waits
    /// until the desktop has it.
    pub fn paint(&mut self, colour: impl Fn(i32, i32) -> u32) {
        let width = self.size().0;
        self.draw(|pixels| {
            for (at, pixel) in (0..).zip(pixels.as_chunks_mut().0) {
                *pixel = colour(at % width, at / width).to_le_bytes();
            }
        });
    }

    /// The same with one colour, and quicker.
    pub fn fill(&mut self, colour: u32) {
        self.draw(|pixels| {
            let row = colour.to_le_bytes().repeat(1024);
            for piece in pixels.chunks_mut(row.len()) {
                piece.copy_from_slice(&row[..piece.len()]);
            }
        });
    }

    /// Shows what this makes of the window's pixels.
    pub fn draw(&mut self, draw: impl Fn(&mut [u8])) {
        let (width, height) = self.size();
        self.sheets.retain(|sheet| sheet.size == (width, height));
        if self.sheets.len() < 3 {
            let new = self.sheet(width, height);
            self.sheets.push(new);
        }
        let end = Instant::now() + Duration::from_secs(10);
        let sheets = &self.sheets;
        let free = |_: &Desk| {
            sheets
                .iter()
                .any(|sheet| sheet.free.load(Ordering::Acquire))
        };
        assert!(self.link.wait(end, free).unwrap(), "no buffer came back");
        let mut sheets = self.sheets.iter_mut();
        let sheet = sheets
            .find(|s| s.free.swap(false, Ordering::AcqRel))
            .unwrap();
        draw(&mut sheet.map);
        self.surface.attach(Some(&sheet.buffer), 0, 0);
        self.surface.damage_buffer(0, 0, width, height);
        self.surface.commit();
        self.link.sync().unwrap();
    }

    fn sheet(&self, width: i32, height: i32) -> Sheet {
        let bytes = width as usize * height as usize * 4;
        let file = File::from(memfd_create("test", MemfdFlags::CLOEXEC).unwrap());
        ftruncate(&file, bytes as u64).unwrap();
        // SAFETY: only this window writes to it, and the desktop only reads.
        let map = unsafe { MmapMut::map_mut(&file).unwrap() };
        let handle = self.link.handle();
        let free = Arc::new(AtomicBool::new(true));
        let pool = self
            .shm
            .create_pool(file.as_fd(), bytes as i32, &handle, ());
        let format = Format::Xrgb8888;
        let buffer = pool.create_buffer(0, width, height, width * 4, format, &handle, free.clone());
        pool.destroy();
        Sheet {
            buffer,
            map,
            size: (width, height),
            free,
        }
    }

    /// Waits until the desktop has one of our keyboards or mice, which are
    /// the only ones it has, and gives it to this window.
    pub fn wait_for_input(&mut self) {
        self.wait("a mouse and a keyboard", |desk| desk.has == (true, true));
        self.wait("the keyboard", |desk| desk.focused);
        self.link.state.seen.clear();
    }

    /// Everything until `enough`, and forgets it.
    pub fn see(&mut self, enough: impl Fn(&[Seen]) -> bool) -> Vec<Seen> {
        self.see_within(Duration::from_secs(5), enough)
    }

    pub fn see_within(&mut self, most: Duration, enough: impl Fn(&[Seen]) -> bool) -> Vec<Seen> {
        let end = Instant::now() + most;
        let came = self.link.wait(end, |desk| enough(&desk.seen)).unwrap();
        let seen = std::mem::take(&mut self.link.state.seen);
        assert!(came, "that is all that came: {seen:?}");
        seen
    }

    /// Everything the desktop has sent so far.
    pub fn seen(&mut self) -> Vec<Seen> {
        self.link.sync().unwrap();
        std::mem::take(&mut self.link.state.seen)
    }
}

impl Dispatch<XdgWmBase, ()> for Desk {
    fn event(
        _: &mut Self,
        shell: &XdgWmBase,
        event: xdg_wm_base::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_wm_base::Event::Ping { serial } = event {
            shell.pong(serial);
        }
    }
}

impl Dispatch<XdgSurface, ()> for Desk {
    fn event(
        desk: &mut Self,
        surface: &XdgSurface,
        event: xdg_surface::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_surface::Event::Configure { serial } = event {
            surface.ack_configure(serial);
            desk.configured = true;
        }
    }
}

impl Dispatch<XdgToplevel, ()> for Desk {
    fn event(
        desk: &mut Self,
        _: &XdgToplevel,
        event: xdg_toplevel::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_toplevel::Event::Configure { width, height, .. } = event
            && width > 0
        {
            desk.size = Some((width, height));
        }
    }
}

impl Dispatch<WlBuffer, Arc<AtomicBool>> for Desk {
    fn event(
        _: &mut Self,
        _: &WlBuffer,
        event: wl_buffer::Event,
        free: &Arc<AtomicBool>,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_buffer::Event::Release = event {
            free.store(true, Ordering::Release);
        }
    }
}

impl Dispatch<WlSeat, ()> for Desk {
    fn event(
        desk: &mut Self,
        seat: &WlSeat,
        event: wl_seat::Event,
        (): &(),
        _: &Connection,
        handle: &QueueHandle<Self>,
    ) {
        if let wl_seat::Event::Capabilities {
            capabilities: WEnum::Value(has),
        } = event
        {
            if has.contains(Capability::Pointer) && !desk.has.0 {
                desk.has.0 = true;
                seat.get_pointer(handle, ());
            }
            if has.contains(Capability::Keyboard) && !desk.has.1 {
                desk.has.1 = true;
                seat.get_keyboard(handle, ());
            }
        }
    }
}

impl Dispatch<WlPointer, ()> for Desk {
    fn event(
        desk: &mut Self,
        _: &WlPointer,
        event: wl_pointer::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        #[expect(clippy::wildcard_enum_match_arm, reason = "the rest isn't tested")]
        desk.seen.push(match event {
            wl_pointer::Event::Enter {
                surface_x,
                surface_y,
                ..
            }
            | wl_pointer::Event::Motion {
                surface_x,
                surface_y,
                ..
            } => Seen::Motion(surface_x, surface_y),
            wl_pointer::Event::Button { button, state, .. } => {
                Seen::Button(button, state == WEnum::Value(ButtonState::Pressed))
            }
            wl_pointer::Event::Axis { axis, value, .. } => Seen::Axis(axis.into(), value),
            wl_pointer::Event::AxisValue120 { axis, value120 } => {
                Seen::Notches(axis.into(), value120)
            }
            wl_pointer::Event::AxisSource { axis_source } => Seen::Source(axis_source.into()),
            _ => return,
        });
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
        #[expect(clippy::wildcard_enum_match_arm, reason = "the rest isn't tested")]
        match event {
            wl_keyboard::Event::Keymap { fd, size, .. } => {
                let context = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
                let text = crate::input::read_layout(fd, size).unwrap();
                let keymap = xkb::Keymap::new_from_string(
                    &context,
                    text,
                    xkb::KEYMAP_FORMAT_TEXT_V1,
                    xkb::COMPILE_NO_FLAGS,
                );
                desk.keyboard = keymap.map(|keymap| xkb::State::new(&keymap));
                desk.seen.push(Seen::Keymap);
            }
            wl_keyboard::Event::Enter { .. } => desk.focused = true,
            wl_keyboard::Event::Leave { .. } => desk.focused = false,
            wl_keyboard::Event::Key { key, state, .. } => {
                let text = desk
                    .keyboard
                    .as_ref()
                    .map(|k| k.key_get_utf8(xkb::Keycode::new(key + 8)))
                    .unwrap_or_default();
                let down = state == WEnum::Value(KeyState::Pressed);
                desk.seen.push(Seen::Key(key, down, text));
            }
            wl_keyboard::Event::Modifiers {
                mods_depressed,
                mods_latched,
                mods_locked,
                group,
                ..
            } => {
                if let Some(state) = &mut desk.keyboard {
                    state.update_mask(mods_depressed, mods_latched, mods_locked, 0, 0, group);
                }
                desk.seen
                    .push(Seen::Modifiers(mods_depressed, mods_locked, group));
            }
            _ => {}
        }
    }
}
