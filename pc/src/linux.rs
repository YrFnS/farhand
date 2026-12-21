//! Hyprland and other wlroots-style desktops: the screen through
//! `wlr-screencopy`, clicks through `wlr-virtual-pointer`.
//!
//! The picture goes through main memory here, which the real app will not
//! do. `feed` prints what that costs, so it can be taken off the result.

use std::fs::File;
use std::io::{ErrorKind, Write};
use std::os::fd::AsFd;
use std::process::ChildStdin;
use std::time::{Duration, Instant};

use memmap2::MmapMut;
use rustix::fs::{MemfdFlags, ftruncate, memfd_create};
use wayland_client::protocol::wl_buffer::WlBuffer;
use wayland_client::protocol::wl_output::{self, WlOutput};
use wayland_client::protocol::wl_pointer::ButtonState;
use wayland_client::protocol::wl_registry::{self, WlRegistry};
use wayland_client::protocol::wl_seat::WlSeat;
use wayland_client::protocol::wl_shm::{Format, WlShm};
use wayland_client::protocol::wl_shm_pool::WlShmPool;
use wayland_client::{Connection, Dispatch, EventQueue, Proxy, QueueHandle, WEnum, delegate_noop};
use wayland_protocols_wlr::screencopy::v1::client::zwlr_screencopy_frame_v1::{
    self as frame, ZwlrScreencopyFrameV1,
};
use wayland_protocols_wlr::screencopy::v1::client::zwlr_screencopy_manager_v1::ZwlrScreencopyManagerV1;
use wayland_protocols_wlr::virtual_pointer::v1::client::zwlr_virtual_pointer_manager_v1::ZwlrVirtualPointerManagerV1;
use wayland_protocols_wlr::virtual_pointer::v1::client::zwlr_virtual_pointer_v1::ZwlrVirtualPointerV1;

use crate::{Options, Result};

const BYTES_PER_PIXEL: u32 = 4;
const LEFT_BUTTON: u32 = 0x110;
/// The largest pipe an ordinary user may ask for by default.
const PIPE_SIZE: usize = 1 << 20;

pub fn probe_input(options: &Options, (width, height): (u32, u32)) -> Vec<String> {
    let source = format!(
        "color=gray:size={width}x{height}:rate={},format=bgr0",
        options.fps
    );
    ["-f", "lavfi", "-i", &source].map(String::from).to_vec()
}

pub fn live_input(options: &Options, (width, height): (u32, u32)) -> Vec<String> {
    let (size, rate) = (format!("{width}x{height}"), options.fps.to_string());
    [
        "-f",
        "rawvideo",
        "-pixel_format",
        "bgr0",
        "-video_size",
        &size,
    ]
    .into_iter()
    .chain([
        "-framerate",
        &rate,
        "-probesize",
        "32",
        "-fflags",
        "nobuffer",
        "-i",
        "pipe:0",
    ])
    .map(String::from)
    .collect()
}

