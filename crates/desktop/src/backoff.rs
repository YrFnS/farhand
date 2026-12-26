//! When a broken session is tried again.

use std::time::Duration;

/// Quick at first, for a network that blinked, then slower, then not at all.
#[derive(Debug, Default)]
pub struct Backoff {
    tries: usize,
}

const WAITS: [u64; 14] = [1, 1, 2, 2, 3, 3, 5, 5, 10, 10, 30, 30, 60, 60];

impl Backoff {
    pub fn next(&mut self) -> Option<Duration> {
        let wait = WAITS.get(self.tries).copied().map(Duration::from_secs);
        self.tries += 1;
        wait
    }

    /// The other side answered.
    pub fn worked(&mut self) {
        self.tries = 0;
    }
}

#[cfg(test)]
#[path = "backoff_tests.rs"]
mod tests;
