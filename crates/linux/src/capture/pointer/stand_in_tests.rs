//! Stands in for Hyprland where Sway can't: without a graphics card, Sway
//! draws the pointer into the screen itself, so no picture leaves it out.
//! This is one screen that nobody sees, and answers as Hyprland's code does.

use std::fs::File;
use std::os::fd::OwnedFd;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

use memmap2::MmapMut;
use wayland_protocols::xdg::xdg_output::zv1::server::zxdg_output_manager_v1::{
    self as places, ZxdgOutputManagerV1,
};
use wayland_protocols::xdg::xdg_output::zv1::server::zxdg_output_v1::{self, ZxdgOutputV1};
use wayland_protocols_wlr::screencopy::v1::server::zwlr_screencopy_frame_v1::{
    self as frame, ZwlrScreencopyFrameV1,
};
use wayland_protocols_wlr::screencopy::v1::server::zwlr_screencopy_manager_v1::{
    self as copies, ZwlrScreencopyManagerV1,
};
use wayland_server::protocol::wl_buffer::{self, WlBuffer};
use wayland_server::protocol::wl_output::{self, Mode, Subpixel, Transform, WlOutput};
use wayland_server::protocol::wl_shm::{self, Format, WlShm};
use wayland_server::protocol::wl_shm_pool::{self, WlShmPool};
use wayland_server::{
    Client, DataInit, Dispatch, Display, DisplayHandle, GlobalDispatch, ListeningSocket, New,
    Resource,
};

/// Twice as many pixels as units, as on a sharp screen.
const SCALE: i32 = 2;
const SIZE: (i32, i32) = (400, 300);
/// Right of another one.
pub const LEFT: i32 = 1000;

#[derive(Clone)]
pub struct Scene {
    /// On the whole desktop.
    pub at: (i32, i32),
    pub ground: u8,
    /// A black square of so many pixels with a white line around it, that
    /// points with its top left corner.
    pub pointer: Option<i32>,
    changed: u32,
}

struct Asked {
    frame: ZwlrScreencopyFrameV1,
    pointer: bool,
    /// In pixels.
    area: (i32, i32, i32, i32),
    buffer: Option<(WlBuffer, Option<u32>)>,
}

struct Desktop {
    scene: Arc<Mutex<Scene>>,
    asked: Vec<Asked>,
    copied: Arc<AtomicU32>,
}

pub struct StandIn {
    pub socket: PathBuf,
    scene: Arc<Mutex<Scene>>,
    pub copied: Arc<AtomicU32>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

fn lock(scene: &Mutex<Scene>) -> MutexGuard<'_, Scene> {
    scene.lock().unwrap_or_else(PoisonError::into_inner)
}

impl StandIn {
    pub fn start(name: &str) -> Self {
        let socket = std::env::temp_dir().join(format!("fh-{}-{name}", std::process::id()));
        let scene = Arc::new(Mutex::new(Scene {
            at: (LEFT + 100, 100),
            ground: 0x90,
            pointer: Some(20),
            changed: 0,
        }));
        let (copied, stop) = (Arc::<AtomicU32>::default(), Arc::<AtomicBool>::default());
        let listening = ListeningSocket::bind_absolute(socket.clone()).unwrap();
        let mut desktop = Desktop {
            scene: scene.clone(),
            asked: Vec::new(),
            copied: copied.clone(),
        };
        let ends = stop.clone();
        let thread = std::thread::spawn(move || {
            let mut display = Display::<Desktop>::new().unwrap();
            let mut handle = display.handle();
            handle.create_global::<Desktop, WlShm, _>(1, ());
            handle.create_global::<Desktop, WlOutput, _>(4, ());
            handle.create_global::<Desktop, ZxdgOutputManagerV1, _>(3, ());
            handle.create_global::<Desktop, ZwlrScreencopyManagerV1, _>(3, ());
            while !ends.load(Ordering::Relaxed) {
                if let Some(stream) = listening.accept().unwrap() {
                    handle.insert_client(stream, Arc::new(())).unwrap();
                }
                display.dispatch_clients(&mut desktop).unwrap();
                desktop.draw();
                display.flush_clients().unwrap();
                std::thread::sleep(Duration::from_millis(4));
            }
        });
        Self {
            socket,
            scene,
            copied,
            stop,
            thread: Some(thread),
        }
    }

