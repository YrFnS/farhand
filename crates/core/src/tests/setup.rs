use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use farhand_proto::{
    AudioParams, Codec, DeviceId, DeviceInfo, EndReason, PacketHeader, Platform, PointerLook,
    PointerPicture, Rights, Screen, ScreenId, VideoParams, VideoRequest,
};

use super::fake::FakeSystem;
use super::log::{Log, eventually};
use crate::endpoint::Adjust;
use crate::{
    Event, Events, Node, NodeConfig, PairedDevice, Role, SessionStatus, Settings, Stats, Viewer,
    ViewerEvents,
};

pub(super) struct Device {
    pub node: Node,
    pub events: Arc<Log<Event>>,
    pub system: Arc<FakeSystem>,
    pub dir: tempfile::TempDir,
}

pub(super) struct Tell(pub Arc<Log<Event>>);

impl Events for Tell {
    fn event(&self, event: Event) {
        self.0.push(event);
    }
}

pub(super) fn settings(name: &str) -> Settings {
    Settings {
        device_name: name.into(),
        port: 0,
        discoverable: false,
        ..Settings::default()
    }
}

pub(super) fn start(dir: &Path, settings: Settings) -> (Node, Arc<Log<Event>>, Arc<FakeSystem>) {
    start_adjusted(dir, settings, |builder| builder)
}

fn start_adjusted(
    dir: &Path,
    settings: Settings,
    adjust: Adjust,
) -> (Node, Arc<Log<Event>>, Arc<FakeSystem>) {
    let events = Arc::new(Log::new());
    let system = Arc::new(FakeSystem::new());
    let config = NodeConfig {
        data_dir: dir.join("data"),
        platform: Platform::Linux,
        app_version: "test".into(),
        first_settings: settings,
        backend: Arc::clone(&system) as _,
        events: Arc::new(Tell(Arc::clone(&events))),
    };
    let node = Node::start_adjusted(config, adjust).unwrap();
    (node, events, system)
}

impl Device {
    pub(super) fn new(name: &str) -> Self {
        Self::with(settings(name))
    }

    pub(super) fn with(settings: Settings) -> Self {
        Self::adjusted(settings, |builder| builder)
    }

    pub(super) fn adjusted(settings: Settings, adjust: Adjust) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let (node, events, system) = start_adjusted(dir.path(), settings, adjust);
        Self {
            node,
            events,
            system,
            dir,
        }
    }

    pub(super) fn id(&self) -> DeviceId {
        self.node.id()
    }

    pub(super) fn change(&self, change: impl FnOnce(&mut Settings)) {
        let mut settings = self.node.settings();
        change(&mut settings);
        self.node.set_settings(settings).unwrap();
    }

    pub(super) fn wait_paired(&self) -> PairedDevice {
        self.events.wait(|event| match event {
            Event::Paired(device) => Some(device.clone()),
            _ => None,
        })
    }

    pub(super) fn wait_started(&self, role: Role) -> SessionStatus {
        self.events.wait(|event| match event {
            Event::SessionStarted(status) if status.role == role => Some(status.clone()),
            _ => None,
        })
    }

    pub(super) fn wait_ended(&self) -> EndReason {
        self.events.wait(|event| match event {
            Event::SessionEnded { reason, .. } => Some(*reason),
            _ => None,
        })
    }

    /// Waits until nobody controls it, and nobody did a moment ago.
    pub(super) fn wait_alone(&self) {
        let shared = self.node.shared();
        eventually(|| !shared.guard.hands(&shared.sessions));
    }

    /// Connects and waits until the other one let it in.
    pub(super) fn look_at(&self, host: &Device) -> (Viewer, Arc<View>) {
        let view = Arc::new(View::new());
        let viewer = self
            .node
            .connect(host.id(), Arc::clone(&view) as _)
            .unwrap();
        view.log.wait(|seen| match seen {
            Seen::Welcome(..) => Some(()),
            Seen::Ended(reason) => panic!("it ended: {reason:?}"),
            _ => None,
        });
        (viewer, view)
    }
}

/// Two devices that trust each other, the first one to be controlled.
pub(super) fn pair() -> (Device, Device) {
    let (host, viewer) = (Device::new("host"), Device::new("viewer"));
    join(&host, &viewer);
    (host, viewer)
}

pub(super) fn join(host: &Device, viewer: &Device) {
    host.wait_alone();
    viewer.wait_alone();
    let offer = host.node.open_pairing().unwrap();
    viewer.node.pair_with_link(&offer.link).unwrap();
    host.wait_paired();
    viewer.wait_paired();
}

