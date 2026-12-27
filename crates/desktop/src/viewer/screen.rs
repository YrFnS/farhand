//! One viewer's window: what it shows and what it sends.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::{Duration, Instant};

use farhand_core::Stats;
use farhand_proto::{
    DeviceId, DeviceInfo, InputEvent, Platform, Rights, Screen as HostScreen, ScreenId, VideoParams,
};
use winit::window::{Fullscreen, Window};

use super::overlay::Overlay;
use super::paint::{Painter, Place};
use super::pointer::Pointer;
use super::session::Session;
use crate::backoff::Backoff;
use crate::input::router::{Local, Router};
use crate::input::view::View;
use crate::lang::tr;
use crate::net::Peer;
use crate::prefs::Size;
use crate::sys::grab::Grab;
use crate::{app, words};

/// How long a short message stays.
const TOAST: Duration = Duration::from_secs(5);

#[derive(Clone)]
pub struct Quality {
    pub size: Size,
    pub fps: u16,
    pub kbps: u32,
}

#[derive(Clone)]
pub struct Wants {
    pub quality: Quality,
    pub sound: bool,
    pub stats: bool,
    pub grab: bool,
    /// This PC draws the pointer over the picture.
    pub pointer: bool,
}

pub(super) fn current(now: &Mutex<Weak<Peer>>) -> MutexGuard<'_, Weak<Peer>> {
    now.lock().unwrap_or_else(PoisonError::into_inner)
}

pub struct Screen {
    // Dropped first, because its thread draws on the window.
    pub(super) painter: Painter,
    pub(super) grab: Grab,
    pub window: Arc<Window>,
    pub(super) overlay: Overlay,
    pub device: DeviceId,
    pub(super) name: String,
    pub(super) session: Option<Session>,
    /// The same session, for the painter's thread.
    pub(super) now: Arc<Mutex<Weak<Peer>>>,
    pub(super) host: Option<DeviceInfo>,
    pub(super) rights: Rights,
    pub(super) screens: Vec<HostScreen>,
    pub(super) screen: ScreenId,
    pub(super) video: Option<VideoParams>,
    pub(super) wants: Wants,
    pub(super) view: View,
    pub(super) router: Router,
    pub(super) mouse: super::mouse::Mouse,
    pub(super) pointer: Pointer,
    pub(super) backoff: Backoff,
    pub(super) retry_at: Option<Instant>,
    /// The network ended it, nobody else.
    pub(super) broken: bool,
    pub(super) toast_until: Option<Instant>,
}

impl Screen {
    pub fn new(
        window: Arc<Window>,
        device: DeviceId,
        name: String,
        wants: Wants,
    ) -> Result<Self, String> {
        let id = window.id();
        let now = Arc::new(Mutex::new(Weak::new()));
        let overlay = Overlay::new()
            .map_err(|error| tr!("The viewer can't be opened: {why}", why = error))?;
        let painter = Painter::start(
            &window,
            {
                let now = Arc::clone(&now);
                move |seq| {
                    if let Some(peer) = current(&now).upgrade() {
                        peer.shown(seq);
                    }
                }
            },
            move |why| app::post(move |app| app.viewers.painter_failed(id, &why)),
        )?;
        let mut screen = Self {
            painter,
            grab: Grab::new(&window),
            window,
            overlay,
            device,
            name,
            session: None,
            now,
            host: None,
            rights: Rights::NONE,
            screens: Vec::new(),
            screen: ScreenId(0),
            video: None,
            wants,
            view: View::new(),
            router: Router::new(Platform::Linux),
            mouse: Default::default(),
            pointer: Pointer::default(),
            backoff: Backoff::default(),
            retry_at: None,
            broken: false,
            toast_until: None,
        };
        screen.start_ui();
        screen.resized();
        Ok(screen)
    }

    fn start_ui(&self) {
        let ui = &self.overlay.ui;
        ui.set_name(self.name.as_str().into());
        ui.set_sound(self.wants.sound);
        ui.set_stats(self.wants.stats);
        let quality = &self.wants.quality;
        ui.set_fps(quality.fps.into());
        ui.set_mbps(i32::try_from(quality.kbps / 1000).unwrap_or(i32::MAX));
        let size = Size::ALL.iter().position(|size| *size == quality.size);
        ui.set_size_choice(size.unwrap_or(0) as i32);
        super::acts::connect(ui, self.window.id());
    }

    pub fn resized(&mut self) {
        let size = self.window.inner_size();
        self.overlay
            .resize((size.width, size.height), self.window.scale_factor() as f32);
        self.view.window = (size.width.max(1) as f32, size.height.max(1) as f32);
        self.place();
        self.fit_pointer();
    }

    /// Tells the painter where the picture goes now.
    pub(super) fn place(&self) {
        let size = self.window.inner_size();
        self.painter.canvas.place(Place {
            window: (size.width, size.height),
            picture: self.view.drawn(),
        });
    }

    /// The graphics card failed. The picture goes on without it, unless that
    /// is what failed.
    pub fn fall_back(&mut self, why: &str) -> Result<(), String> {
        if self.painter.is_soft() {
            return Err(why.to_owned());
        }
        self.painter.fall_back(&self.window, why)
    }

