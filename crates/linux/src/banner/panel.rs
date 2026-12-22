//! The strip on each screen, and the mouse over it.

use std::fs::File;
use std::io::Write;
use std::os::fd::AsFd;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

use farhand_platform::{Error, Result};
use rustix::fs::{MemfdFlags, memfd_create};
use wayland_client::protocol::wl_buffer::WlBuffer;
use wayland_client::protocol::wl_compositor::WlCompositor;
use wayland_client::protocol::wl_pointer::{self, ButtonState, WlPointer};
use wayland_client::protocol::wl_seat::{self, Capability, WlSeat};
use wayland_client::protocol::wl_shm::{Format, WlShm};
use wayland_client::protocol::wl_shm_pool::WlShmPool;
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::{Connection, Dispatch, QueueHandle, WEnum};
use wayland_protocols::wp::cursor_shape::v1::client::wp_cursor_shape_device_v1::{
    Shape, WpCursorShapeDeviceV1,
};
use wayland_protocols::wp::cursor_shape::v1::client::wp_cursor_shape_manager_v1::WpCursorShapeManagerV1;
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_shell_v1::{
    Layer, ZwlrLayerShellV1,
};
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_surface_v1::{
    self as layer_surface, Anchor, KeyboardInteractivity, ZwlrLayerSurfaceV1,
};

use super::{BannerEvent, BannerPicture, OnBanner, compositor};
use crate::outputs::Output;
use crate::wire::{Link, ignore_events, lacking};

/// From the screen's top, in its units.
const GAP: i32 = 4;
/// The left button's number in Linux's `input-event-codes.h`.
const LEFT: u32 = 0x110;

pub struct Desk {
    on_event: OnBanner,
    pointer: Option<WlPointer>,
    shapes: Option<WpCursorShapeManagerV1>,
}

impl Desk {
    pub fn new(on_event: OnBanner) -> Self {
        Self {
            on_event,
            pointer: None,
            shapes: None,
        }
    }
}

ignore_events!(Desk: WlCompositor, WlShm, WlShmPool, WlBuffer, WlSurface, ZwlrLayerShellV1,
    WpCursorShapeManagerV1, WpCursorShapeDeviceV1);

const WAITING: u8 = 0;
/// The desktop has given it a place, and wants something to show there.
const PLACED: u8 = 1;
const CLOSED: u8 = 2;

struct Panel {
    output: Output,
    surface: WlSurface,
    role: ZwlrLayerSurfaceV1,
    state: Arc<AtomicU8>,
    drawn: bool,
}

impl Drop for Panel {
    fn drop(&mut self) {
        self.role.destroy();
        self.surface.destroy();
    }
}

/// A picture in memory that the desktop reads.
pub struct Painted {
    buffer: WlBuffer,
    /// In units.
    size: (u32, u32),
    scale: u32,
}

impl Painted {
    pub fn new(link: &Link<Desk>, picture: &BannerPicture) -> Result<Self> {
        let bytes = picture.pixels.len();
        let whole = picture.width as usize * picture.height as usize * 4;
        if bytes == 0 || bytes != whole || picture.scale == 0 {
            return Err(Error::Failed(
                "The strip's picture has another size.".into(),
            ));
        }
        let failed = |e: std::io::Error| Error::Failed(format!("There is no memory: {e}."));
        let file = memfd_create("farhand-strip", MemfdFlags::CLOEXEC);
        let mut file = File::from(file.map_err(|e| failed(e.into()))?);
        file.write_all(&picture.pixels).map_err(failed)?;
        let shm: WlShm = link.bind(1).ok_or_else(|| lacking("show its strip"))?;
        let handle = link.handle();
        let (width, height) = (picture.width as i32, picture.height as i32);
        // A strip is far smaller than what an i32 counts.
        let pool = shm.create_pool(file.as_fd(), bytes as i32, &handle, ());
        let format = Format::Argb8888;
        let buffer = pool.create_buffer(0, width, height, width * 4, format, &handle, ());
        pool.destroy();
        Ok(Self {
            buffer,
            size: (
                picture.width / picture.scale,
                picture.height / picture.scale,
            ),
            scale: picture.scale,
        })
    }
}

impl Drop for Painted {
    fn drop(&mut self) {
        self.buffer.destroy();
    }
}

pub struct Panels {
    name: String,
    compositor: WlCompositor,
    shell: ZwlrLayerShellV1,
    all: Vec<Panel>,
    now: Option<Painted>,
    /// The desktop may still read the one before.
    before: Option<Painted>,
    scale: u32,
}

impl Panels {
    pub fn open(link: &mut Link<Desk>, name: &str) -> Result<Self> {
        let shell = link.bind(4).ok_or_else(|| lacking("show its strip"))?;
        let compositor = compositor(link)?;
        link.state.shapes = link.bind(1);
        if link.bind::<WlSeat>(1).is_none() {
            return Err(lacking("have a strip that can be pressed"));
        }
        Ok(Self {
            name: name.into(),
            compositor,
            shell,
            all: Vec::new(),
            now: None,
            before: None,
            scale: 0,
        })
    }

