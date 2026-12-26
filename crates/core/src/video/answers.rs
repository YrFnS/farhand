//! What the video thread makes of the viewer's answers: the rate, the room
//! for another picture and how long to wait before calling it a stall.

use std::time::{Duration, Instant};

use super::rate::RateControl;
use super::send::{LONGEST_STALL, VideoThread};
use crate::endpoint::route;
use crate::util::lock;

impl VideoThread {
    pub(super) fn restart_flow(&self) {
        let mut answers = lock(&self.desk.flow);
        answers.flow.restart(Instant::now());
        answers.new.clear();
    }

    /// Feeds what arrived into the rate. Returns whether anything did.
    pub(super) fn follow(&self, rate: &mut RateControl) -> bool {
        let new = std::mem::take(&mut lock(&self.desk.flow).new);
        if new.is_empty() {
            return false;
        }
        let round_trip = route(&self.line.conn).map_or(Duration::ZERO, |way| way.round_trip);
        for answer in new {
            rate.answered(answer, round_trip);
        }
        true
    }

    /// Whether there is room for a picture, and how much longer to wait for
    /// an answer before calling it a stall.
    pub(super) fn look(&self, rate: &RateControl, patience: Duration) -> (bool, Duration) {
        let window = rate.window(self.store.settings().frames_in_flight);
        let answers = lock(&self.desk.flow);
        let bytes = answers.flow.unanswered_bytes();
        if bytes == 0 {
            return (answers.flow.has_room(window), LONGEST_STALL);
        }
        let silence = answers.flow.silence(Instant::now());
        let room = answers.flow.has_room(window);
        drop(answers);
        // A key frame on a slow line takes its time, and that is no stall.
        // Neither is a long way.
        let round_trip = route(&self.line.conn).map_or(Duration::ZERO, |way| way.round_trip);
        let allowed = patience + transfer_time(bytes, rate) * 2 + round_trip * 3;
        (room, allowed.saturating_sub(silence))
    }
}

/// How long so many bytes take at the rate that the network is thought to
/// carry.
pub(super) fn transfer_time(bytes: usize, rate: &RateControl) -> Duration {
    let bits = u64::try_from(bytes).unwrap_or(u64::MAX).saturating_mul(8);
    Duration::from_millis(bits / u64::from(rate.kbps().max(1)))
}
