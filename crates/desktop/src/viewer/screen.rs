//! One viewer's window: what it shows and what it sends.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::{Duration, Instant};

use farhand_core::Stats;
use farhand_proto::{
    DeviceId, DeviceInfo, InputEvent, Platform, Rights, Screen as HostScreen, ScreenId, VideoParams,
};
use winit::window::{CursorGrabMode, Fullscreen, Window};

use super::overlay::Overlay;
use super::paint::{Painter, Place};
use super::session::Session;
use super::twins::Twins;
use crate::backoff::Backoff;
use crate::input::router::{Local, Router};
use crate::input::view::View;
use crate::net::{Net, Peer};
use crate::prefs::Size;
use crate::sys::grab::Grab;
use crate::{app, words};

/// How long a short message stays.
const TOAST: Duration = Duration::from_secs(5);

pub struct Quality {
    pub size: Size,
    pub fps: u16,
    pub kbps: u32,
}

pub struct Wants {
    pub quality: Quality,
    pub sound: bool,
    pub stats: bool,
    pub grab: bool,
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
        let overlay =
            Overlay::new().map_err(|error| format!("The viewer can't be opened: {error}"))?;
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
        self.overlay
            .ui
            .set_message_hint(format!("Trying again in {left:.0} s").into());
        left <= 0.0
    }

    pub fn waits(&self) -> bool {
        self.retry_at.is_some() || self.toast_until.is_some()
    }

    // What it says.

    pub(super) fn say_big(&self, text: &str, hint: &str, retry: bool) {
        let ui = &self.overlay.ui;
        ui.set_message(text.into());
        ui.set_message_hint(hint.into());
        ui.set_can_retry(retry);
        self.show_pointer(self.mouse.over_ui || !text.is_empty());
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
        text.push_str(&self.painter.with);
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

    pub fn send_files(&mut self, net: &Net, paths: Vec<PathBuf>) {
        match net.send_files(self.device, paths) {
            Ok(_) => self.toast(&format!("Sending to {}", self.name)),
            Err(error) => self.toast(&error.to_string()),
        }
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
                self.toast(match (self.wants.grab, taken) {
                    (true, true) => {
                        "System shortcuts go to the other device. Ctrl+Alt+Shift+Z takes them back."
                    }
                    (true, false) => "This desktop keeps its own shortcuts.",
                    (false, _) => "System shortcuts stay here.",
                });
            }
            Local::GameMouse => self.lock_pointer(!self.mouse.locked),
            Local::Stats => {
                self.wants.stats = !self.wants.stats;
                self.overlay.ui.set_stats(self.wants.stats);
            }
        }
    }

    pub fn set_sound(&mut self) {
        self.wants.sound = !self.wants.sound;
        self.overlay.ui.set_sound(self.wants.sound);
        let on = self.wants.sound;
        self.with_peer(|peer| peer.set_audio(on));
        if !on && let Some(session) = &self.session {
            session.link.silence();
        }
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

    /// For games: movement instead of places, and the pointer stays inside.
    fn lock_pointer(&mut self, on: bool) {
        if on == self.mouse.locked {
            return;
        }
        if on {
            let locked = self.window.set_cursor_grab(CursorGrabMode::Locked).is_ok();
            if !locked
                && self
                    .window
                    .set_cursor_grab(CursorGrabMode::Confined)
                    .is_err()
            {
                self.toast("This desktop doesn't let farhand keep the pointer.");
                return;
            }
            let x11 = cfg!(target_os = "linux") && !locked;
            self.mouse.twins = x11.then(Twins::default);
            self.toast("Game mouse is on. Ctrl+Alt+Shift+M turns it off.");
        } else {
            // Letting go can't fail in a way that anyone could act on.
            let _ = self.window.set_cursor_grab(CursorGrabMode::None);
        }
        self.mouse.locked = on;
        self.overlay.ui.set_pointer_locked(on);
        self.show_pointer(!on);
    }

    /// The host draws its own pointer into the picture. A phone has none.
    pub(super) fn show_pointer(&self, needed: bool) {
        let phone = self
            .host
            .as_ref()
            .is_some_and(|host| host.platform == Platform::Android);
        let here = needed || self.video.is_none() || !self.rights.control || phone;
        self.window.set_cursor_visible(here && !self.mouse.locked);
    }

    /// Nothing may stay pressed over there.
    pub fn release(&mut self) {
        let keys = self.router.release();
        let buttons = std::mem::take(&mut self.mouse.held);
        if keys.is_some() || !buttons.is_empty() {
            self.send(InputEvent::ReleaseAll);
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
