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

use super::flow::{Answer, window};
use crate::round_trip::LowestRoundTrip;

/// Where it starts when nothing is known. It comes down within a second where
/// that is too much.
const START_KBPS: u32 = 8_000;
/// The same on a home network, which nearly always carries that.
const START_NEAR_KBPS: u32 = 20_000;

/// Short, so that a rise is noticed to be too much before the next few.
const WINDOW: Duration = Duration::from_millis(600);
const STEP: Duration = Duration::from_millis(250);
/// Judge nothing on less than this.
const ENOUGH: Duration = Duration::from_millis(400);

/// A round trip longer than usual by this comes from a queue.
const A_QUEUE: Duration = Duration::from_millis(8);

const FULL: f64 = 0.92;
const ROOM: f64 = 0.75;
/// A still picture says nothing about the network.
const USES_ITS_RATE: f64 = 0.4;

const DOWN: f64 = 0.85;
const UP: f64 = 1.06;
/// Until something was too much, where little is known.
const UP_AT_FIRST: f64 = 1.25;
const UP_NEAR_TROUBLE: f64 = 1.01;
const TROUBLE_LASTS: Duration = Duration::from_secs(20);

/// What is known of the way when it starts.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct First {
    /// Both devices are on one network.
    pub near: bool,
    /// What such a way carried the last time, or 0.
    pub known: u32,
}

impl First {
    fn kbps(self) -> u32 {
        match (self.known, self.near) {
            (0, true) => START_NEAR_KBPS,
            (0, false) => START_KBPS,
            (known, _) => known,
        }
    }
}

pub(crate) struct RateControl {
    min: u32,
    max: u32,
    /// For how many pictures a second the encoder shares out its rate.
    fps: f64,
    kbps: f64,
    lowest: LowestRoundTrip,
    samples: VecDeque<Sample>,
    /// Since when the samples count.
    since: Instant,
    last_step: Instant,
    /// A rate that was too much, and when.
    trouble: Option<(f64, Instant)>,
    /// Rises in large steps until the first trouble.
    bold: bool,
    /// The rate was used and carried, so it says something.
    judged: bool,
    /// What it was before nothing at all got through any more. That is how a
    /// connection ends too, and then it says nothing about the network.
    before_silence: Option<(f64, Option<(f64, Instant)>)>,
}

#[derive(Debug, Clone, Copy)]
struct Sample {
    at: Instant,
    bytes: usize,
    /// How long the line was busy with it for certain.
    busy: Duration,
    /// The same if the queue on the way is the pictures' own. It may as well
    /// be a file's, in either direction. That is no reason to go down, only
    /// one not to go up.
    perhaps: Duration,
}

impl RateControl {
    pub(crate) fn new((min, max): (u32, u32), first: First, now: Instant) -> Self {
        Self {
            min,
            max: max.max(min),
            fps: 60.0,
            kbps: f64::from(first.kbps().clamp(min, max.max(min))),
            lowest: LowestRoundTrip::new(now),
            samples: VecDeque::new(),
            since: now,
            last_step: now,
            trouble: None,
            bold: first.near || first.known == 0,
            judged: false,
            before_silence: None,
        }
    }

    /// In kilobits a second.
    pub(crate) fn kbps(&self) -> u32 {
        whole(self.kbps)
    }

    pub(crate) fn lowest_round_trip(&self) -> Option<Duration> {
        self.lowest.get()
    }

    /// What to remember of this way, where `known` is on record. Without
    /// trouble only the settings held it back, so a lower rate says nothing.
    pub(crate) fn worth_knowing(&self, known: u32) -> Option<u32> {
        let (kbps, trouble) = self.before_silence.unwrap_or((self.kbps, self.trouble));
        let kbps = whole(kbps);
        let new = trouble.is_some() || self.judged && kbps > known;
        (new && kbps != known).then_some(kbps)
    }

    /// The person changed the settings, or the viewer asked for less.
    pub(crate) fn set_limits(&mut self, min: u32, max: u32) {
        self.min = min;
        self.max = max.max(min);
        self.set(self.kbps);
    }

    pub(crate) fn set_pace(&mut self, fps: u16) {
        self.fps = f64::from(fps.max(1));
    }

    /// Pictures start from the beginning: what was measured no longer counts,
    /// the rate that was found does.
    pub(crate) fn restart(&mut self, now: Instant) {
        self.samples.clear();
        self.since = now;
    }

    /// How many pictures may be unanswered, where the person set `setting`.
    pub(crate) fn window(&self, setting: u8) -> u8 {
        window(setting, self.lowest.get().unwrap_or_default(), self.fps)
    }

    /// A picture arrived. `round_trip` is the network's own at this moment.
    pub(crate) fn answered(&mut self, answer: Answer, round_trip: Duration) {
        self.before_silence = None;
        let lowest = self.lowest.update(round_trip, answer.answered);
        let busy = |way: Duration| {
            let earliest = (answer.sent + way).max(answer.previous);
            answer.answered.saturating_duration_since(earliest)
        };
        self.samples.push_back(Sample {
            at: answer.answered,
            bytes: answer.bytes,
            busy: busy(round_trip),
            perhaps: busy(round_trip.min(lowest + A_QUEUE)),
        });
    }

    /// Nothing got through for a while.
    pub(crate) fn stalled(&mut self, now: Instant) {
        self.before_silence.get_or_insert((self.kbps, self.trouble));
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
        let share = |of: fn(&Sample) -> Duration| {
            let time: Duration = self.samples.iter().map(of).sum();
            time.as_secs_f64() / span.as_secs_f64()
        };
        let busy = share(|sample| sample.busy);
        let perhaps = share(|sample| sample.perhaps);
        let through = self.through_kbps(span);

        if busy > FULL {
            self.trouble = Some((self.kbps, now));
            self.set(through.min(self.kbps) * DOWN);
            self.restart(now);
        } else if perhaps < ROOM && self.wanted_kbps() > self.kbps * USES_ITS_RATE {
            self.judged = true;
            let near_trouble = self.trouble.is_some_and(|(rate, at)| {
                now.saturating_duration_since(at) < TROUBLE_LASTS && self.kbps > rate * DOWN * DOWN
            });
            self.set(
                self.kbps
                    * match self.trouble {
                        None if self.bold => UP_AT_FIRST,
                        _ if near_trouble => UP_NEAR_TROUBLE,
                        _ => UP,
                    },
            );
        }
    }

    fn through_kbps(&self, span: Duration) -> f64 {
        let bytes: usize = self.samples.iter().map(|sample| sample.bytes).sum();
        #[expect(clippy::cast_precision_loss, reason = "the bytes of a moment fit")]
        let bits = bytes as f64 * 8.0;
        bits / 1000.0 / span.as_secs_f64()
    }

    /// What it would be if as many pictures came as the encoder counts on. A
    /// film has fewer, and so has a PC that can't encode more. Each still
    /// gets only its share, so what gets through says too little then.
    fn wanted_kbps(&self) -> f64 {
        let bytes: usize = self.samples.iter().map(|sample| sample.bytes).sum();
        #[expect(clippy::cast_precision_loss, reason = "the bytes of a moment fit")]
        let picture = bytes as f64 / self.samples.len().max(1) as f64;
        picture * 8.0 / 1000.0 * self.fps
    }

    fn set(&mut self, kbps: f64) {
        self.kbps = kbps.clamp(f64::from(self.min), f64::from(self.max));
    }
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a rate is kept between two u32"
)]
fn whole(kbps: f64) -> u32 {
    kbps as u32
}

#[cfg(test)]
#[path = "rate_tests.rs"]
mod tests;
