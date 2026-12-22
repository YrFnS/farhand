use std::collections::VecDeque;
use std::time::Instant;

use farhand_proto::PacketHeader;

use crate::Stats;
use crate::clock::{Clock, ClockOffset};

/// What a viewer measures, gathered for a second at a time.
pub(crate) struct Meter {
    clock: Clock,
    offset: ClockOffset,
    round_trip: Option<u64>,
    since: Instant,
    pictures: u32,
    bytes: u64,
    encode: Vec<u64>,
    network: Vec<u64>,
    glass: Vec<u64>,
    /// Pictures that arrived and may still be shown.
    recent: VecDeque<(u64, u64)>,
}

/// Decoders hold on to a few pictures at most.
const RECENT: usize = 64;
/// No screen is this fast. It only bounds what a second can take up.
const MOST: usize = 1000;

impl Meter {
    pub(crate) fn new(clock: Clock) -> Self {
        Self {
            clock,
            offset: ClockOffset::default(),
            round_trip: None,
            since: Instant::now(),
            pictures: 0,
            bytes: 0,
            encode: Vec::new(),
            network: Vec::new(),
            glass: Vec::new(),
            recent: VecDeque::new(),
        }
    }

    pub(crate) fn pong(&mut self, asked: u64, host: u64) {
        let now = self.clock.now();
        // An answer to a question that was never asked.
        if asked <= now {
            self.round_trip = Some(self.offset.answer(asked, now, host));
        }
    }

    /// The numbers start at 0 again.
    pub(crate) fn new_stream(&mut self) {
        self.recent.clear();
    }

    pub(crate) fn arrived(&mut self, header: &PacketHeader, bytes: usize) {
        self.pictures = self.pictures.saturating_add(1);
        self.bytes += bytes as u64;
        let encode = header.encoded_us.saturating_sub(header.captured_us);
        push(&mut self.encode, Some(encode));
        let network = self.since(header.encoded_us);
        push(&mut self.network, network);
        if self.recent.len() >= RECENT {
            self.recent.pop_front();
        }
        self.recent.push_back((header.seq, header.captured_us));
    }

    pub(crate) fn shown(&mut self, seq: u64) {
        let Some(at) = self.recent.iter().position(|(known, _)| *known == seq) else {
            return;
        };
        let (_, captured) = self.recent[at];
        // Pictures are shown in order, so the ones before it never will be.
        self.recent.drain(..=at);
        let glass = self.since(captured);
        push(&mut self.glass, glass);
    }

    /// The numbers since the last call, and starts over.
    pub(crate) fn take(&mut self, relayed: bool) -> Stats {
        let now = Instant::now();
        let seconds = now
            .saturating_duration_since(self.since)
            .as_secs_f64()
            .max(0.001);
        self.since = now;
        self.glass.sort_unstable();
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            clippy::cast_precision_loss,
            reason = "numbers for a screen, and `as` keeps them in range"
        )]
        let stats = Stats {
            fps: (f64::from(self.pictures) / seconds) as f32,
            kbps: (self.bytes as f64 * 8.0 / 1000.0 / seconds) as u32,
            round_trip_us: micros(self.round_trip),
            encode_us: micros(middle(&mut self.encode)),
            network_us: micros(middle(&mut self.network)),
            glass_us: micros(share(&self.glass, 50)),
            glass_worst_us: micros(share(&self.glass, 95)),
            relayed,
        };
        self.pictures = 0;
        self.bytes = 0;
        self.encode.clear();
        self.network.clear();
        self.glass.clear();
        stats
    }

    /// How long ago something was, that the host's clock says was at `host`.
    fn since(&self, host: u64) -> Option<u64> {
        let here = self.offset.here(host)?;
        let ago = self.clock.now().cast_signed().saturating_sub(here);
        Some(u64::try_from(ago).unwrap_or(0))
    }
}

fn push(to: &mut Vec<u64>, value: Option<u64>) {
    if let Some(value) = value
        && to.len() < MOST
    {
        to.push(value);
    }
}

fn middle(values: &mut [u64]) -> Option<u64> {
    values.sort_unstable();
    share(values, 50)
}

/// The value that `percent` of the sorted `values` don't exceed.
fn share(values: &[u64], percent: usize) -> Option<u64> {
    let last = values.len().checked_sub(1)?;
    values.get((last * percent).div_ceil(100)).copied()
}

fn micros(value: Option<u64>) -> u32 {
    u32::try_from(value.unwrap_or(0)).unwrap_or(u32::MAX)
}

#[cfg(test)]
#[path = "stats_tests.rs"]
mod tests;