    /// `drawn` says that this makes the desktop draw its screen anew, which a
    /// pointer that the card draws doesn't.
    pub fn change(&self, drawn: bool, change: impl FnOnce(&mut Scene)) {
        let mut scene = lock(&self.scene);
        change(&mut scene);
        scene.changed += u32::from(drawn);
    }

    pub fn at(&self) -> impl Fn() -> Option<(i32, i32)> + Send + use<> {
        let scene = self.scene.clone();
        move || Some(lock(&scene).at)
    }
}

impl Drop for StandIn {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        _ = self.thread.take().map(JoinHandle::join);
    }
}

impl Desktop {
    /// All copies that are due show the same moment.
    fn draw(&mut self) {
        let scene = lock(&self.scene).clone();
        self.asked.retain(|asked| {
            let Some((buffer, since)) = &asked.buffer else {
                return asked.frame.is_alive();
            };
            if since.is_some_and(|since| since == scene.changed) {
                return asked.frame.is_alive();
            }
            let memory = buffer.data::<Memory>().unwrap();
            paint(&scene, asked, memory);
            asked.frame.ready(0, 0, 1);
            self.copied.fetch_add(1, Ordering::Relaxed);
            false
        });
    }
}

fn paint(scene: &Scene, asked: &Asked, memory: &Memory) {
    let (left, top, width, height) = asked.area;
    assert_eq!((width, height, width * 4), memory.shape);
    // SAFETY: the test maps it too, and reads only after `ready`.
    let mut map = unsafe { MmapMut::map_mut(&memory.file) }.unwrap();
    let tip = ((scene.at.0 - LEFT) * SCALE, scene.at.1 * SCALE);
    for (n, pixel) in map.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let n = i32::try_from(n).unwrap();
        let (x, y) = (left + n % width - tip.0, top + n / width - tip.1);
        let side = scene.pointer.filter(|_| asked.pointer).unwrap_or(0);
        let inside = |x: i32, less: i32| (less..side - less).contains(&x);
        let level = match (inside(x, 0) && inside(y, 0), inside(x, 1) && inside(y, 1)) {
            (true, true) => 0,
            (true, false) => 0xFF,
            (false, _) => scene.ground,
        };
        pixel.copy_from_slice(&[level, level, level, 0xFF]);
    }
}

struct Memory {
    file: File,
    /// Width, height and stride.
    shape: (i32, i32, i32),
}

impl GlobalDispatch<WlShm, ()> for Desktop {
    fn bind(
        _: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        new: New<WlShm>,
        (): &(),
        init: &mut DataInit<'_, Self>,
    ) {
        init.init(new, ()).format(Format::Xrgb8888);
    }
}

impl Dispatch<WlShm, ()> for Desktop {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &WlShm,
        request: wl_shm::Request,
        (): &(),
        _: &DisplayHandle,
        init: &mut DataInit<'_, Self>,
    ) {
        if let wl_shm::Request::CreatePool { id, fd, .. } = request {
            init.init(id, fd);
        }
    }
}

impl Dispatch<WlShmPool, OwnedFd> for Desktop {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &WlShmPool,
        request: wl_shm_pool::Request,
        fd: &OwnedFd,
        _: &DisplayHandle,
        init: &mut DataInit<'_, Self>,
    ) {
        if let wl_shm_pool::Request::CreateBuffer {
            id,
            width,
            height,
            stride,
            ..
        } = request
        {
            let memory = Memory {
                file: File::from(fd.try_clone().unwrap()),
                shape: (width, height, stride),
            };
            init.init(id, memory);
        }
    }
}