#[derive(Default)]
struct Desktop {
    outputs: Vec<(WlOutput, String)>,
    seat: Option<WlSeat>,
    shm: Option<WlShm>,
    capture: Option<ZwlrScreencopyManagerV1>,
    pointers: Option<ZwlrVirtualPointerManagerV1>,
    shape: Option<Shape>,
    upside_down: bool,
    state: State,
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum State {
    #[default]
    Waiting,
    Described,
    Copied,
    Failed,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Shape {
    format: WEnum<Format>,
    width: u32,
    height: u32,
    stride: u32,
}

impl Desktop {
    fn connect() -> Result<(Self, EventQueue<Self>)> {
        let connection = Connection::connect_to_env()
            .map_err(|e| format!("no Wayland desktop here ({e}); run it inside Hyprland"))?;
        let mut queue = connection.new_event_queue();
        connection.display().get_registry(&queue.handle(), ());
        let mut desktop = Self::default();
        queue.roundtrip(&mut desktop)?;
        queue.roundtrip(&mut desktop)?;
        Ok((desktop, queue))
    }

    fn output(&self, options: &Options) -> Result<WlOutput> {
        let named = |o: &&(WlOutput, String)| options.screen.as_ref().is_none_or(|n| *n == o.1);
        self.outputs
            .iter()
            .find(named)
            .map(|o| o.0.clone())
            .ok_or_else(|| {
                let names: Vec<&str> = self.outputs.iter().map(|o| o.1.as_str()).collect();
                format!("no such screen; there is {}", names.join(", ")).into()
            })
    }
}

impl Dispatch<WlRegistry, ()> for Desktop {
    fn event(
        desktop: &mut Self,
        registry: &WlRegistry,
        event: wl_registry::Event,
        (): &(),
        _: &Connection,
        handle: &QueueHandle<Self>,
    ) {
        let wl_registry::Event::Global {
            name,
            interface,
            version,
        } = event
        else {
            return;
        };
        if interface == WlOutput::interface().name {
            let output = registry.bind(name, version.min(4), handle, ());
            desktop.outputs.push((output, String::new()));
        } else if interface == WlSeat::interface().name {
            desktop.seat = Some(registry.bind(name, 1, handle, ()));
        } else if interface == WlShm::interface().name {
            desktop.shm = Some(registry.bind(name, 1, handle, ()));
        } else if interface == ZwlrScreencopyManagerV1::interface().name {
            desktop.capture = Some(registry.bind(name, version.min(3), handle, ()));
        } else if interface == ZwlrVirtualPointerManagerV1::interface().name {
            desktop.pointers = Some(registry.bind(name, version.min(2), handle, ()));
        }
    }
}

impl Dispatch<WlOutput, ()> for Desktop {
    fn event(
        desktop: &mut Self,
        output: &WlOutput,
        event: wl_output::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_output::Event::Name { name } = event
            && let Some(known) = desktop.outputs.iter_mut().find(|o| o.0 == *output)
        {
            known.1 = name;
        }
    }
}

impl Dispatch<ZwlrScreencopyFrameV1, ()> for Desktop {
    fn event(
        desktop: &mut Self,
        source: &ZwlrScreencopyFrameV1,
        event: frame::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            frame::Event::Buffer {
                format,
                width,
                height,
                stride,
            } => {
                desktop.shape = Some(Shape {
                    format,
                    width,
                    height,
                    stride,
                });
                // Before version 3 nothing marks the end of the description.
                if source.version() < 3 {
                    desktop.state = State::Described;
                }
            }
            frame::Event::BufferDone => desktop.state = State::Described,
            frame::Event::Flags {
                flags: WEnum::Value(flags),
            } => {
                desktop.upside_down = flags.contains(frame::Flags::YInvert);
            }
            frame::Event::Ready { .. } => desktop.state = State::Copied,
            frame::Event::Failed => desktop.state = State::Failed,
            _ => {}
        }
    }
}

delegate_noop!(Desktop: ignore WlSeat);
delegate_noop!(Desktop: ignore WlShm);
delegate_noop!(Desktop: ignore WlBuffer);
delegate_noop!(Desktop: WlShmPool);
delegate_noop!(Desktop: ZwlrScreencopyManagerV1);
delegate_noop!(Desktop: ZwlrVirtualPointerManagerV1);
delegate_noop!(Desktop: ZwlrVirtualPointerV1);

struct Capture {
    desktop: Desktop,
    queue: EventQueue<Desktop>,
    output: WlOutput,
    buffer: Option<(Shape, WlBuffer, MmapMut)>,
}

impl Capture {
    fn open(options: &Options) -> Result<Self> {
        let (desktop, queue) = Desktop::connect()?;
        let output = desktop.output(options)?;
        Ok(Self {
            desktop,
            queue,
            output,
            buffer: None,
        })
    }

    fn wait_for(&mut self, state: State) -> Result<()> {
        while self.desktop.state != state {
            if self.desktop.state == State::Failed {
                return Err("the desktop refused to copy the screen".into());
            }
            self.queue.blocking_dispatch(&mut self.desktop)?;
        }
        Ok(())
    }

    fn describe(&mut self) -> Result<(Shape, ZwlrScreencopyFrameV1)> {
        self.desktop.state = State::Waiting;
        let manager = self.desktop.capture.as_ref().ok_or(
            "this desktop has no wlr-screencopy; the test supports Hyprland and Sway only",
        )?;
        let source = manager.capture_output(1, &self.output, &self.queue.handle(), ());
        self.wait_for(State::Described)?;
        Ok((
            self.desktop
                .shape
                .ok_or("the desktop described no picture")?,
            source,
        ))
    }

    fn new_buffer(&self, shape: Shape) -> Result<(WlBuffer, MmapMut)> {
        let size = shape.stride * shape.height;
        let file = File::from(memfd_create("phase0", MemfdFlags::CLOEXEC)?);
        ftruncate(&file, u64::from(size))?;
        // SAFETY: only this process and the desktop hold the file, and the
        // desktop writes to it only between `copy` and `ready`, when this
        // process doesn't read it.
        let pixels = unsafe { MmapMut::map_mut(&file)? };
        let handle = self.queue.handle();
        let shm = self
            .desktop
            .shm
            .as_ref()
            .ok_or("the desktop has no wl_shm")?;
        let format = shape.format.into_result()?;
        let pool = shm.create_pool(file.as_fd(), size as i32, &handle, ());
        let (width, height) = (shape.width as i32, shape.height as i32);
        let buffer = pool.create_buffer(0, width, height, shape.stride as i32, format, &handle, ());
        pool.destroy();
        Ok((buffer, pixels))
    }

