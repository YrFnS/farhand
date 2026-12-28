//! What the pointer looks like. No desktop says it: Hyprland's
//! `ext-image-copy-capture`, which is made for this, gives an empty picture
//! as of 0.57. So a small part of the screen is copied twice, with the
//! pointer and without it, and the difference is the pointer.
//!
//! Hyprland draws a whole screen anew for a copy. So one is taken when the
//! pointer has come to rest in a new place, and after that only when the
//! screen changes by itself.

mod lift;

use std::mem;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use farhand_platform::{PixelFormat, PointerShape, Result};
use farhand_proto::PointerLook;
use wayland_client::protocol::wl_output::Transform;
use wayland_protocols_wlr::screencopy::v1::client::zwlr_screencopy_manager_v1::ZwlrScreencopyManagerV1;

use self::lift::{Lifted, Pair, Seen};
use super::Desk;
use super::memory::{MemoryPool, Shared};
use super::shot::{Shot, Stage};
use super::turn;
use crate::outputs::Outputs;
use crate::place::Place;
use crate::wire::{ANSWER, Link, lacking};

/// How often to look where the pointer is.
const LOOK_EVERY: Duration = Duration::from_millis(40);
/// The shortest time between two looks, while something changes.
const SOON: Duration = Duration::from_millis(150);
/// The longest, when looking brings nothing new, as over a film.
const LATE: Duration = Duration::from_secs(1);
/// Nobody wants to know any more.
const UNASKED: Duration = Duration::from_secs(2);
/// After something went wrong, as on a desktop that can't do this.
const REST: Duration = Duration::from_secs(10);
/// A copy that takes longer is of a screen that sleeps.
const COPY: Duration = Duration::from_millis(500);
/// How far around the pointer to copy, in the units it moves in.
const AROUND: i32 = 64;

/// Where the pointer is on the whole desktop, or `None` where nobody says.
pub type Whereabouts = Box<dyn Fn() -> Option<(i32, i32)> + Send>;

/// Looks at the pointer on a thread of its own, for as long as someone asks.
pub struct PointerWatch {
    place: Place,
    shared: Arc<Mutex<Watch>>,
}

struct Watch {
    shape: Option<PointerShape>,
    asked: Instant,
    runs: bool,
    not_before: Option<Instant>,
}

fn lock(watch: &Mutex<Watch>) -> MutexGuard<'_, Watch> {
    watch.lock().unwrap_or_else(PoisonError::into_inner)
}

impl PointerWatch {
    pub fn new(place: Place) -> Self {
        Self {
            place,
            shared: Arc::new(Mutex::new(Watch {
                shape: None,
                asked: Instant::now(),
                runs: false,
                not_before: None,
            })),
        }
    }

    /// What was seen last. Costs nothing, and keeps the thread looking.
    pub fn shape(&self, whereabouts: impl FnOnce() -> Whereabouts) -> Option<PointerShape> {
        let mut watch = lock(&self.shared);
        watch.asked = Instant::now();
        let rests = watch.not_before.is_some_and(|when| Instant::now() < when);
        if !watch.runs && !rests {
            let (place, shared) = (self.place.clone(), Arc::clone(&self.shared));
            let whereabouts = whereabouts();
            watch.runs = thread::Builder::new()
                .name("farhand-pointer".into())
                .spawn(move || {
                    let failed = look_on(&place, &whereabouts, &shared).is_err();
                    let mut watch = lock(&shared);
                    watch.runs = false;
                    watch.shape = None;
                    watch.not_before = failed.then(|| Instant::now() + REST);
                })
                .is_ok();
        }
        watch.shape.clone()
    }
}

