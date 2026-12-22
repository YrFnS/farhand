//! Puts pictures on the screen, on a thread of its own: it waits for the
//! graphics card and the monitor, so that the keyboard and mouse never do.

use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};

use farhand_platform::Frame;
use winit::window::Window;

use super::gpu::Gpu;
use super::soft::Soft;
use crate::input::view::Rect;

/// What the overlay looks like, four bytes a pixel, red first, already
/// multiplied by its alpha.
#[derive(Default)]
pub struct Layer {
    pub size: (u32, u32),
    pub pixels: Vec<u8>,
    /// Which rows have anything on them.
    pub rows: Vec<bool>,
    /// Which part changed since it was drawn last: left, top, right, bottom.
    pub changed: Option<[u32; 4]>,
}

impl Layer {
    pub fn touch(&mut self, area: [u32; 4]) {
        if area[0] >= area[2] || area[1] >= area[3] {
            return;
        }
        self.changed = Some(match self.changed {
            None => area,
            Some(old) => [
                old[0].min(area[0]),
                old[1].min(area[1]),
                old[2].max(area[2]),
                old[3].max(area[3]),
            ],
        });
    }
}

/// Where things go in the window, in its pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    pub window: (u32, u32),
    pub picture: Rect,
}

#[derive(Default)]
struct Next {
    /// Only the newest. One that nobody saw yet is replaced.
    frame: Option<(Frame, u64)>,
    place: Option<Place>,
    /// Something else than the frame changed.
    stale: bool,
    /// The picture stopped: show none.
    blank: bool,
    over: bool,
}

struct Shared {
    next: Mutex<Next>,
    wake: Condvar,
    layer: Mutex<Layer>,
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Hands work to the painter from any thread.
#[derive(Clone)]
pub struct Canvas(Arc<Shared>);

impl Canvas {
    pub fn frame(&self, frame: Frame, seq: u64) {
        locked(&self.0.next).frame = Some((frame, seq));
        self.0.wake.notify_one();
    }

    pub fn place(&self, place: Place) {
        let mut next = locked(&self.0.next);
        if next.place != Some(place) {
            next.place = Some(place);
            next.stale = true;
            self.0.wake.notify_one();
        }
    }

    pub fn blank(&self) {
        let mut next = locked(&self.0.next);
        next.frame = None;
        next.blank = true;
        self.0.wake.notify_one();
    }

    /// Changes the overlay and shows it.
    pub fn draw_layer(&self, draw: impl FnOnce(&mut Layer)) {
        draw(&mut locked(&self.0.layer));
        self.refresh();
    }

    pub fn refresh(&self) {
        locked(&self.0.next).stale = true;
        self.0.wake.notify_one();
    }
}

/// Said in the numbers over the picture.
const SOFT: &str = "Drawn by the processor";

enum Brush {
    Gpu(Box<Gpu>),
    Soft(Box<Soft>),
}

type OnShown = Arc<dyn Fn(u64) + Send + Sync>;
type OnTrouble = Arc<dyn Fn(String) + Send + Sync>;

/// Stops the thread when it is dropped, before the window goes.
pub struct Painter {
    pub canvas: Canvas,
    thread: Option<JoinHandle<()>>,
    pub with: String,
    on_shown: OnShown,
    on_trouble: OnTrouble,
}

impl Painter {
    /// `on_shown` is told the number of each picture that was presented, on
    /// the painter's thread, and `on_trouble` why it had to stop.
    pub fn start(
        window: &Arc<Window>,
        on_shown: impl Fn(u64) + Send + Sync + 'static,
        on_trouble: impl Fn(String) + Send + Sync + 'static,
    ) -> Result<Self, String> {
        let shared = Arc::new(Shared {
            next: Mutex::default(),
            wake: Condvar::new(),
            layer: Mutex::default(),
        });
        let mut painter = Self {
            canvas: Canvas(shared),
            thread: None,
            with: String::new(),
            on_shown: Arc::new(on_shown),
            on_trouble: Arc::new(on_trouble),
        };
        match Gpu::new(window) {
            Ok(gpu) => {
                painter.with = gpu.name.clone();
                painter.run(Brush::Gpu(Box::new(gpu)))?;
            }
            Err(why) => painter.fall_back(window, &why)?,
        }
        Ok(painter)
    }

    pub fn is_soft(&self) -> bool {
        self.with == SOFT
    }

    /// Goes on without the graphics card.
    pub fn fall_back(&mut self, window: &Arc<Window>, why: &str) -> Result<(), String> {
        eprintln!("farhand: pictures are drawn without a graphics card: {why}");
        self.stop();
        self.with = SOFT.into();
        self.run(Brush::Soft(Box::new(Soft::new(window)?)))?;
        self.canvas.refresh();
        Ok(())
    }

    fn run(&mut self, brush: Brush) -> Result<(), String> {
        let shared = Arc::clone(&self.canvas.0);
        locked(&shared.next).over = false;
        let (on_shown, on_trouble) = (Arc::clone(&self.on_shown), Arc::clone(&self.on_trouble));
        let thread = thread::Builder::new()
            .name("farhand-paint".into())
            .spawn(move || {
                if let Err(why) = paint(&shared, brush, &*on_shown) {
                    on_trouble(why);
                }
            })
            .map_err(|error| format!("The picture can't be shown: {error}"))?;
        self.thread = Some(thread);
        Ok(())
    }

    fn stop(&mut self) {
        locked(&self.canvas.0.next).over = true;
        self.canvas.0.wake.notify_one();
        if let Some(thread) = self.thread.take() {
            // A panic there has already been printed.
            let _ = thread.join();
        }
    }
}

impl Drop for Painter {
    fn drop(&mut self) {
        self.stop();
    }
}

fn paint(shared: &Shared, mut brush: Brush, on_shown: &dyn Fn(u64)) -> Result<(), String> {
    loop {
        let (frame, place, blank) = {
            let mut next = locked(&shared.next);
            while !next.over && !next.blank && !next.stale && next.frame.is_none() {
                next = shared
                    .wake
                    .wait(next)
                    .unwrap_or_else(PoisonError::into_inner);
            }
            if next.over {
                return Ok(());
            }
            next.stale = false;
            (
                next.frame.take(),
                next.place,
                std::mem::take(&mut next.blank),
            )
        };
        let Some(place) = place.filter(|place| place.window.0 > 0 && place.window.1 > 0) else {
            continue;
        };
        let (frame, seq) = frame.unzip();
        let drawn = match &mut brush {
            Brush::Gpu(gpu) => {
                if blank {
                    gpu.blank();
                }
                gpu.draw(frame.as_ref(), place, &shared.layer)?
            }
            Brush::Soft(soft) => {
                if blank {
                    soft.blank();
                }
                soft.draw(frame, place, &shared.layer)?
            }
        };
        if let Some(seq) = seq.filter(|_| drawn) {
            on_shown(seq);
        }
    }
}
