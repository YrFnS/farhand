use std::sync::Arc;
use std::thread::sleep;
use std::time::{Duration, Instant};

use farhand_platform::{CaptureOptions, Error, Frame, Result, ScreenCapture};
use windows::Win32::Foundation::E_ACCESSDENIED;
use windows::Win32::Graphics::Dxgi::{
    DXGI_ERROR_DEVICE_HUNG, DXGI_ERROR_DEVICE_REMOVED, DXGI_ERROR_DEVICE_RESET,
    DXGI_ERROR_NOT_CURRENTLY_AVAILABLE, DXGI_ERROR_NOT_FOUND, DXGI_ERROR_SESSION_DISCONNECTED,
    DXGI_ERROR_UNSUPPORTED,
};

use super::canvas::Canvas;
use super::changes::{Changes, Report, When};
use super::duplication::{Duplication, Update, find};
use super::gpu::Gpu;
use super::pace::Pace;
use crate::awake::Awake;
use crate::clock;
use crate::errors::{failed, lost};
use crate::pointer_shown::PointerShown;
use crate::screens::ScreenList;

/// How long the screen may stay out of reach before that is an error. A mode
/// change takes a second or two.
const PATIENCE: Duration = Duration::from_secs(5);
const TRY_AGAIN: Duration = Duration::from_millis(50);
/// The first picture always comes, and never takes longer than this.
const FIRST: Duration = Duration::from_secs(3);
pub struct WindowsCapture {
    screens: Arc<ScreenList>,
    options: CaptureOptions,
    memory_only: bool,
    canvas: Canvas,
    /// `None` while Windows has taken the screen away.
    duplication: Option<Duplication>,
    changes: Changes,
    pace: Pace,
    size: (u32, u32),
    begun: bool,
    /// Since when there is no picture, and why.
    trouble: Option<(Instant, windows::core::Error)>,
    _awake: Awake,
    _shown: Option<PointerShown>,
}

impl WindowsCapture {
    /// With `memory_only` pictures come as [`Pixels::Cpu`], which costs a
    /// copy but works with every encoder. Otherwise they are textures.
    ///
    /// [`Pixels::Cpu`]: farhand_platform::Pixels::Cpu
    pub(crate) fn open(
        screens: Arc<ScreenList>,
        options: &CaptureOptions,
        memory_only: bool,
    ) -> Result<Self> {
        // First: there is no picture of a screen that sleeps.
        let awake = Awake::new();
        let place = screens.find(options.screen)?;
        let (adapter, _) = find(&place.device).map_err(|e| explain(&e))?;
        // A card whose driver just restarted may need another try.
        let gpu = Gpu::new(&adapter).map_err(|e| {
            if is_gone(&e) {
                card_gone(&e)
            } else {
                lost("the graphics card can't be used", &e)
            }
        })?;
        let duplication = Duplication::open(&gpu, &place.device).map_err(|e| explain(&e))?;
        let mut capture = Self::with(screens, options, memory_only, gpu, duplication, awake);
        // For a viewer that draws the pointer itself, too: programs hide what
        // they show at it, such as the names of buttons, while there is none.
        capture._shown = PointerShown::new();
        capture.size = (
            place.rect.width.unsigned_abs(),
            place.rect.height.unsigned_abs(),
        );
        Ok(capture)
    }

    fn with(
        screens: Arc<ScreenList>,
        options: &CaptureOptions,
        memory_only: bool,
        gpu: Gpu,
        duplication: Duplication,
        awake: Awake,
    ) -> Self {
        Self {
            screens,
            options: options.clone(),
            memory_only,
            canvas: Canvas::new(gpu),
            duplication: Some(duplication),
            changes: Changes::new(),
            pace: Pace::new(options.max_fps),
            size: (0, 0),
            begun: false,
            trouble: None,
            _awake: awake,
            _shown: None,
        }
    }

    /// Waits up to `left` for a change that shows. Gives when it happened, or
    /// `None` when there is none yet; then there may be time left.
    fn look(&mut self, left: Duration) -> Result<Option<Instant>> {
        if self.changes.redraw() {
            return Ok(Some(Instant::now()));
        }
        let Some(duplication) = &mut self.duplication else {
            self.reopen(left)?;
            return Ok(None);
        };
        match duplication.next(self.changes.wait(left, Instant::now())) {
            Ok(Some(update)) => self.apply(&update).or_else(|why| {
                self.stumble(why, left)?;
                Ok(None)
            }),
            Ok(None) => {
                let now = Instant::now();
                Ok(self.changes.settle(now).then_some(now))
            }
            Err(why) => {
                self.stumble(why, left)?;
                Ok(None)
            }
        }
    }

