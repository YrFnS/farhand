//! A viewer's session: connecting, what the host says, and which picture is
//! asked for.

use std::sync::Arc;
use std::time::Instant;

use farhand_proto::{
    DeviceInfo, EndReason, Platform, Rights, Screen as HostScreen, ScreenId, VideoRequest,
};
use slint::{ModelRc, VecModel};

use super::link::{Link, LinkId, News};
use super::screen::{Quality, Screen, current};
use crate::lang::tr;
use crate::net::{Net, Peer};
use crate::prefs::Size;
use crate::{ViewScreen, app, codec, words};

/// One try to connect, from the start to its end.
pub struct Session {
    pub id: LinkId,
    pub link: Arc<Link>,
    pub peer: Arc<Peer>,
}

impl Screen {
    pub fn connect(&mut self, net: &Net, id: LinkId) {
        self.retry_at = None;
        self.end_session();
        if self.broken {
            // What happened stays while it tries again and again.
            self.overlay
                .ui
                .set_message_hint(tr!("Trying again now").into());
        } else {
            self.say_big(&tr!("Connecting to {name}", name = self.name), "", false);
        }
        let link = Arc::new(Link::new(id, self.painter.canvas.clone()));
        let events: Arc<dyn farhand_core::ViewerEvents> = Arc::<Link>::clone(&link);
        match net.connect(self.device, events) {
            Ok(peer) => {
                let peer = Arc::new(peer);
                link.set_peer(&peer);
                *current(&self.now) = Arc::downgrade(&peer);
                self.session = Some(Session { id, link, peer });
            }
            Err(error) => {
                self.say_big(
                    &tr!("{name} can't be reached", name = self.name),
                    &error.to_string(),
                    true,
                );
            }
        }
    }

    pub fn has(&self, id: LinkId) -> bool {
        self.session
            .as_ref()
            .is_some_and(|session| session.id == id)
    }

    pub fn session_id(&self) -> Option<farhand_core::SessionId> {
        self.session.as_ref().map(|session| session.peer.id())
    }

    pub(super) fn end_session(&mut self) {
        self.let_go();
        if let Some(session) = self.session.take() {
            session.peer.end();
            session.link.silence();
        }
        self.video = None;
        self.host = None;
        self.overlay.ui.set_can_darken(false);
        self.overlay.ui.set_dark(false);
        self.apply_grab();
        self.forget_pointer();
        self.painter.canvas.blank();
    }

    /// Without a picture nothing is pressed over there, and what the window
    /// says instead has buttons to click.
    fn let_go(&mut self) {
        self.release();
        self.lock_pointer(false);
    }

    pub fn news(&mut self, news: News) {
        match news {
            News::Welcome {
                info,
                rights,
                screens,
            } => self.welcome(info, rights, screens),
            News::Screens(screens) => self.set_screens(screens),
            News::Rights(rights) => self.set_rights(rights),
            News::Video(params) => {
                self.view.picture = (params.width.max(1) as f32, params.height.max(1) as f32);
                self.video = Some(params);
                self.say_big("", "", false);
                self.place();
            }
            News::VideoStopped(why) => {
                self.let_go();
                self.video = None;
                self.say_big(&tr!("The picture stopped"), &words::sentence(&why), true);
            }
            News::Pointer(shape) => self.pointer_looks(shape),
            News::Stats(stats) => self.show_stats(&stats),
            News::Dark(on) => self.dark(on),
            News::Say(text) => self.toast(&words::sentence(&text)),
            News::Ended(reason) => self.ended(reason),
        }
    }

