//! What the core tells about one session, taken from its threads to where it
//! belongs: pictures to the decoder, sound to the sound card, the rest to
//! the window.

use std::sync::{Arc, Mutex, OnceLock, PoisonError, Weak};

use farhand_core::{Stats, ViewerEvents};
use farhand_platform::Frame;
use farhand_proto::{
    AudioParams, DeviceInfo, EndReason, PacketHeader, PointerLook, PointerPicture, Rights, Screen,
    ScreenId, VideoParams,
};

use super::decode::{Feed, Sink};
use super::paint::Canvas;
use super::pointer::Shape;
use crate::app;
use crate::net::Peer;
use crate::sound::Player;

/// Tells sessions apart after a new try with the same window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct LinkId(pub u64);

/// For the window, on its own thread.
#[derive(Debug)]
pub enum News {
    Welcome {
        info: DeviceInfo,
        rights: Rights,
        screens: Vec<Screen>,
    },
    Screens(Vec<Screen>),
    Rights(Rights),
    Video(VideoParams),
    VideoStopped(String),
    Stats(Stats),
    Pointer(Shape),
    /// Whether the screens there are dark, from a device that has a way.
    Dark(bool),
    Say(String),
    Ended(EndReason),
}

pub struct Link {
    id: LinkId,
    feed: Feed,
    canvas: Canvas,
    player: Mutex<Option<Player>>,
    /// Filled in right after connecting.
    peer: Arc<OnceLock<Weak<Peer>>>,
}

fn send(id: LinkId, news: News) {
    app::post(move |app| app.viewers.news(id, news));
}

struct ToCanvas {
    id: LinkId,
    canvas: Canvas,
    peer: Arc<OnceLock<Weak<Peer>>>,
}

fn key_frame(peer: &OnceLock<Weak<Peer>>) {
    if let Some(peer) = peer.get().and_then(Weak::upgrade) {
        peer.request_key_frame();
    }
}

impl Sink for ToCanvas {
    fn frame(&self, frame: Frame, seq: u64) {
        self.canvas.frame(frame, seq);
    }

    fn need_key(&self) {
        key_frame(&self.peer);
    }

    fn failed(&self, why: String) {
        send(self.id, News::VideoStopped(why));
    }
}

impl Link {
    pub fn new(id: LinkId, canvas: Canvas) -> Self {
        let peer = Arc::new(OnceLock::new());
        let sink = ToCanvas {
            id,
            canvas: canvas.clone(),
            peer: Arc::clone(&peer),
        };
        Self {
            id,
            feed: Feed::start(sink),
            canvas,
            player: Mutex::new(None),
            peer,
        }
    }

    pub fn set_peer(&self, peer: &Arc<Peer>) {
        // Set once: a new try gets a new link.
        let _ = self.peer.set(Arc::downgrade(peer));
    }

    pub fn decode_us(&self) -> u32 {
        self.feed.cost_us()
    }

    pub fn silence(&self) {
        *self.player.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }
}

impl ViewerEvents for Link {
    fn welcome(&self, info: &DeviceInfo, rights: &Rights, screens: &[Screen]) {
        send(
            self.id,
            News::Welcome {
                info: info.clone(),
                rights: *rights,
                screens: screens.to_vec(),
            },
        );
    }

    fn screens(&self, screens: &[Screen]) {
        send(self.id, News::Screens(screens.to_vec()));
    }

    fn rights(&self, rights: &Rights) {
        send(self.id, News::Rights(*rights));
    }

    fn video(&self, params: &VideoParams) {
        self.feed.params(*params);
        send(self.id, News::Video(*params));
    }

    fn picture(&self, header: &PacketHeader, bytes: &[u8]) {
        if self.feed.picture(header.seq, header.key, bytes) {
            key_frame(&self.peer);
        }
    }

    fn video_stopped(&self, reason: &str) {
        self.canvas.blank();
        send(self.id, News::VideoStopped(reason.to_owned()));
    }

    fn audio(&self, _params: &AudioParams) {
        let id = self.id;
        let player = Player::open(move |why| send(id, News::Say(why)));
        match player {
            Ok(player) => {
                *self.player.lock().unwrap_or_else(PoisonError::into_inner) = Some(player);
            }
            Err(why) => send(self.id, News::Say(why)),
        }
    }

    fn audio_packet(&self, bytes: &[u8]) {
        let mut player = self.player.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(player) = player.as_mut() {
            player.packet(bytes);
        }
    }

    fn audio_stopped(&self, reason: &str) {
        self.silence();
        if !reason.is_empty() {
            send(self.id, News::Say(reason.to_owned()));
        }
    }

    fn stats(&self, stats: &Stats) {
        send(self.id, News::Stats(*stats));
    }

    fn pointer(&self, look: PointerLook) {
        send(self.id, News::Pointer(Shape::Look(look)));
    }

    fn pointer_picture(&self, picture: &PointerPicture) {
        send(self.id, News::Pointer(Shape::Picture(picture.clone())));
    }

    /// A PC's window takes any shape, so it doesn't ask for one.
    fn own_screen(&self, _screen: Option<ScreenId>) {}

    fn dark_screen(&self, on: bool) {
        send(self.id, News::Dark(on));
    }

    fn refused(&self, reason: &str) {
        send(self.id, News::Say(reason.to_owned()));
    }

    fn ended(&self, reason: EndReason) {
        self.silence();
        send(self.id, News::Ended(reason));
    }
}
