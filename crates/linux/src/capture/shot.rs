//! One picture on its way: what the desktop said about it so far.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use rustix::time::{ClockId, clock_gettime};
use wayland_client::{Connection, Dispatch, QueueHandle, WEnum};
use wayland_protocols_wlr::screencopy::v1::client::zwlr_screencopy_frame_v1::{
    self as frame, ZwlrScreencopyFrameV1,
};

use super::Desk;
use super::turn::Shape;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    /// Not described yet.
    New,
    Described,
    Ready(Instant),
    Failed,
}

/// A buffer on the graphics card, as the desktop wants it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GpuShape {
    /// A `DRM_FORMAT_` code.
    pub fourcc: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Copy)]
pub struct Notes {
    pub stage: Stage,
    pub memory: Option<Shape>,
    pub gpu: Option<GpuShape>,
    pub upside_down: bool,
}

pub struct Shot {
    proxy: ZwlrScreencopyFrameV1,
    notes: Arc<Mutex<Notes>>,
}

impl Shot {
    /// `ask` sends the request that makes the desktop describe a picture.
    pub fn new(ask: impl FnOnce(Arc<Mutex<Notes>>) -> ZwlrScreencopyFrameV1) -> Self {
        let notes = Arc::new(Mutex::new(Notes {
            stage: Stage::New,
            memory: None,
            gpu: None,
            upside_down: false,
        }));
        Self {
            proxy: ask(notes.clone()),
            notes,
        }
    }

    pub fn proxy(&self) -> &ZwlrScreencopyFrameV1 {
        &self.proxy
    }

    pub fn notes(&self) -> Notes {
        *self.notes.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Also takes back a request that wasn't answered.
impl Drop for Shot {
    fn drop(&mut self) {
        self.proxy.destroy();
    }
}

impl Dispatch<ZwlrScreencopyFrameV1, Arc<Mutex<Notes>>> for Desk {
    fn event(
        _: &mut Self,
        _: &ZwlrScreencopyFrameV1,
        event: frame::Event,
        notes: &Arc<Mutex<Notes>>,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let mut notes = notes.lock().unwrap_or_else(PoisonError::into_inner);
        #[expect(
            clippy::wildcard_enum_match_arm,
            reason = "which parts changed doesn't matter here"
        )]
        match event {
            frame::Event::Buffer {
                format: WEnum::Value(format),
                width,
                height,
                stride,
            } => {
                notes.memory = Some(Shape {
                    format,
                    width,
                    height,
                    stride,
                });
            }
            frame::Event::LinuxDmabuf {
                format,
                width,
                height,
            } => {
                notes.gpu = Some(GpuShape {
                    fourcc: format,
                    width,
                    height,
                });
            }
            frame::Event::BufferDone => notes.stage = Stage::Described,
            frame::Event::Flags {
                flags: WEnum::Value(flags),
            } => notes.upside_down = flags.contains(frame::Flags::YInvert),
            frame::Event::Ready {
                tv_sec_hi,
                tv_sec_lo,
                tv_nsec,
            } => {
                let seconds = u64::from(tv_sec_hi) << 32 | u64::from(tv_sec_lo);
                notes.stage = Stage::Ready(when(seconds, tv_nsec));
            }
            frame::Event::Failed => notes.stage = Stage::Failed,
            _ => {}
        }
    }
}

/// The desktop's time as ours. Desktops use the monotonic clock, which is
/// also what `Instant` reads; a time that makes no sense there becomes now.
fn when(seconds: u64, nanoseconds: u32) -> Instant {
    let clock = clock_gettime(ClockId::Monotonic);
    let now = Instant::now();
    let passed = Duration::try_from(clock)
        .ok()
        .and_then(|clock| {
            let said = Duration::from_secs(seconds)
                .checked_add(Duration::from_nanos(nanoseconds.into()))?;
            clock.checked_sub(said)
        })
        .filter(|passed| *passed < Duration::from_secs(60))
        .unwrap_or_default();
    now.checked_sub(passed).unwrap_or(now)
}
