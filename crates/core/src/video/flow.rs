use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// More than this wouldn't help the picture, only hide a slow line.
const MOST_ON_A_LONG_WAY: f64 = 12.0;

/// How many pictures may be unanswered. Over a long way the answer to each
/// comes late even when nothing waits, so the pictures that fit into the
/// empty line's round trip come on top of what the person set. At home that
/// is none.
pub(crate) fn window(setting: u8, lowest_round_trip: Duration, fps: f64) -> u8 {
    let under_way = lowest_round_trip.as_secs_f64() * fps;
    // The cast cuts to a whole number, and the limit is a small one.
    setting.saturating_add(under_way.min(MOST_ON_A_LONG_WAY) as u8)
}

/// Which pictures are on their way. The host sends the next one only while
/// fewer than a few are unanswered, so none can queue up in between.
pub(crate) struct Flow {
    unanswered: VecDeque<Sent>,
    /// When the newest answer came, or the stream began.
    last_answer: Instant,
}

#[derive(Debug, Clone, Copy)]
struct Sent {
    seq: u64,
    at: Instant,
    bytes: usize,
}

/// A picture that arrived.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Answer {
    pub sent: Instant,
    pub answered: Instant,
    /// When the answer before it came.
    pub previous: Instant,
    pub bytes: usize,
}

impl Flow {
    pub(crate) fn new(now: Instant) -> Self {
        Self {
            unanswered: VecDeque::new(),
            last_answer: now,
        }
    }

    /// A new stream starts, whose numbers begin at 0 again. An answer from the
    /// old one that is still on its way could be taken for one of the first
    /// few pictures. That lets one more picture out for one round trip and
    /// does no harm.
    pub(crate) fn restart(&mut self, now: Instant) {
        *self = Self::new(now);
    }

    pub(crate) fn sent(&mut self, seq: u64, bytes: usize, at: Instant) {
        self.unanswered.push_back(Sent { seq, at, bytes });
    }

    /// Pictures arrive in order, so an answer counts for all up to `seq`.
    /// Numbers that were never sent are ignored.
    pub(crate) fn answered(&mut self, seq: u64, now: Instant) -> Option<Answer> {
        let at = self.unanswered.iter().position(|sent| sent.seq == seq)?;
        let mut bytes = 0;
        let mut first = now;
        for sent in self.unanswered.drain(..=at) {
            bytes += sent.bytes;
            first = first.min(sent.at);
        }
        let previous = std::mem::replace(&mut self.last_answer, now);
        Some(Answer {
            sent: first,
            answered: now,
            previous,
            bytes,
        })
    }

    pub(crate) fn has_room(&self, window: u8) -> bool {
        self.unanswered.len() < usize::from(window.max(1))
    }

    /// Bytes no answer has come for.
    pub(crate) fn unanswered_bytes(&self) -> usize {
        self.unanswered.iter().map(|sent| sent.bytes).sum()
    }

    /// How long the oldest unanswered picture has been waiting without any
    /// answer coming in.
    pub(crate) fn silence(&self, now: Instant) -> Duration {
        self.unanswered.front().map_or(Duration::ZERO, |oldest| {
            now.saturating_duration_since(oldest.at.max(self.last_answer))
        })
    }
}

#[cfg(test)]
#[path = "flow_tests.rs"]
mod tests;
