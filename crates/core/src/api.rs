use std::path::PathBuf;

use farhand_proto::{
    AudioParams, DeviceId, DeviceInfo, EndReason, PacketHeader, Platform, PointerLook,
    PointerPicture, Rights, Screen, ScreenId, VideoParams, WakeTarget,
};
use serde::{Deserialize, Serialize};

/// A device this one trusts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairedDevice {
    pub id: DeviceId,
    pub name: String,
    pub platform: Platform,
    /// What it may do here.
    pub rights: Rights,
    /// Where it was last reached, as `address:port`.
    pub addresses: Vec<String>,
    /// Seconds since 1970, when it was last connected.
    pub last_seen: Option<u64>,
    /// The relays it said it waits at.
    #[serde(default)]
    pub relays: Vec<String>,
    /// What `Node::wake` needs. Empty for a device that can't be woken, or
    /// hasn't said how yet.
    #[serde(default)]
    pub wake: Vec<WakeTarget>,
    #[serde(default)]
    pub rates: Rates,
}

/// How much video the way to a device carried the last time, in kilobits a
/// second. The next session starts there. 0 is not known.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rates {
    /// On the same network.
    pub near: u32,
    /// Through the internet, a relay or a slow VPN.
    pub far: u32,
}

/// A device on the home network that says it runs farhand. Nothing proves
/// its name until it is paired.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NearbyDevice {
    pub id: DeviceId,
    pub name: String,
    pub paired: bool,
}

/// Pairing is open on this device until `seconds` pass, one device pairs, or
/// too many wrong codes come in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PairingOffer {
    /// For the QR code: who this is, where, and the secret.
    pub link: String,
    /// The same secret's short form, to type by hand on a nearby device.
    pub code: String,
    pub seconds: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SessionId(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ApprovalId(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TransferId(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// This device is being controlled.
    Host,
    /// This device is looking at another.
    Viewer,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionStatus {
    pub id: SessionId,
    pub device: DeviceId,
    pub name: String,
    pub role: Role,
    /// Seconds since 1970.
    pub since: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Sending,
    Receiving,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TransferState {
    Running,
    /// Where it was saved, on the receiving side.
    Done(Option<PathBuf>),
    /// In words for people. Sending the same file again carries on where
    /// this stopped.
    Failed(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransferStatus {
    pub id: TransferId,
    pub device: DeviceId,
    pub direction: Direction,
    pub name: String,
    pub size: u64,
    pub done: u64,
    pub state: TransferState,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// A paired device without unattended access asks to connect. Answer
    /// with `Node::answer`; silence is a no.
    Approval {
        id: ApprovalId,
        device: DeviceId,
        name: String,
    },
    /// The question above needs no answer any more.
    ApprovalOver(ApprovalId),
    Paired(PairedDevice),
    /// A try to pair failed, here or from here, and why.
    PairingFailed(String),
    /// The offer is used up or ran out.
    PairingClosed,
    DevicesChanged,
    NearbyChanged,
    /// Shown for as long as someone controls this device, and in the list.
    SessionStarted(SessionStatus),
    SessionEnded {
        id: SessionId,
        reason: EndReason,
    },
    /// At most a few a second for each transfer, and always the last.
    Transfer(TransferStatus),
    /// A device that sees this screen and controls it wants files from here.
    /// Let whoever sits at either end pick them, then `Node::send` them to it.
    FilesWanted(DeviceId),
    /// Something went wrong that nobody asked about, in words for people.
    Notice(String),
}

/// Called from the core's threads, one call at a time. Return quickly.
pub trait Events: Send + Sync {
    fn event(&self, event: Event);
}

/// Times are in microseconds. All are over the last second or so.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Stats {
    pub fps: f32,
    pub kbps: u32,
    pub round_trip_us: u32,
    /// From the picture being captured to it leaving the encoder.
    pub encode_us: u32,
    /// From leaving the encoder to arriving whole.
    pub network_us: u32,
    /// From the picture being captured to `Viewer::shown`, typical.
    pub glass_us: u32,
    /// The same for the slowest one in twenty.
    pub glass_worst_us: u32,
    /// Whether the traffic goes through a relay.
    pub relayed: bool,
}

/// One session this device looks through. Packets come on a thread of their
/// own, in order; the rest come one call at a time. Return quickly.
pub trait ViewerEvents: Send + Sync {
    /// The host let this device in.
    fn welcome(&self, info: &DeviceInfo, rights: &Rights, screens: &[Screen]);
    fn screens(&self, screens: &[Screen]);
    fn rights(&self, rights: &Rights);
    /// Comes before the first picture it describes, on the packets' thread.
    fn video(&self, params: &VideoParams);
    fn picture(&self, header: &PacketHeader, bytes: &[u8]);
    fn video_stopped(&self, reason: &str);
    fn audio(&self, params: &AudioParams);
    /// One Opus packet, on a thread of its own.
    fn audio_packet(&self, bytes: &[u8]);
    fn audio_stopped(&self, reason: &str);
    fn stats(&self, stats: &Stats);
    /// What the host's pointer looks like, after `Viewer::set_pointer_apart`.
    /// Never called by a host that can't tell.
    fn pointer(&self, look: PointerLook);
    /// The same from a host that can only show it. It fits its own numbers.
    fn pointer_picture(&self, picture: &PointerPicture);
    /// Which of the screens is this device's own, after
    /// `Viewer::set_own_screen`. The first call, with none, says that the
    /// host can make one, and never comes from a host that can't.
    fn own_screen(&self, screen: Option<ScreenId>);
    /// Whether the host's own screens are dark, after
    /// `Viewer::set_dark_screen`. The first call, with false, says that the
    /// host has a way, and never comes from a host that hasn't.
    fn dark_screen(&self, on: bool);
    /// The host refused something, in words for people.
    fn refused(&self, reason: &str);
    /// The last call. The connection is tried again only by a new
    /// `Node::connect`.
    fn ended(&self, reason: EndReason);
}