    fn apply(&mut self, update: &Update) -> windows::core::Result<Option<Instant>> {
        let Some(duplication) = &mut self.duplication else {
            return Ok(None);
        };
        let about = &update.about;
        let place = &about.PointerPosition;
        let corner = (place.Position.x, place.Position.y);
        let report = Report {
            drawn: about.LastPresentTime,
            pointed: about.LastMouseUpdateTime,
            corner: place.Visible.as_bool().then_some(corner),
            new_shape: about.PointerShapeBufferSize != 0,
        };
        if self.changes.is_new(&report) {
            let white = duplication.white();
            self.canvas.take(&update.screen, duplication.turn, white)?;
            self.trouble = None;
        }
        if report.new_shape
            && let Some(shape) = duplication.pointer(about)?
        {
            self.canvas.set_pointer(&shape)?;
        }
        let now = Instant::now();
        Ok(self.changes.note(&report, now).map(|when| match when {
            When::Ticks(ticks) => clock::at_ticks(ticks),
            When::Now => now,
        }))
    }

    /// Windows took the screen away: another mode, an admin prompt, the lock
    /// screen, a game that wants it all. Usually it comes back.
    fn stumble(&mut self, why: windows::core::Error, left: Duration) -> Result<()> {
        self.duplication = None;
        self.changes.restart();
        if is_gone(&why) {
            return Err(card_gone(&why));
        }
        match &mut self.trouble {
            Some((since, _)) if since.elapsed() > PATIENCE => return Err(explain(&why)),
            Some((_, last)) => {
                *last = why;
                sleep(left.min(TRY_AGAIN));
            }
            // At once, the first time.
            None => self.trouble = Some((Instant::now(), why)),
        }
        Ok(())
    }

    fn reopen(&mut self, left: Duration) -> Result<()> {
        let device = self.screens.find(self.options.screen);
        let opened = match device {
            Ok(place) => Duplication::open(&self.canvas.gpu, &place.device),
            Err(_) => Err(DXGI_ERROR_NOT_FOUND.into()),
        };
        match opened {
            Ok(duplication) => {
                self.duplication = Some(duplication);
                Ok(())
            }
            Err(why) => self.stumble(why, left),
        }
    }
}

impl ScreenCapture for WindowsCapture {
    fn size(&self) -> (u32, u32) {
        self.canvas.size().unwrap_or(self.size)
    }

    fn next_frame(&mut self, timeout: Duration) -> Result<Option<Frame>> {
        let start = Instant::now();
        // The wait for the pace comes first, and what changes meanwhile is
        // in the picture.
        let rest = self.pace.wait(start);
        if rest > timeout {
            sleep(timeout);
            return Ok(None);
        }
        sleep(rest);
        let deadline = start
            + if self.begun {
                timeout
            } else {
                timeout.max(FIRST)
            };
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            if let Some(captured) = self.look(left)? {
                let pointer = self.changes.pointer();
                let frame = self.canvas.frame(captured, pointer, self.memory_only);
                let frame = frame.map_err(|e| {
                    if is_gone(&e) {
                        card_gone(&e)
                    } else {
                        failed("the picture can't be copied", &e)
                    }
                })?;
                self.changes.drawn();
                self.pace.taken(Instant::now());
                self.begun = true;
                return Ok(frame);
            }
            if left.is_zero() {
                return match &self.trouble {
                    _ if self.begun => Ok(None),
                    Some((_, why)) => Err(explain(why)),
                    None => Err(Error::Lost(
                        "Windows gives no picture of that screen".into(),
                    )),
                };
            }
        }
    }

    fn set_pointer(&mut self, shown: bool) {
        self.changes.set_pointer(shown);
    }
}

/// The card's driver crashed or was replaced. Everything made on it is
/// useless now, the encoder too, so all of it has to be opened again.
fn is_gone(why: &windows::core::Error) -> bool {
    [
        DXGI_ERROR_DEVICE_REMOVED,
        DXGI_ERROR_DEVICE_RESET,
        DXGI_ERROR_DEVICE_HUNG,
    ]
    .contains(&why.code())
}

fn card_gone(why: &windows::core::Error) -> Error {
    lost("the graphics card's driver restarted", why)
}

/// All of these can pass by themselves: a change of the display's mode or of
/// the driver brings any of them. So each is worth another try, and the
/// viewer hears why there is no picture meanwhile.
fn explain(why: &windows::core::Error) -> Error {
    match why.code() {
        E_ACCESSDENIED => Error::Lost(
            "that PC shows its lock screen or asks for an administrator's yes, which farhand \
             can't show"
                .into(),
        ),
        DXGI_ERROR_NOT_FOUND => Error::Lost("that screen isn't connected any more".into()),
        DXGI_ERROR_SESSION_DISCONNECTED => {
            Error::Lost("nobody is signed in at that PC's own screen".into())
        }
        DXGI_ERROR_NOT_CURRENTLY_AVAILABLE => {
            Error::Lost("too many programs record that screen already. Close one".into())
        }
        DXGI_ERROR_UNSUPPORTED => Error::Lost(
            "Windows can't capture that screen from here. On a laptop with two graphics cards, \
             set farhand to the power saving one in Settings, Display, Graphics"
                .into(),
        ),
        _ => lost("that screen can't be captured", why),
    }
}

#[cfg(test)]
#[path = "source_tests.rs"]
mod tests;