fn look_on(place: &Place, whereabouts: &Whereabouts, shared: &Mutex<Watch>) -> Result<()> {
    let whereabouts = || whereabouts().ok_or_else(|| lacking("see where the pointer is"));
    let mut eye = Eye::open(place)?;
    let mut at = whereabouts()?;
    // Ready once the screen has changed.
    let mut change: Option<Copy> = None;
    let mut due = Some(Instant::now());
    let (mut last, mut pause, mut again) = (Instant::now(), SOON, true);
    while lock(shared).asked.elapsed() < UNASKED {
        let changed = match &change {
            Some(copy) => eye.settle(&copy.shot, LOOK_EVERY)?,
            None => {
                thread::sleep(LOOK_EVERY);
                false
            }
        };
        let now = whereabouts()?;
        if now != at {
            // On its way. Copies would show it somewhere else.
            (at, change) = (now, None);
            (due, pause, again) = (Some(Instant::now()), SOON, true);
            // Most programs that hide it show it again with the first move.
            let mut shared = lock(shared);
            if let Some(PointerShape::Look(PointerLook::Hidden)) = shared.shape {
                shared.shape = eye.known.as_ref().map(|(_, shape)| shape.clone());
            }
            continue;
        }
        if changed {
            (due, change) = (Some(last + pause), None);
        }
        if due.is_none_or(|due| Instant::now() < due) {
            continue;
        }
        // First this, so that no change is missed while looking.
        if change.is_none() {
            change = eye.copy(at, false, true)?;
        }
        let seen = eye.look(at)?;
        last = Instant::now();
        // A program may be slow to say what the pointer is over it.
        due = mem::take(&mut again).then(|| last + SOON);
        if let Some(shape) = seen
            && whereabouts()? == at
        {
            let mut shared = lock(shared);
            let news = shared.shape.as_ref() != Some(&shape);
            pause = if news { SOON } else { (pause * 2).min(LATE) };
            shared.shape = Some(shape);
        } else {
            pause = (pause * 2).min(LATE);
        }
    }
    Ok(())
}

/// A part of the screen around the pointer.
struct Copy {
    shot: Shot,
    memory: Arc<Shared>,
    /// Where the pointer is in it, in pixels.
    hot: (usize, usize),
    /// The screen's, in percent.
    scale: u16,
}

struct Eye {
    link: Link<Desk>,
    manager: ZwlrScreencopyManagerV1,
    outputs: Outputs,
    pool: MemoryPool,
    /// Hyprland takes both copies of the same moment. Where the pointer is
    /// drawn into the screen for one, it would be in both.
    together: bool,
    known: Option<(Lifted, PointerShape)>,
}

impl Eye {
    fn open(place: &Place) -> Result<Self> {
        let link = Link::open(place, Desk)?;
        let manager = link
            .bind::<ZwlrScreencopyManagerV1>(3)
            .filter(|manager| wayland_client::Proxy::version(manager) >= 3)
            .ok_or_else(|| lacking("see the screen"))?;
        Ok(Self {
            pool: MemoryPool::open(&link)?,
            link,
            manager,
            outputs: Outputs::default(),
            together: place.hyprland.is_some(),
            known: None,
        })
    }

