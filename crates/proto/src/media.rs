use serde::{Deserialize, Serialize};

use crate::ScreenId;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Codec {
    H264,
    Hevc,
}

/// What a viewer would like. The host gives the nearest it can.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VideoRequest {
    pub screen: ScreenId,
    /// What the viewer can decode, the one it likes best first.
    pub codecs: Vec<Codec>,
    /// The picture is scaled down to fit inside this and never cropped.
    /// `None` asks for the screen's own size.
    pub fit: Option<(u32, u32)>,
    pub max_fps: u16,
    pub max_kbps: u32,
}

/// What the host sends from here on. The packet after it is a key frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct VideoParams {
    pub screen: ScreenId,
    pub codec: Codec,
    pub width: u32,
    pub height: u32,
    pub fps: u16,
}

/// Goes before each encoded picture. Times are microseconds on the host's
/// own clock, whose offset the viewer learns from `Ping`.
///
/// The bytes after it are one whole picture as an Annex B stream. A key frame
/// carries its parameter sets, so a decoder can start at any of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PacketHeader {
    /// Counts up by one. It starts at 0 with each `VideoParams`.
    pub seq: u64,
    pub key: bool,
    pub captured_us: u64,
    pub encoded_us: u64,
    pub sent_us: u64,
    pub len: u32,
}

/// Opus, always.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AudioParams {
    pub sample_rate: u32,
    pub channels: u8,
    /// The length of one packet, in microseconds.
    pub packet_us: u32,
}
