//! Picks the encoder's rate. Pure arithmetic: times come in, a rate comes out.
//!
//! Because only a few pictures are on their way at once, a slow network shows
//! up as a line that is busy all the time, not as a queue that grows. For each
//! answered picture this works out how long the line was busy with it: the
//! time since it could have arrived at the earliest, one round trip after it
//! was sent or when the one before it was through. Busy nearly always means
//! that the rate is more than the network carries, so it falls at once to
//! what really got through. Idle time while the picture uses its rate means
//! that there is room, so it rises in small steps, smaller near a rate that
//! failed not long ago.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use super::flow::Answer;

/// Where it starts when nothing is known. Good on any home network, and it
/// comes down within a second where it isn't.
const START_KBPS: u32 = 8_000;

const WINDOW: Duration = Duration::from_secs(1);
const STEP: Duration = Duration::from_millis(250);
/// Judge nothing on less than this.
const ENOUGH: Duration = Duration::from_millis(400);

const FULL: f64 = 0.92;
const ROOM: f64 = 0.75;
/// A still picture says nothing about the network.
const USES_ITS_RATE: f64 = 0.4;

const DOWN: f64 = 0.85;
const UP: f64 = 1.06;
const UP_NEAR_TROUBLE: f64 = 1.01;
const TROUBLE_LASTS: Duration = Duration::from_secs(20);

pub(crate) struct RateControl {
    min: u32,
    max: u32,
    kbps: f64,
    round_trip: LowestRoundTrip,
    samples: VecDeque<Sample>,
    /// Since when the samples count.
    since: Instant,
    last_step: Instant,
    /// A rate that was too much, and when.
    trouble: Option<(f64, Instant)>,
}

#[derive(Debug, Clone, Copy)]
struct Sample {
    at: Instant,
    bytes: usize,
    busy: Duration,
}

impl RateControl {
    pub(crate) fn new(min: u32, max: u32, now: Instant) -> Self {
        Self {
            min,
            max: max.max(min),
            kbps: f64::from(START_KBPS.clamp(min, max.max(min))),
            round_trip: LowestRoundTrip::new(now),
            samples: VecDeque::new(),
            since: now,
            last_step: now,
            trouble: None,
        }
    }

    /// In kilobits a second.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "it is kept between two u32"
    )]
    pub(crate) fn kbps(&self) -> u32 {
        self.kbps as u32
    }

    /// The person changed the settings, or the viewer asked for less.
    pub(crate) fn set_limits(&mut self, min: u32, max: u32) {
        self.min = min;
        self.max = max.max(min);
        self.set(self.kbps);
    }

    /// Pictures start from the beginning: what was measured no longer counts,
    /// the rate that was found does.
    pub(crate) fn restart(&mut self, now: Instant) {
        self.samples.clear();
        self.since = now;
    }

    /// A picture arrived. `round_trip` is the network's own at this moment.
    pub(crate) fn answered(&mut self, answer: Answer, round_trip: Duration) {
        let lowest = self.round_trip.update(round_trip, answer.answered);
        let earliest = (answer.sent + lowest).max(answer.previous);
        self.samples.push_back(Sample {
            at: answer.answered,
            bytes: answer.bytes,
            busy: answer.answered.saturating_duration_since(earliest),
        });
    }

    /// Nothing got through for a while.
    pub(crate) fn stalled(&mut self, now: Instant) {
        self.trouble = Some((self.kbps, now));
        self.set(self.kbps / 2.0);
        self.restart(now);
    }

    /// Call it a few times a second.
    pub(crate) fn step(&mut self, now: Instant) {
        if now.saturating_duration_since(self.last_step) < STEP {
            return;
        }
        self.last_step = now;
        while self
            .samples
            .front()
            .is_some_and(|sample| now.saturating_duration_since(sample.at) > WINDOW)
        {
            self.samples.pop_front();
        }
        let span = now.saturating_duration_since(self.since).min(WINDOW);
        if span < ENOUGH || self.samples.is_empty() {
            return;
        }
        let busy: Duration = self.samples.iter().map(|sample| sample.busy).sum();
        let busy = busy.as_secs_f64() / span.as_secs_f64();
        let through = self.through_kbps(span);

        if busy > FULL {
            self.trouble = Some((self.kbps, now));
            self.set(through.min(self.kbps) * DOWN);
            self.restart(now);
        } else if busy < ROOM && through > self.kbps * USES_ITS_RATE {
            let near_trouble = self.trouble.is_some_and(|(rate, at)| {
                now.saturating_duration_since(at) < TROUBLE_LASTS && self.kbps > rate * DOWN * DOWN
            });
            self.set(self.kbps * if near_trouble { UP_NEAR_TROUBLE } else { UP });
        }
    }

    fn through_kbps(&self, span: Duration) -> f64 {
        let bytes: usize = self.samples.iter().map(|sample| sample.bytes).sum();
        #[expect(clippy::cast_precision_loss, reason = "a second's bytes fit")]
        let bits = bytes as f64 * 8.0;
        bits / 1000.0 / span.as_secs_f64()
    }

    fn set(&mut self, kbps: f64) {
        self.kbps = kbps.clamp(f64::from(self.min), f64::from(self.max));
    }
}

/// The lowest round trip of the last 10 to 20 seconds: the network with
/// nothing waiting in it. It forgets, because a route can change.
struct LowestRoundTrip {
    current: Duration,
    previous: Duration,
    since: Instant,
}

impl LowestRoundTrip {
    const HALF: Duration = Duration::from_secs(10);

    fn new(now: Instant) -> Self {
        Self {
            current: Duration::MAX,
            previous: Duration::MAX,
            since: now,
        }
    }

    fn update(&mut self, sample: Duration, now: Instant) -> Duration {
        if now.saturating_duration_since(self.since) > Self::HALF {
            self.previous = std::mem::replace(&mut self.current, Duration::MAX);
            self.since = now;
        }
        self.current = self.current.min(sample);
        self.current.min(self.previous)
    }
}

#[cfg(test)]
#[path = "rate_tests.rs"]
mod tests;
