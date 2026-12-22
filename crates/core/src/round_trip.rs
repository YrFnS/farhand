use std::time::{Duration, Instant};

/// The lowest round trip of the last 10 to 20 seconds: the network with
/// nothing waiting in it. It forgets, because a route can change.
#[derive(Debug, Clone)]
pub(crate) struct LowestRoundTrip {
    current: Duration,
    previous: Duration,
    since: Instant,
}

impl LowestRoundTrip {
    const HALF: Duration = Duration::from_secs(10);

    pub(crate) fn new(now: Instant) -> Self {
        Self {
            current: Duration::MAX,
            previous: Duration::MAX,
            since: now,
        }
    }

    pub(crate) fn update(&mut self, sample: Duration, now: Instant) -> Duration {
        if now.saturating_duration_since(self.since) > Self::HALF {
            self.previous = std::mem::replace(&mut self.current, Duration::MAX);
            self.since = now;
        }
        self.current = self.current.min(sample);
        self.current.min(self.previous)
    }

    /// `None` until there was a sample.
    pub(crate) fn get(&self) -> Option<Duration> {
        let lowest = self.current.min(self.previous);
        (lowest != Duration::MAX).then_some(lowest)
    }
}

#[cfg(test)]
#[path = "round_trip_tests.rs"]
mod tests;
