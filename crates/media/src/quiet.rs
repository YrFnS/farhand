//! When a still picture that is sent again and again is as sharp as it gets:
//! the encoder has nothing left to say, though it had room for more.

/// So many small pictures in a row. One alone can be the encoder's delay in
/// following a new bitrate.
const DONE: u32 = 3;
/// For encoders whose bitrate has a price, NVIDIA's among them.
const DONE_SLOWLY: u32 = 20;

#[derive(Default)]
pub struct Quiet {
    /// How many small ones came last.
    small: u32,
    /// Bytes that went out before their time, as with a rough first picture.
    /// Until the bitrate has caught up with them such an encoder stays quiet,
    /// with much left to say: NVIDIA's for 9 pictures at 1440p and 8 Mbit/s.
    early: usize,
}

impl Quiet {
    /// Takes note of a picture of so many bytes, where the bitrate gives each
    /// a `share`. Returns whether that was all.
    pub fn after(&mut self, bytes: usize, share: usize, fresh: bool, free: bool) -> bool {
        let waits = !free && self.early > 0;
        self.early = (self.early + bytes).saturating_sub(share);
        let small = bytes < share / 4;
        self.small = if small && !fresh && !waits {
            self.small + 1
        } else {
            0
        };
        self.small >= if free { DONE } else { DONE_SLOWLY }
    }
}

#[cfg(test)]
#[path = "quiet_tests.rs"]
mod tests;
