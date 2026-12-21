use std::time::{Duration, Instant};

use farhand_proto::AudioParams;

use crate::Result;

/// Every sound in farhand is 48 kHz stereo.
pub const SAMPLE_RATE: u32 = 48_000;
pub const CHANNELS: u8 = 2;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioPacket {
    pub captured: Instant,
    /// One Opus packet.
    pub bytes: Vec<u8>,
}

/// Encoded sound. A PC makes one from a [`SoundCapture`] and an Opus
/// encoder; Android has its own encoder.
pub trait AudioSource {
    fn params(&self) -> AudioParams;

    /// `None` when it was silent for `timeout`.
    fn next(&mut self, timeout: Duration) -> Result<Option<AudioPacket>>;
}

#[derive(Debug, Clone, PartialEq)]
pub struct Sound {
    pub captured: Instant,
    /// Left, right, left, right. Any length.
    pub samples: Vec<f32>,
}

/// What the device is playing, as raw samples.
pub trait SoundCapture {
    /// `None` when nothing played for `timeout`.
    fn next(&mut self, timeout: Duration) -> Result<Option<Sound>>;
}