/// What a viewer's app was told.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Seen {
    Welcome(DeviceInfo, Rights, Vec<Screen>),
    Screens(Vec<Screen>),
    Rights(Rights),
    Video(VideoParams),
    /// The header and the made-up camera's own number.
    Picture(PacketHeader, u64),
    VideoStopped(String),
    Audio(AudioParams),
    AudioPacket(Vec<u8>),
    AudioStopped(String),
    Stats(Stats),
    Pointer(PointerLook),
    PointerPicture(PointerPicture),
    OwnScreen(Option<ScreenId>),
    DarkScreen(bool),
    Refused(String),
    Ended(EndReason),
}

pub(super) struct View {
    pub log: Log<Seen>,
    /// How long the app takes for each picture, in milliseconds.
    pub slow_ms: AtomicU64,
    /// What the app does as soon as it is welcome.
    pub on_welcome: OnceLock<Box<dyn Fn() + Send + Sync>>,
}

impl View {
    pub(super) fn new() -> Self {
        Self {
            log: Log::new(),
            slow_ms: AtomicU64::new(0),
            on_welcome: OnceLock::new(),
        }
    }

    pub(super) fn wait_ended(&self) -> EndReason {
        self.log.wait(|seen| match seen {
            Seen::Ended(reason) => Some(*reason),
            _ => None,
        })
    }

    pub(super) fn wait_pictures(&self, count: usize) {
        self.log.until(|seen| {
            let pictures = seen.iter().filter(|s| matches!(s, Seen::Picture(..)));
            (pictures.count() >= count).then_some(())
        });
    }

    pub(super) fn pictures(&self) -> Vec<(PacketHeader, u64)> {
        self.log
            .all()
            .iter()
            .filter_map(|seen| match seen {
                Seen::Picture(header, number) => Some((*header, *number)),
                _ => None,
            })
            .collect()
    }
}

impl ViewerEvents for View {
    fn welcome(&self, info: &DeviceInfo, rights: &Rights, screens: &[Screen]) {
        if let Some(act) = self.on_welcome.get() {
            act();
        }
        self.log
            .push(Seen::Welcome(info.clone(), *rights, screens.to_vec()));
    }

    fn screens(&self, screens: &[Screen]) {
        self.log.push(Seen::Screens(screens.to_vec()));
    }

    fn rights(&self, rights: &Rights) {
        self.log.push(Seen::Rights(*rights));
    }

    fn video(&self, params: &VideoParams) {
        self.log.push(Seen::Video(*params));
    }

    fn picture(&self, header: &PacketHeader, bytes: &[u8]) {
        let number = u64::from_le_bytes(bytes[..8].try_into().unwrap());
        self.log.push(Seen::Picture(*header, number));
        std::thread::sleep(Duration::from_millis(self.slow_ms.load(Ordering::Relaxed)));
    }

    fn video_stopped(&self, reason: &str) {
        self.log.push(Seen::VideoStopped(reason.into()));
    }

    fn audio(&self, params: &AudioParams) {
        self.log.push(Seen::Audio(*params));
    }

    fn audio_packet(&self, bytes: &[u8]) {
        self.log.push(Seen::AudioPacket(bytes.to_vec()));
    }

    fn audio_stopped(&self, reason: &str) {
        self.log.push(Seen::AudioStopped(reason.into()));
    }

    fn stats(&self, stats: &Stats) {
        self.log.push(Seen::Stats(*stats));
    }

    fn pointer(&self, look: PointerLook) {
        self.log.push(Seen::Pointer(look));
    }

    fn pointer_picture(&self, picture: &PointerPicture) {
        self.log.push(Seen::PointerPicture(picture.clone()));
    }

    fn own_screen(&self, screen: Option<ScreenId>) {
        self.log.push(Seen::OwnScreen(screen));
    }

    fn dark_screen(&self, on: bool) {
        self.log.push(Seen::DarkScreen(on));
    }

    fn refused(&self, reason: &str) {
        self.log.push(Seen::Refused(reason.into()));
    }

    fn ended(&self, reason: EndReason) {
        self.log.push(Seen::Ended(reason));
    }
}

pub(super) fn request() -> VideoRequest {
    VideoRequest {
        screen: ScreenId(0),
        codecs: vec![Codec::H264],
        fit: None,
        max_fps: 60,
        max_kbps: 20_000,
    }
}
