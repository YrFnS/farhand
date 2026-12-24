//! Keeps the queues on the way short.
//!
//! What is most important leaves this device first. That helps only while the
//! waiting happens here: a sender that fills the queues of the router and the
//! access point, as QUIC's usual one does until something gets lost, makes
//! every click wait behind the file that filled them. So this puts a limit on
//! top of the usual controller, and lowers it as soon as the round trip says
//! that a queue builds up.
//!
//! When the round trip stays long although this device sends much less, the
//! queue is someone else's. Then it is taken as it is, since giving way
//! further would leave nothing for the picture.

use std::any::Any;
use std::sync::Arc;
use std::time::{Duration, Instant};

use iroh::endpoint::{Controller, ControllerFactory, ControllerMetrics, RttEstimator};
use noq_proto::congestion::CubicConfig;

use crate::round_trip::LowestRoundTrip;

/// A queue this long is what it takes to use a line fully, and nobody feels
/// it. A Wi-Fi's own unrest is about as much.
const ENOUGH: Duration = Duration::from_millis(12);
/// With so many reductions in a row that change nothing, it isn't ours.
const NOT_OURS: u8 = 8;
/// Packets that may always be on their way.
const LEAST: u64 = 4;

#[derive(Debug, Default)]
pub(crate) struct ShortQueues(Arc<CubicConfig>);

impl ControllerFactory for ShortQueues {
    fn build(self: Arc<Self>, now: Instant, mtu: u16) -> Box<dyn Controller> {
        Box::new(Limited {
            usual: Arc::clone(&self.0).build(now, mtu),
            limit: Limit::new(now, mtu),
            quickest: None,
        })
    }
}

#[derive(Debug)]
struct Limited {
    usual: Box<dyn Controller>,
    limit: Limit,
    /// The quickest round trip there ever was on this way.
    quickest: Option<Duration>,
}

/// The quickest round trip that this state of a way knows of. The usual
/// figure is a mean, and right after the start most of it is the handshake,
/// which has to wait for the other device to compute.
pub(crate) fn quickest(state: Box<dyn Controller>) -> Option<Duration> {
    state.into_any().downcast::<Limited>().ok()?.quickest
}

/// The most bytes that may be on their way, as far as the round trip tells.
#[derive(Debug, Clone)]
struct Limit {
    bytes: u64,
    mtu: u64,
    lowest: LowestRoundTrip,
    judged: Instant,
    /// The window was full since then.
    was_full: bool,
    cuts: u8,
}

impl Limit {
    fn new(now: Instant, mtu: u16) -> Self {
        Self {
            bytes: u64::MAX,
            mtu: u64::from(mtu),
            lowest: LowestRoundTrip::new(now),
            judged: now,
            was_full: false,
            cuts: 0,
        }
    }

    /// `window` is what may be on its way now.
    fn follow(&mut self, now: Instant, round_trip: Duration, window: u64) {
        let lowest = self.lowest.update(round_trip, now);
        // A change shows after a round trip, so judge once in each.
        if now.saturating_duration_since(self.judged) < round_trip {
            return;
        }
        self.judged = now;
        let was_full = std::mem::take(&mut self.was_full);
        let queued = round_trip.saturating_sub(lowest);
        if queued > ENOUGH {
            self.cuts += 1;
            if self.cuts >= NOT_OURS {
                self.cuts = 0;
                self.lowest = LowestRoundTrip::new(now);
                self.lowest.update(round_trip, now);
                return;
            }
            // What fits on the way with just enough of a queue.
            let share = (lowest + ENOUGH).as_secs_f64() / round_trip.as_secs_f64();
            self.scale(window, share.max(0.5));
        } else {
            self.cuts = 0;
            if was_full {
                self.scale(window, if queued < ENOUGH / 2 { 1.25 } else { 1.03 });
            }
        }
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_precision_loss,
        clippy::cast_sign_loss,
        reason = "`as` keeps it in range, and a byte more or less is nothing"
    )]
    fn scale(&mut self, window: u64, by: f64) {
        self.bytes = ((window as f64 * by) as u64).max(LEAST * self.mtu);
    }
}

impl Controller for Limited {
    fn on_sent(&mut self, now: Instant, bytes: u64, largest: u64) {
        self.usual.on_sent(now, bytes, largest);
    }

    fn on_packet_sent(&mut self, now: Instant, bytes: u16, number: u64) {
        self.usual.on_packet_sent(now, bytes, number);
    }

    fn on_cwnd_limited(&mut self) {
        self.limit.was_full = true;
        self.usual.on_cwnd_limited();
    }

    fn on_ack(
        &mut self,
        now: Instant,
        sent: Instant,
        bytes: u64,
        number: u64,
        app_limited: bool,
        rtt: &RttEstimator,
    ) {
        // The usual one would grow without end while it is never the one
        // that holds anything back.
        let ahead = self.usual.window() / 2 > self.limit.bytes;
        self.usual
            .on_ack(now, sent, bytes, number, app_limited || ahead, rtt);
        self.quickest = Some(rtt.min());
        let window = self.window();
        self.limit.follow(now, rtt.get(), window);
    }

    fn on_end_acks(
        &mut self,
        now: Instant,
        in_flight: u64,
        app_limited: bool,
        largest: Option<u64>,
    ) {
        self.usual.on_end_acks(now, in_flight, app_limited, largest);
    }

    fn on_congestion_event(
        &mut self,
        now: Instant,
        sent: Instant,
        is_persistent: bool,
        is_ecn: bool,
        lost_bytes: u64,
        largest_lost: u64,
    ) {
        let window = self.window();
        self.usual
            .on_congestion_event(now, sent, is_persistent, is_ecn, lost_bytes, largest_lost);
        // A lost packet counts for both, as the limit may be the lower one.
        if self.limit.bytes < self.usual.window() {
            self.limit.scale(window, 0.8);
        }
    }

    fn on_packet_lost(&mut self, bytes: u16, number: u64, now: Instant) {
        self.usual.on_packet_lost(bytes, number, now);
    }

    fn on_spurious_congestion_event(&mut self) {
        self.usual.on_spurious_congestion_event();
    }

    fn on_mtu_update(&mut self, mtu: u16) {
        self.limit.mtu = u64::from(mtu);
        self.usual.on_mtu_update(mtu);
    }

    fn on_ack_frequency_update(&mut self, threshold: u64, delay: Duration) {
        self.usual.on_ack_frequency_update(threshold, delay);
    }

    fn window(&self) -> u64 {
        self.usual.window().min(self.limit.bytes)
    }

    fn metrics(&self) -> ControllerMetrics {
        let mut metrics = self.usual.metrics();
        metrics.congestion_window = self.window();
        metrics
    }

    fn clone_box(&self) -> Box<dyn Controller> {
        Box::new(Self {
            usual: self.usual.clone_box(),
            limit: self.limit.clone(),
            quickest: self.quickest,
        })
    }

    fn initial_window(&self) -> u64 {
        self.usual.initial_window()
    }

    fn into_any(self: Box<Self>) -> Box<dyn Any> {
        self
    }
}

#[cfg(test)]
#[path = "congestion_tests.rs"]
mod tests;
