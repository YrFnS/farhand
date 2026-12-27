use std::path::PathBuf;

use farhand_proto::{Codec, Rights};
use serde::{Deserialize, Serialize};

/// Everything a person can change that the core reads. A file from an older
/// version lacks the newer ones and gets their defaults. Safety is not a
/// setting: nothing here lets an unpaired device in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    /// What other devices call this one.
    pub device_name: String,
    /// The UDP port to listen on. Another is used when it is taken.
    pub port: u16,
    /// Let others find this device on the home network by itself.
    pub discoverable: bool,
    pub relay: RelayMode,
    /// What a newly paired device may do here, until changed.
    pub new_device_rights: Rights,
    /// How long a pairing code works.
    pub pairing_seconds: u32,
    /// How long to wait for a yes to a device without unattended access.
    pub approval_seconds: u32,

    /// Most frames a second, sent, and asked for unless a viewer picks others.
    pub max_fps: u16,
    /// The ceiling. The rate below it follows the network.
    pub max_kbps: u32,
    pub min_kbps: u32,
    /// The one to try first, then the rest.
    pub codecs: Vec<Codec>,
    /// Pictures on their way at once. One is quickest on a good network, two
    /// are smoother. A long way adds what it needs by itself.
    pub frames_in_flight: u8,

    pub sync_clipboard: bool,
    /// A larger copy stays on its own device.
    pub clipboard_max_bytes: u32,

    /// Where received files go. The app fills it in at first start.
    pub download_dir: PathBuf,
}

/// The way in when two devices can't reach each other directly. Relays pass
/// sealed traffic on and can't read it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RelayMode {
    /// Home network and VPNs only. Nothing outside is contacted.
    Off,
    /// iroh's free relays, which are meant for trying things out.
    Public,
    /// Relays of your own.
    Own(Vec<String>),
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            device_name: String::from("farhand"),
            port: 47800,
            discoverable: true,
            relay: RelayMode::Off,
            new_device_rights: Rights::FIRST,
            pairing_seconds: 120,
            approval_seconds: 30,
            max_fps: 60,
            max_kbps: 30_000,
            min_kbps: 1_000,
            codecs: vec![Codec::Hevc, Codec::H264],
            frames_in_flight: 2,
            sync_clipboard: true,
            clipboard_max_bytes: 16 * 1024 * 1024,
            download_dir: PathBuf::new(),
        }
    }
}
