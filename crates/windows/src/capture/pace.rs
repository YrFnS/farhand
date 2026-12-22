//! At most so many pictures a second.

use std::time::{Duration, Instant};

#[derive(Debug)]
pub struct Pace {
    gap: Duration,
    due: Option<Instant>,
}

impl Pace {
    pub fn new(per_second: u16) -> Self {
        Self {
            gap: Duration::from_secs(1) / u32::from(per_second.max(1)),
            due: None,
        }
    }

    /// How long to wait before taking the next picture. The wait comes
    /// before the picture is taken, so the picture is never an old one.
    pub fn wait(&self, now: Instant) -> Duration {
        self.due
            .map_or(Duration::ZERO, |due| due.saturating_duration_since(now))
    }

    /// A picture was taken at `now`. The next is due one gap after this one
    /// was due, not after it came, so a screen as fast as the pace doesn't
    /// lose a picture each time one comes a little late.
    pub fn taken(&mut self, now: Instant) {
        let on_time = self
            .due
            .filter(|due| now.saturating_duration_since(*due) < self.gap);
        self.due = Some(on_time.unwrap_or(now) + self.gap);
    }
}

#[cfg(test)]
#[path = "pace_tests.rs"]
mod tests;
