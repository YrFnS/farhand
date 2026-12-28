//! Made-up sound: packets of one byte that counts up.

use std::sync::Arc;
use std::thread::sleep;
use std::time::{Duration, Instant};

use farhand_platform::{AudioPacket, AudioSource, Result};
use farhand_proto::AudioParams;

use super::fake::Done;
use super::log::Log;

pub(super) struct FakeSound(Arc<Log<Done>>, u8);

impl FakeSound {
    pub(super) fn new(log: &Arc<Log<Done>>) -> Self {
        Self(Arc::clone(log), 0)
    }
}

impl AudioSource for FakeSound {
    fn params(&self) -> AudioParams {
        AudioParams {
            sample_rate: 48_000,
            channels: 2,
            packet_us: 5_000,
        }
    }

    fn next(&mut self, _timeout: Duration) -> Result<Option<AudioPacket>> {
        sleep(Duration::from_millis(5));
        self.1 = self.1.wrapping_add(1);
        Ok(Some(AudioPacket {
            captured: Instant::now(),
            bytes: vec![self.1; 80],
        }))
    }
}

impl Drop for FakeSound {
    fn drop(&mut self) {
        self.0.push(Done::AudioClosed);
    }
}