    pub fn refresh(&self) {
        self.painter.canvas.refresh();
    }

    pub fn draw_overlay(&self) {
        self.overlay.draw(&self.painter.canvas);
    }

    /// Whether it is time to connect again. Called about once a second while
    /// something counts down.
    pub fn tick(&mut self, now: Instant) -> bool {
        if self.toast_until.is_some_and(|until| until <= now) {
            self.toast_until = None;
            self.overlay.ui.set_toast("".into());
        }
        let Some(at) = self.retry_at else {
            return false;
        };
        let left = at.saturating_duration_since(now).as_secs_f32().ceil();
        self.overlay.ui.set_message_hint(
            tr!(
                "Trying again in {n} second" | "Trying again in {n} seconds",
                left as u64
            )
            .into(),
        );
        left <= 0.0
    }

    pub fn waits(&self) -> bool {
        self.retry_at.is_some() || self.toast_until.is_some()
    }

    // What it says.

    pub(super) fn say_big(&mut self, text: &str, hint: &str, retry: bool) {
        let ui = &self.overlay.ui;
        ui.set_message(text.into());
        ui.set_message_hint(hint.into());
        ui.set_can_retry(retry);
        self.show_pointer();
    }

    pub fn toast(&mut self, text: &str) {
        self.overlay.ui.set_toast(text.into());
        self.toast_until = Some(Instant::now() + TOAST);
        app::keep_ticking();
    }

    pub(super) fn show_stats(&self, stats: &Stats) {
        let decode = self
            .session
            .as_ref()
            .map_or(0, |session| session.link.decode_us());
        let size = self
            .video
            .map_or((0, 0), |video| (video.width, video.height));
        let mut text = words::stats(stats, decode, size);
        text.push('\n');
        if self.painter.is_soft() {
            text.push_str(&tr!("Drawn by the processor"));
        } else {
            text.push_str(&self.painter.with);
        }
        self.overlay.ui.set_stats_text(text.into());
    }

    // What it sends.

    pub(super) fn with_peer(&self, act: impl FnOnce(&Peer)) {
        if let Some(session) = &self.session {
            act(&session.peer);
        }
    }

    pub fn can_control(&self) -> bool {
        self.rights.control && self.video.is_some()
    }

    pub fn send(&self, event: InputEvent) {
        if self.can_control() {
            self.with_peer(|peer| peer.input(event));
        }
    }

    pub fn screen_id(&self) -> ScreenId {
        self.screen
    }

    // What this window has of the PC.

    pub fn local(&mut self, act: Local) {
        match act {
            Local::FullScreen => {
                let full = self.window.fullscreen().is_none();
                let to = full.then_some(Fullscreen::Borderless(None));
                self.window.set_fullscreen(to);
                self.overlay.ui.set_fullscreen(full);
            }
            Local::Grab => {
                self.wants.grab = !self.wants.grab;
                if !self.wants.grab {
                    self.lock_pointer(false);
                }
                let taken = self.apply_grab();
                self.toast(&match (self.wants.grab, taken) {
                    (true, true) => {
                        tr!("System shortcuts go to the other device. Ctrl+Alt+Shift+Z takes them back.")
                    }
                    (true, false) => tr!("This desktop keeps its own shortcuts."),
                    (false, _) => tr!("System shortcuts stay here."),
                });
            }
            Local::GameMouse => self.lock_pointer(!self.mouse.locked),
            Local::Stats => {
                self.wants.stats = !self.wants.stats;
                self.overlay.ui.set_stats(self.wants.stats);
                self.remember();
            }
        }
    }

    /// The next viewer starts with what was picked in this one.
    pub(super) fn remember(&self) {
        let wants = self.wants.clone();
        app::post(move |app| app.remember(&wants));
    }

    pub fn set_sound(&mut self) {
        self.wants.sound = !self.wants.sound;
        self.overlay.ui.set_sound(self.wants.sound);
        let on = self.wants.sound;
        self.with_peer(|peer| peer.set_audio(on));
        if !on && let Some(session) = &self.session {
            session.link.silence();
        }
        self.remember();
    }

    /// Whether the system's shortcuts go to the host now.
    pub fn apply_grab(&mut self) -> bool {
        let on = self.wants.grab && self.can_grab();
        let taken = self.grab.set(on);
        self.overlay.ui.set_grabbed(taken);
        taken
    }

    fn can_grab(&self) -> bool {
        self.window.has_focus() && self.rights.control && self.host.is_some()
    }

    /// Nothing may stay pressed over there. This goes out without a picture
    /// too: it is how the keys that were held with one are let go of.
    pub fn release(&mut self) {
        let keys = self.router.release();
        let buttons = std::mem::take(&mut self.mouse.held);
        if keys.is_some() || !buttons.is_empty() {
            self.with_peer(|peer| peer.input(InputEvent::ReleaseAll));
        }
    }

    pub fn focus(&mut self, on: bool) {
        if !on {
            self.release();
            self.lock_pointer(false);
        }
        self.apply_grab();
    }
}

impl Drop for Screen {
    fn drop(&mut self) {
        self.release();
        self.end_session();
        // An overlay that is still shown would keep the app running.
        let _ = slint::ComponentHandle::hide(&self.overlay.ui);
    }
}
