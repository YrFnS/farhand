use std::path::PathBuf;
use std::sync::Arc;

use farhand_platform::HostBackend;
use farhand_proto::{DeviceId, InputEvent, Platform, Rights, VideoRequest};

use crate::api::{
    ApprovalId, Events, NearbyDevice, PairedDevice, PairingOffer, SessionId, SessionStatus,
    TransferId, ViewerEvents,
};
use crate::{Error, Result, Settings};

pub struct NodeConfig {
    /// Holds the private key, the paired devices and the settings. Only this
    /// person's account may read it.
    pub data_dir: PathBuf,
    pub platform: Platform,
    pub app_version: String,
    /// Used where the settings file doesn't exist yet.
    pub first_settings: Settings,
    pub backend: Arc<dyn HostBackend>,
    pub events: Arc<dyn Events>,
}

/// This device on the network. Dropping it ends every session.
pub struct Node {
    id: DeviceId,
}

impl Node {
    pub fn start(_config: NodeConfig) -> Result<Self> {
        Err(not_built())
    }

    pub fn id(&self) -> DeviceId {
        self.id
    }

    pub fn settings(&self) -> Settings {
        Settings::default()
    }

    /// Saves them and applies what can be applied while running. Returns
    /// whether the rest waits for a restart.
    pub fn set_settings(&self, _settings: Settings) -> Result<bool> {
        Err(not_built())
    }

    /// Opens pairing, in place of an offer that is still open.
    pub fn open_pairing(&self) -> Result<PairingOffer> {
        Err(not_built())
    }

    pub fn close_pairing(&self) {}

    /// Pairs with the device whose QR code said `link`.
    pub fn pair_with_link(&self, _link: &str) -> Result<()> {
        Err(not_built())
    }

    /// Pairs with a nearby device by the short code on its screen.
    pub fn pair_with_code(&self, _device: DeviceId, _code: &str) -> Result<()> {
        Err(not_built())
    }

    pub fn nearby(&self) -> Vec<NearbyDevice> {
        Vec::new()
    }

    pub fn devices(&self) -> Vec<PairedDevice> {
        Vec::new()
    }

    /// Applies to open sessions at once.
    pub fn set_rights(&self, _device: DeviceId, _rights: Rights) -> Result<()> {
        Err(not_built())
    }

    pub fn rename(&self, _device: DeviceId, _name: &str) -> Result<()> {
        Err(not_built())
    }

    /// Forgets the device and ends its sessions. It has to pair again.
    pub fn unpair(&self, _device: DeviceId) -> Result<()> {
        Err(not_built())
    }

    /// Says yes or no to `Event::Approval`.
    pub fn answer(&self, _id: ApprovalId, _yes: bool) {}

    /// Looks at another device. The session says how it went through
    /// `events`: `welcome`, or `ended`.
    pub fn connect(&self, _device: DeviceId, _events: Arc<dyn ViewerEvents>) -> Result<Viewer> {
        Err(not_built())
    }

    pub fn sessions(&self) -> Vec<SessionStatus> {
        Vec::new()
    }

    pub fn end(&self, _session: SessionId) {}

    /// The stop key: ends every session in which this device is controlled.
    pub fn stop_all(&self) {}

    /// Sends files, and folders with all that is in them. It opens a
    /// connection when there is none, and works in either direction of one
    /// that is open.
    pub fn send_files(&self, _device: DeviceId, _paths: Vec<PathBuf>) -> Result<Vec<TransferId>> {
        Err(not_built())
    }

    pub fn cancel_transfer(&self, _transfer: TransferId) {}
}

/// A session this device looks through. Dropping it ends the session.
pub struct Viewer {
    id: SessionId,
}

impl Viewer {
    pub fn id(&self) -> SessionId {
        self.id
    }

    /// Also changes the screen or the size while a picture runs.
    pub fn start_video(&self, _request: VideoRequest) -> Result<()> {
        Err(not_built())
    }

    pub fn stop_video(&self) {}

    /// The decoder lost its place.
    pub fn request_key_frame(&self) {}

    /// The picture with this number is on the screen, for the stats.
    pub fn shown(&self, _seq: u64) {}

    pub fn set_audio(&self, _on: bool) {}

    /// Never waits. Moves that pile up are joined into the last one.
    pub fn input(&self, _event: InputEvent) {}

    pub fn end(&self) {}
}

fn not_built() -> Error {
    Error::Network(String::from("this part isn't built yet"))
}