    /// One panel for each screen that is there, and what is due on them.
    pub fn keep(&mut self, link: &mut Link<Desk>, outputs: &[Output]) {
        self.all.retain(|panel| {
            panel.state.load(Ordering::Acquire) != CLOSED
                && outputs
                    .iter()
                    .any(|output| output.proxy == panel.output.proxy)
        });
        let scale = |output: &Output| (output.info().scale() - 0.01).ceil().max(1.0) as u32;
        // One picture for all. A screen with larger pixels shrinks it.
        let most = outputs.iter().map(scale).max().unwrap_or(1).min(4);
        if self.scale != most {
            self.scale = most;
            (link.state.on_event)(BannerEvent::Scale(most));
        }
        let Some(now) = &self.now else {
            return;
        };
        for output in outputs {
            if !self
                .all
                .iter()
                .any(|panel| panel.output.proxy == output.proxy)
            {
                let panel = self.panel(link, output, now.size);
                self.all.push(panel);
            }
        }
        for panel in &mut self.all {
            if !panel.drawn && panel.state.load(Ordering::Acquire) == PLACED {
                panel.drawn = true;
                attach(&panel.surface, now);
            }
        }
    }

    fn panel(&self, link: &Link<Desk>, output: &Output, size: (u32, u32)) -> Panel {
        let handle = link.handle();
        let state = Arc::new(AtomicU8::new(WAITING));
        let surface = self.compositor.create_surface(&handle, ());
        let role = self.shell.get_layer_surface(
            &surface,
            Some(&output.proxy),
            Layer::Overlay,
            self.name.clone(),
            &handle,
            state.clone(),
        );
        role.set_size(size.0, size.1);
        role.set_anchor(Anchor::Top);
        role.set_margin(GAP, 0, 0, 0);
        // Below a bar of the desktop's, where there is one.
        role.set_exclusive_zone(0);
        role.set_keyboard_interactivity(KeyboardInteractivity::None);
        // It gets its place first and its picture after that.
        surface.commit();
        Panel {
            output: output.clone(),
            surface,
            role,
            state,
            drawn: false,
        }
    }

    pub fn paint(&mut self, _: &Link<Desk>, painted: Painted) {
        for panel in &self.all {
            panel.role.set_size(painted.size.0, painted.size.1);
            if panel.drawn {
                attach(&panel.surface, &painted);
            }
        }
        self.before = self.now.replace(painted);
    }
}

fn attach(surface: &WlSurface, painted: &Painted) {
    surface.set_buffer_scale(painted.scale as i32);
    surface.attach(Some(&painted.buffer), 0, 0);
    surface.damage_buffer(0, 0, i32::MAX, i32::MAX);
    surface.commit();
}

impl Dispatch<ZwlrLayerSurfaceV1, Arc<AtomicU8>> for Desk {
    fn event(
        _: &mut Self,
        role: &ZwlrLayerSurfaceV1,
        event: layer_surface::Event,
        state: &Arc<AtomicU8>,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            layer_surface::Event::Configure { serial, .. } => {
                role.ack_configure(serial);
                state.store(PLACED, Ordering::Release);
            }
            layer_surface::Event::Closed => state.store(CLOSED, Ordering::Release),
            _ => {}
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
            let mouse = has.contains(Capability::Pointer);
            if mouse && desk.pointer.is_none() {
                desk.pointer = Some(seat.get_pointer(handle, ()));
            } else if !mouse {
                // One that comes later is another.
                desk.pointer = None;
            }
        }
    }
}

impl Dispatch<WlPointer, ()> for Desk {
    fn event(
        desk: &mut Self,
        pointer: &WlPointer,
        event: wl_pointer::Event,
        (): &(),
        _: &Connection,
        handle: &QueueHandle<Self>,
    ) {
        #[expect(clippy::wildcard_enum_match_arm, reason = "a strip needs only these")]
        let told = match event {
            wl_pointer::Event::Enter {
                serial,
                surface_x,
                surface_y,
                ..
            } => {
                if let Some(shapes) = &desk.shapes {
                    let shape = shapes.get_pointer(pointer, handle, ());
                    shape.set_shape(serial, Shape::Default);
                    shape.destroy();
                }
                BannerEvent::Pointer(surface_x as f32, surface_y as f32)
            }
            wl_pointer::Event::Motion {
                surface_x,
                surface_y,
                ..
            } => BannerEvent::Pointer(surface_x as f32, surface_y as f32),
            wl_pointer::Event::Button {
                button: LEFT,
                state,
                ..
            } => BannerEvent::Button(state == WEnum::Value(ButtonState::Pressed)),
            wl_pointer::Event::Leave { .. } => BannerEvent::Left,
            _ => return,
        };
        (desk.on_event)(told);
    }
}
