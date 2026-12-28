//! One screen's pictures through `wlr-screencopy`, which Hyprland and Sway
//! both have.
//!
//! The desktop only tells about a change while it is asked. So that none is
//! missed, a question stays open from one picture to the next. Where the
//! person wants fewer pictures than the screen shows, the question is asked
//! when the next one is due, and the last change is made up for by one more
//! picture when the screen comes to rest.

mod awake;
mod feedback;
mod gpu;
mod memory;
pub mod pointer;
mod route;
mod shot;
mod turn;

use std::path::Path;
use std::thread::sleep;
use std::time::{Duration, Instant};

use farhand_platform::{CaptureOptions, Error, Frame, Result, ScreenCapture};
use wayland_client::protocol::wl_buffer::WlBuffer;
use wayland_client::protocol::wl_shm::WlShm;
use wayland_client::protocol::wl_shm_pool::WlShmPool;
use wayland_protocols::wp::linux_dmabuf::zv1::client::zwp_linux_dmabuf_v1::ZwpLinuxDmabufV1;
use wayland_protocols_wlr::screencopy::v1::client::zwlr_screencopy_manager_v1::ZwlrScreencopyManagerV1;

use crate::hyprland;
use crate::outputs::{Names, Output, Outputs};
use crate::place::Place;
use crate::wire::{ANSWER, Link, ignore_events, lacking};
use route::{Buffer, Route};
use shot::{Shot, Stage};

/// One with the encoder, one being filled, and some for an encoder that works
/// on several.
const MOST_BUFFERS: usize = 5;
/// The first picture may wait for a person to say yes on the PC, or for a
/// screen to wake up.
const FIRST_PICTURE: Duration = Duration::from_secs(5);
/// How often a picture may fail in a row, and the pause between.
const TRIES: u32 = 5;
const RETRY: Duration = Duration::from_millis(30);

/// Takes no notes itself: each question has its own.
struct Desk;

ignore_events!(Desk: ZwlrScreencopyManagerV1, WlShm, WlShmPool, WlBuffer, ZwpLinuxDmabufV1);

/// A question to the desktop that hasn't been taken up yet.
struct Asked {
    shot: Shot,
    buffer: Buffer,
    /// Whether the screen seems to rest, so that the next question has to
    /// follow this one without a gap.
    rests: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum When {
    /// With the screen's next refresh, changed or not.
    Now,
    /// The same, of a screen that seems to rest.
    Rest,
    Changed,
}

enum Outcome {
    Picture(Asked, Instant),
    Failed,
    /// Another size or rotation: buffers and questions are out of date.
    Changed,
    Time,
}

pub struct Capture {
    link: Link<Desk>,
    manager: ZwlrScreencopyManagerV1,
    output: Output,
    changes: u32,
    route: Route,
    pointer: bool,
    asked: Option<Asked>,
    /// Described ahead of time, so that the next question costs no wait.
    next: Option<Shot>,
    /// `None` when the screen itself is slow enough.
    pace: Option<Duration>,
    refresh: Duration,
    due: Instant,
    first: bool,
    /// The next picture is wanted even if nothing changes.
    anyway: bool,
    /// When a rest long enough makes up for changes nobody asked about.
    settle: Option<Instant>,
    failures: u32,
}

impl Capture {
    pub(crate) fn open(
        place: &Place,
        names: &Names,
        options: &CaptureOptions,
        memory_only: bool,
    ) -> Result<Self> {
        let mut link = Link::open(place, Desk)?;
        // Version 3 is the first that can offer graphics buffers and says
        // when it has described everything.
        let manager = link
            .bind::<ZwlrScreencopyManagerV1>(3)
            .filter(|manager| wayland_client::Proxy::version(manager) >= 3)
            .ok_or_else(|| lacking("see the screen"))?;
        let mut outputs = Outputs::default();
        let output = names
            .find(options.screen, outputs.refresh(&mut link)?)
            .ok_or_else(|| Error::Lost("That screen isn't there any more.".into()))?;
        awake::keep_awake(&mut link, &output)?;
        let info = output.info();
        let upright = place
            .hyprland
            .as_deref()
            .is_some_and(hyprland::turns_pictures);
        let route = Route::open(&mut link, memory_only, upright)?;
        let refresh = match info.refresh {
            0 => 60_000.0,
            refresh => f64::from(refresh),
        } / 1000.0;
        let wanted = f64::from(options.max_fps.max(1));
        Ok(Self {
            changes: output.changes(),
            link,
            manager,
            output,
            route,
            pointer: true,
            asked: None,
            next: None,
            pace: (wanted < refresh * 0.95).then(|| Duration::from_secs_f64(1.0 / wanted)),
            refresh: Duration::from_secs_f64(1.0 / refresh),
            due: Instant::now(),
            first: true,
            anyway: true,
            settle: None,
            failures: 0,
        })
    }

    /// The device file of the graphics card the pictures are on, which has to
    /// encode them too. `None` when they go through main memory.
    pub fn render_node(&self) -> Option<&Path> {
        self.route.node()
    }

    /// Asks for a picture. False says that all buffers are still held.
    fn ask(&mut self, when: When) -> Result<bool> {
        self.asked = None;
        let shot = match self.next.take() {
            Some(shot) => shot,
            None => self.describe(),
        };
        let deadline = Instant::now() + ANSWER;
        if !self
            .link
            .wait(deadline, |_| shot.notes().stage != Stage::New)?
        {
            return Err(Error::Lost("The desktop doesn't respond.".into()));
        }
        // A failed one stays in `asked` for the wait to find.
        let buffer = if shot.notes().stage == Stage::Failed {
            Buffer::None
        } else {
            match self.route.take(&mut self.link, &shot.notes())? {
                Some(buffer) => buffer,
                None => {
                    self.next = Some(shot);
                    return Ok(false);
                }
            }
        };
        if let Some(target) = buffer.proxy() {
            match when {
                When::Now | When::Rest => shot.proxy().copy(target),
                When::Changed => shot.proxy().copy_with_damage(target),
            }
            self.next = Some(self.describe());
        }
        let rests = when == When::Rest;
        self.asked = Some(Asked {
            shot,
            buffer,
            rests,
        });
        self.link.flush()?;
        Ok(true)
    }

