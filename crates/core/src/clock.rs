use std::collections::VecDeque;
use std::time::Instant;

/// A device's own clock, in microseconds since it was made. Two devices'
/// clocks have nothing in common until [`ClockOffset`] compares them.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Clock(Instant);

impl Clock {
    pub(crate) fn new() -> Self {
        Self(Instant::now())
    }

    pub(crate) fn now(&self) -> u64 {
        self.at(Instant::now())
    }

    pub(crate) fn at(&self, instant: Instant) -> u64 {
        let since = instant.saturating_duration_since(self.0);
        u64::try_from(since.as_micros()).unwrap_or(u64::MAX)
    }
}

/// How far the host's clock is ahead of this one, learned from questions and
/// answers. An answer that took long could have been held up in one
/// direction, so the quickest of the last few counts.
#[derive(Debug, Default)]
pub(crate) struct ClockOffset {
    samples: VecDeque<Sample>,
}

#[derive(Debug, Clone, Copy)]
struct Sample {
    round_trip: u64,
    offset: i64,
}

impl ClockOffset {
    /// Clocks drift apart by a few microseconds a second, so older samples
    /// are of no use.
    const KEEP: usize = 30;

    /// The question left at `asked`, the answer came at `answered`, both on
    /// this clock, and says `host`. Returns the round trip.
    pub(crate) fn answer(&mut self, asked: u64, answered: u64, host: u64) -> u64 {
        let round_trip = answered.saturating_sub(asked);
        let middle = asked.saturating_add(round_trip / 2);
        if self.samples.len() >= Self::KEEP {
            self.samples.pop_front();
        }
        self.samples.push_back(Sample {
            round_trip,
            offset: host.cast_signed().wrapping_sub(middle.cast_signed()),
        });
        round_trip
    }

    /// A time on the host's clock as one on this clock. `None` before the
    /// first answer.
    pub(crate) fn here(&self, host: u64) -> Option<i64> {
        let best = self.samples.iter().min_by_key(|s| s.round_trip)?;
        Some(host.cast_signed().wrapping_sub(best.offset))
    }
}

#[cfg(test)]
#[path = "clock_tests.rs"]
mod tests;
