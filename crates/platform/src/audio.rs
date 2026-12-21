use std::time::{Duration, Instant};

use farhand_proto::AudioParams;

use crate::Result;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioPacket {
    pub captured: Instant,
    /// One Opus packet.
    pub bytes: Vec<u8>,
}

pub trait AudioSource {
    fn params(&self) -> AudioParams;

    /// `None` when it was silent for `timeout`.
    fn next(&mut self, timeout: Duration) -> Result<Option<AudioPacket>>;
}