    fn describe(&self) -> Shot {
        let handle = self.link.handle();
        Shot::new(|notes| {
            self.manager
                .capture_output(i32::from(self.pointer), &self.output.proxy, &handle, notes)
        })
    }

    /// Waits for the picture that was asked for.
    fn answer(&mut self, until: Instant) -> Result<Outcome> {
        let Some(asked) = self.asked.take() else {
            return Ok(Outcome::Failed);
        };
        let (output, globals, changes) = (&self.output, self.link.globals.clone(), self.changes);
        self.link.wait(until, |_| {
            matches!(asked.shot.notes().stage, Stage::Ready(_) | Stage::Failed)
                || output.changes() != changes
                || !Outputs::is_here(output, &globals)
        })?;
        if !Outputs::is_here(&self.output, &self.link.globals) {
            return Err(Error::Lost("The screen was unplugged.".into()));
        }
        if self.output.changes() != self.changes {
            return Ok(Outcome::Changed);
        }
        match asked.shot.notes().stage {
            Stage::Ready(when) => Ok(Outcome::Picture(asked, when)),
            Stage::Failed => Ok(Outcome::Failed),
            Stage::New | Stage::Described => {
                self.asked = Some(asked);
                Ok(Outcome::Time)
            }
        }
    }

    fn failed(&mut self) -> Result<()> {
        self.failures += 1;
        if self.failures < TRIES {
            self.next = None;
            sleep(RETRY);
            return Ok(());
        }
        Err(if self.first {
            Error::NotAllowed(
                "The desktop refused to show its screen. If Hyprland's permissions are on, allow \
                 farhand to capture the screen there."
                    .into(),
            )
        } else {
            Error::Lost("The desktop stopped showing its screen.".into())
        })
    }

    /// Waits until the next picture may be taken. False says that `deadline`
    /// comes first.
    fn is_due(&mut self, deadline: Instant) -> bool {
        if self.pace.is_none() || self.anyway {
            return true;
        }
        let now = Instant::now();
        sleep(self.due.min(deadline).saturating_duration_since(now));
        self.due <= deadline
    }

    fn hand_out(&mut self, asked: Asked, when: Instant) -> Result<Option<Frame>> {
        let info = self.output.info();
        let notes = asked.shot.notes();
        self.settle = None;
        // Before the picture is worked on, which can take as long as the
        // screen's next one.
        if self.pace.is_none() || asked.rests {
            self.ask(When::Changed)?;
        }
        drop(asked.shot);
        let Some(frame) = self.route.finish(asked.buffer, &notes, &info, when)? else {
            self.asked = None;
            return Ok(None);
        };
        (self.first, self.anyway, self.failures) = (false, false, 0);
        if let Some(pace) = self.pace {
            // The screen refreshes when it wants. A picture that came late
            // doesn't move the later ones, so the average is right.
            self.due = (self.due + pace).max(Instant::now() + pace - self.refresh);
        }
        Ok(Some(frame))
    }
}

impl ScreenCapture for Capture {
    fn size(&self) -> (u32, u32) {
        self.output.info().size()
    }

    fn next_frame(&mut self, timeout: Duration) -> Result<Option<Frame>> {
        let called = Instant::now();
        let mut deadline = called + timeout;
        if self.first {
            deadline = deadline.max(called + FIRST_PICTURE);
        }
        if !self.is_due(deadline) {
            return Ok(None);
        }
        let mut when = if self.anyway {
            When::Rest
        } else {
            When::Changed
        };
        loop {
            if self.asked.is_none() {
                if !self.ask(when)? {
                    // The encoder still works on everything it was given.
                    if Instant::now() >= deadline {
                        return Ok(None);
                    }
                    sleep(Duration::from_millis(1));
                    continue;
                }
                // Something may have changed while no question was open.
                self.settle = (when == When::Changed).then(|| Instant::now() + 2 * self.refresh);
            }
            let until = self.settle.map_or(deadline, |settle| settle.min(deadline));
            when = When::Now;
            match self.answer(until)? {
                Outcome::Picture(asked, taken) => {
                    // The answer came long before the call: the screen may
                    // show something newer by now.
                    if taken + self.refresh < called {
                        continue;
                    }
                    if let Some(frame) = self.hand_out(asked, taken)? {
                        return Ok(Some(frame));
                    }
                }
                Outcome::Failed => self.failed()?,
                Outcome::Changed => {
                    self.changes = self.output.changes();
                    self.next = None;
                }
                Outcome::Time if Instant::now() < deadline => {
                    self.asked = None;
                    self.settle = None;
                    when = When::Rest;
                }
                Outcome::Time if self.first => {
                    return Err(Error::Lost(
                        "The screen gives no picture. It may be switched off, or Hyprland is \
                         asking on the PC whether farhand may see it."
                            .into(),
                    ));
                }
                Outcome::Time => return Ok(None),
            }
        }
    }

    fn set_pointer(&mut self, shown: bool) {
        if shown != self.pointer {
            self.pointer = shown;
            // Both were asked for with the pointer as it was.
            (self.asked, self.next) = (None, None);
            self.anyway = true;
        }
    }
}

#[cfg(test)]
#[path = "../capture_tests.rs"]
mod tests;