impl GlobalDispatch<WlOutput, ()> for Desktop {
    fn bind(
        _: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        new: New<WlOutput>,
        (): &(),
        init: &mut DataInit<'_, Self>,
    ) {
        let output = init.init(new, ());
        let (make, model) = (String::new(), String::new());
        let normal = Transform::Normal;
        output.geometry(LEFT, 0, 0, 0, Subpixel::Unknown, make, model, normal);
        output.mode(Mode::Current, SIZE.0 * SCALE, SIZE.1 * SCALE, 60_000);
        output.name("DP-1".into());
        output.done();
    }
}

impl GlobalDispatch<ZxdgOutputManagerV1, ()> for Desktop {
    fn bind(
        _: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        new: New<ZxdgOutputManagerV1>,
        (): &(),
        init: &mut DataInit<'_, Self>,
    ) {
        init.init(new, ());
    }
}

impl Dispatch<ZxdgOutputManagerV1, ()> for Desktop {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &ZxdgOutputManagerV1,
        request: places::Request,
        (): &(),
        _: &DisplayHandle,
        init: &mut DataInit<'_, Self>,
    ) {
        if let places::Request::GetXdgOutput { id, output } = request {
            let place = init.init(id, ());
            place.logical_position(LEFT, 0);
            place.logical_size(SIZE.0, SIZE.1);
            output.done();
        }
    }
}

impl GlobalDispatch<ZwlrScreencopyManagerV1, ()> for Desktop {
    fn bind(
        _: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        new: New<ZwlrScreencopyManagerV1>,
        (): &(),
        init: &mut DataInit<'_, Self>,
    ) {
        init.init(new, ());
    }
}

impl Dispatch<ZwlrScreencopyManagerV1, ()> for Desktop {
    fn request(
        desktop: &mut Self,
        _: &Client,
        _: &ZwlrScreencopyManagerV1,
        request: copies::Request,
        (): &(),
        _: &DisplayHandle,
        init: &mut DataInit<'_, Self>,
    ) {
        if let copies::Request::CaptureOutputRegion {
            frame,
            overlay_cursor,
            x,
            y,
            width,
            height,
            ..
        } = request
        {
            let frame = init.init(frame, ());
            let area = (x * SCALE, y * SCALE, width * SCALE, height * SCALE);
            let side = |n: i32| u32::try_from(n).unwrap();
            let (width, height) = (side(area.2), side(area.3));
            frame.buffer(Format::Xrgb8888, width, height, width * 4);
            frame.buffer_done();
            desktop.asked.push(Asked {
                frame,
                pointer: overlay_cursor != 0,
                area,
                buffer: None,
            });
        }
    }
}

impl Dispatch<ZwlrScreencopyFrameV1, ()> for Desktop {
    fn request(
        desktop: &mut Self,
        _: &Client,
        proxy: &ZwlrScreencopyFrameV1,
        request: frame::Request,
        (): &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        let changed = lock(&desktop.scene).changed;
        let asked = desktop.asked.iter_mut().find(|asked| asked.frame == *proxy);
        match (request, asked) {
            (frame::Request::Copy { buffer }, Some(asked)) => asked.buffer = Some((buffer, None)),
            (frame::Request::CopyWithDamage { buffer }, Some(asked)) => {
                asked.buffer = Some((buffer, Some(changed)));
            }
            _ => {}
        }
    }
}

macro_rules! deaf {
    ($($object:ty, $request:ty, $data:ty;)*) => {
        $(impl Dispatch<$object, $data> for Desktop {
            fn request(
                _: &mut Self,
                _: &Client,
                _: &$object,
                _: $request,
                _: &$data,
                _: &DisplayHandle,
                _: &mut DataInit<'_, Self>,
            ) {
            }
        })*
    };
}
deaf! {
    WlOutput, wl_output::Request, ();
    ZxdgOutputV1, zxdg_output_v1::Request, ();
    WlBuffer, wl_buffer::Request, Memory;
}
