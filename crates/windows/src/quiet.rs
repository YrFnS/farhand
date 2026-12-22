//! Tells silence from a short pause. Many programs keep a sound stream open
//! and play nothing into it, which would be sent for hours.

use std::time::Duration;

/// A pause inside music or speech goes out as it is, so that nothing in the
/// sound moves. Only a longer one is silence.
const PAUSE: Duration = Duration::from_millis(300);

#[derive(Debug)]
pub struct Quiet {
    lasted: Duration,
}

impl Quiet {
    /// Whether these samples, `length` long, are worth sending.
    pub fn worth_sending(&mut self, samples: &[f32], length: Duration) -> bool {
        if samples.iter().any(|sample| *sample != 0.0) {
            self.lasted = Duration::ZERO;
            return true;
        }
        self.lasted = self.lasted.saturating_add(length);
        self.lasted <= PAUSE
    }

    /// Nothing has played yet, so silence is silence from the start.
    pub fn from_the_start() -> Self {
        Self { lasted: PAUSE }
    }
}

#[cfg(test)]
#[path = "quiet_tests.rs"]
mod tests;