    /// Asks for a copy, at once or when the screen changes. `None` where there
    /// is nothing to copy, or no way that this knows.
    fn copy(&mut self, at: (i32, i32), pointer: bool, changed: bool) -> Result<Option<Copy>> {
        let outputs = self.outputs.refresh(&mut self.link)?;
        let found = outputs.iter().find_map(|output| {
            let info = output.info();
            let (left, top) = info.position;
            let (width, height) = info.logical?;
            let (width, height) = (width as i32, height as i32);
            let (x, y) = (at.0 - left, at.1 - top);
            let inside = (0..width).contains(&x) && (0..height).contains(&y);
            // A turned screen's parts are counted another way by each version.
            let plain = info.transform == Transform::Normal;
            (inside && plain).then(|| (output.proxy.clone(), info.scale(), (width, height), (x, y)))
        });
        let Some((output, scale, size, (x, y))) = found else {
            return Ok(None);
        };
        let (left, top) = ((x - AROUND).max(0), (y - AROUND).max(0));
        let wide = (x + AROUND).min(size.0) - left;
        let high = (y + AROUND).min(size.1) - top;
        let handle = self.link.handle();
        let shot = Shot::new(|notes| {
            let pointer = i32::from(pointer);
            self.manager
                .capture_output_region(pointer, &output, left, top, wide, high, &handle, notes)
        });
        self.link.wait(Instant::now() + ANSWER, |_| {
            shot.notes().stage != Stage::New
        })?;
        let Some(shape) = shot.notes().memory else {
            return Ok(None);
        };
        let Some(memory) = self.pool.take(&self.link, shape)? else {
            return Ok(None);
        };
        if changed {
            shot.proxy().copy_with_damage(&memory.buffer);
        } else {
            shot.proxy().copy(&memory.buffer);
        }
        self.link.flush()?;
        let pixel = |part: i32| (f64::from(part) * scale) as usize;
        Ok(Some(Copy {
            shot,
            memory,
            hot: (pixel(x - left), pixel(y - top)),
            scale: (scale * 100.0).round() as u16,
        }))
    }

    fn settle(&mut self, shot: &Shot, most: Duration) -> Result<bool> {
        self.link.wait(Instant::now() + most, |_| {
            matches!(shot.notes().stage, Stage::Ready(_) | Stage::Failed)
        })
    }

    /// `None` says that it can't be told from what is there.
    fn look(&mut self, at: (i32, i32)) -> Result<Option<PointerShape>> {
        let Some(without) = self.copy(at, false, false)? else {
            return Ok(None);
        };
        if !self.together && !self.settle(&without.shot, COPY)? {
            return Ok(None);
        }
        let Some(with) = self.copy(at, true, false)? else {
            return Ok(None);
        };
        let there = self.settle(&without.shot, COPY)? && self.settle(&with.shot, COPY)?;
        Ok(there.then(|| self.judge(&with, &without)).flatten())
    }

    fn judge(&mut self, with: &Copy, without: &Copy) -> Option<PointerShape> {
        let (hot, scale) = (with.hot, with.scale);
        let (with, size) = read(with)?;
        let (without, other) = read(without)?;
        if size != other || hot.0 >= size.0 || hot.1 >= size.1 {
            return None;
        }
        let pair = Pair {
            with: &with,
            without: &without,
            size,
            hot,
        };
        let known = self.known.as_ref();
        match lift::look(&pair, known.map(|(lifted, _)| lifted)) {
            // Before any was seen, it may be a desktop that never draws it.
            Seen::Nothing => known.map(|_| PointerShape::Look(PointerLook::Hidden)),
            Seen::Known => known.map(|(_, shape)| shape.clone()),
            Seen::New(lifted) => {
                let shape = PointerShape::Picture(Arc::new(lifted.picture(scale)?));
                self.known = Some((lifted, shape.clone()));
                Some(shape)
            }
            Seen::Unclear => None,
        }
    }
}

/// The copy the right way up, as red, green, blue and one more byte.
fn read(copy: &Copy) -> Option<(Vec<u8>, (usize, usize))> {
    let notes = copy.shot.notes();
    let shape = notes.memory?;
    if !matches!(notes.stage, Stage::Ready(_)) {
        return None;
    }
    let mut out = Vec::new();
    let bytes = (*copy.memory).as_ref();
    let turned = turn::finish(
        bytes,
        &shape,
        Transform::Normal,
        notes.upside_down,
        &mut out,
    );
    let ((width, height), format) = turned?;
    match format {
        PixelFormat::Rgbx => {}
        PixelFormat::Bgrx => {
            let (pixels, _) = out.as_chunks_mut::<4>();
            pixels.iter_mut().for_each(|pixel| pixel.swap(0, 2));
        }
        PixelFormat::Nv12 | PixelFormat::I420 => return None,
    }
    Some((out, (width as usize, height as usize)))
}

#[cfg(test)]
#[path = "watch_tests.rs"]
mod tests;