    /// Waits for the screen's next refresh and copies it.
    fn next(&mut self) -> Result<(Shape, &[u8])> {
        let (shape, source) = self.describe()?;
        if self.buffer.as_ref().is_none_or(|b| b.0 != shape) {
            let (buffer, pixels) = self.new_buffer(shape)?;
            if let Some((_, old, _)) = self.buffer.replace((shape, buffer, pixels)) {
                old.destroy();
            }
        }
        let buffer = self.buffer.as_ref().ok_or("no buffer")?.1.clone();
        source.copy(&buffer);
        let copied = self.wait_for(State::Copied);
        source.destroy();
        copied?;
        Ok((shape, &self.buffer.as_ref().ok_or("no buffer")?.2))
    }
}

pub fn screen_size(options: &Options) -> Result<(u32, u32)> {
    let mut capture = Capture::open(options)?;
    let (shape, source) = capture.describe()?;
    source.destroy();
    match shape.format {
        WEnum::Value(Format::Xrgb8888 | Format::Argb8888) => Ok((shape.width, shape.height)),
        other => Err(format!(
            "this screen hands out {other:?} pixels, which the test can't read; \
             turn off 10-bit colour for it"
        )
        .into()),
    }
}

pub fn feed(options: &Options, size: (u32, u32), mut encoder: ChildStdin) -> Result<()> {
    _ = rustix::pipe::fcntl_setpipe_size(&encoder, PIPE_SIZE);
    let mut capture = Capture::open(options)?;
    // A little under one frame, so a 60 Hz screen never loses a frame.
    let shortest = Duration::from_secs_f64(0.9 / f64::from(options.fps));
    let mut last: Option<Instant> = None;
    let (mut handed, mut spent) = (0_u32, Duration::ZERO);
    loop {
        let (shape, pixels) = capture.next()?;
        let now = Instant::now();
        if last.is_some_and(|l| now - l < shortest) {
            continue;
        }
        last = Some(now);
        if (shape.width, shape.height) != size {
            return Err("the screen changed size; connect again".into());
        }
        let row = (shape.width * BYTES_PER_PIXEL) as usize;
        let stride = shape.stride as usize;
        let written = if stride == row {
            encoder.write_all(&pixels[..row * size.1 as usize])
        } else {
            pixels
                .chunks_exact(stride)
                .try_for_each(|line| encoder.write_all(&line[..row]))
        };
        match written {
            Err(e) if e.kind() == ErrorKind::BrokenPipe => break,
            other => other?,
        }
        handed += 1;
        spent += now.elapsed();
    }
    if handed > 0 {
        let each = spent.as_secs_f64() * 1000.0 / f64::from(handed);
        println!("passing each picture to ffmpeg cost {each:.1} ms, which the real app avoids");
    }
    Ok(())
}

pub struct Mouse {
    desktop: Desktop,
    queue: EventQueue<Desktop>,
    pointer: ZwlrVirtualPointerV1,
    started: Instant,
}

impl Mouse {
    pub fn open(options: &Options) -> Result<Self> {
        let (desktop, queue) = Desktop::connect()?;
        let output = desktop.output(options)?;
        let pointers = desktop
            .pointers
            .as_ref()
            .ok_or("this desktop has no virtual pointer")?;
        let seat = desktop.seat.as_ref();
        let handle = queue.handle();
        let pointer = if pointers.version() >= 2 {
            pointers.create_virtual_pointer_with_output(seat, Some(&output), &handle, ())
        } else {
            pointers.create_virtual_pointer(seat, &handle, ())
        };
        let mut mouse = Self {
            desktop,
            queue,
            pointer,
            started: Instant::now(),
        };
        // The desktop drops a click that comes together with the pointer's
        // first move onto a window, so that move is made here.
        mouse.point(0);
        mouse.queue.roundtrip(&mut mouse.desktop)?;
        Ok(mouse)
    }

    fn point(&self, time: u32) {
        self.pointer.motion_absolute(time, 1, 1, 2, 2);
        self.pointer.frame();
    }

    /// A left click in the middle of the screen.
    pub fn click(&mut self) -> Result<()> {
        let time = self.started.elapsed().as_millis() as u32;
        self.point(time);
        for state in [ButtonState::Pressed, ButtonState::Released] {
            self.pointer.button(time, LEFT_BUTTON, state);
            self.pointer.frame();
        }
        self.queue.roundtrip(&mut self.desktop)?;
        Ok(())
    }
}