    fn welcome(&mut self, info: DeviceInfo, rights: Rights, screens: Vec<HostScreen>) {
        self.backoff.worked();
        self.router.set_host(info.platform);
        self.overlay
            .ui
            .set_platform(words::platform(info.platform).into());
        // A phone reads letters, so this PC's input method may help. A PC
        // gets the keys themselves, and an input method would eat them.
        self.window
            .set_ime_allowed(info.platform == Platform::Android);
        self.host = Some(info);
        self.set_rights(rights);
        let first = screens
            .iter()
            .find(|screen| screen.primary)
            .or_else(|| screens.first());
        self.screen = first.map_or(ScreenId(0), |screen| screen.id);
        self.set_screens(screens);
        self.broken = false;
        self.say_big(&tr!("Waiting for the picture"), "", false);
        self.start_video();
        if self.wants.sound {
            self.with_peer(|peer| peer.set_audio(true));
        }
        self.focus(self.window.has_focus());
    }

    fn set_rights(&mut self, rights: Rights) {
        self.rights = rights;
        self.overlay.ui.set_can_control(rights.control);
        self.overlay.ui.set_can_send(rights.files);
        self.show_pointer();
    }

    fn set_screens(&mut self, screens: Vec<HostScreen>) {
        let rows: Vec<ViewScreen> = screens
            .iter()
            .map(|screen| ViewScreen {
                id: screen.id.0 as i32,
                name: screen.name.as_str().into(),
            })
            .collect();
        self.overlay
            .ui
            .set_screens(ModelRc::new(VecModel::from(rows)));
        let gone = !screens.iter().any(|screen| screen.id == self.screen);
        self.screens = screens;
        if gone && let Some(screen) = self.screens.first() {
            self.screen = screen.id;
            self.start_video();
        }
        self.overlay.ui.set_screen(self.screen.0 as i32);
    }

    pub fn pick_screen(&mut self, id: u32) {
        self.screen = ScreenId(id);
        self.overlay.ui.set_screen(id as i32);
        self.start_video();
    }

    pub fn set_quality(&mut self, size: usize, fps: i32, mbps: i32) {
        self.wants.quality = Quality {
            size: Size::ALL.get(size).copied().unwrap_or(Size::Full),
            fps: u16::try_from(fps).unwrap_or(60),
            kbps: u32::try_from(mbps).unwrap_or(20).saturating_mul(1000),
        };
        self.start_video();
        self.remember();
    }

    fn dark(&mut self, on: bool) {
        let ui = &self.overlay.ui;
        let changed = ui.get_can_darken() && ui.get_dark() != on;
        ui.set_can_darken(true);
        ui.set_dark(on);
        if changed {
            self.toast(&if on {
                tr!("The screen there is dark now.")
            } else {
                tr!("The screen there is lit again.")
            });
        }
    }

    /// The switch turns once the other side says that it did.
    pub fn set_dark(&mut self) {
        let on = !self.overlay.ui.get_dark();
        self.with_peer(|peer| peer.set_dark_screen(on));
    }

    pub fn get_files(&mut self) {
        self.with_peer(Peer::pick_files);
        self.toast(&tr!("Pick the files in the window that opens there."));
    }

    fn start_video(&mut self) {
        let shape = self
            .screens
            .iter()
            .find(|screen| screen.id == self.screen)
            .map_or((16, 9), |screen| (screen.width, screen.height));
        let request = VideoRequest {
            screen: self.screen,
            codecs: codec::decodable(&app::codecs()),
            fit: self.wants.quality.size.fit(shape.0, shape.1),
            max_fps: self.wants.quality.fps,
            max_kbps: self.wants.quality.kbps,
        };
        let started = self
            .session
            .as_ref()
            .map(|session| session.peer.start_video(request));
        if let Some(Err(error)) = started {
            self.toast(&error.to_string());
        }
    }

    fn ended(&mut self, reason: EndReason) {
        self.release();
        self.end_session();
        let (text, hint, again) = words::ended(reason, &self.name);
        self.broken = again;
        if again && let Some(wait) = self.backoff.next() {
            self.retry_at = Some(Instant::now() + wait);
            app::keep_ticking();
        }
        self.say_big(&text, &hint, true);
        self.tick(Instant::now());
    }
}
