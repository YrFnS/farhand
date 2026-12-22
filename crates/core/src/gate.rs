use std::collections::HashMap;
use std::net::IpAddr;
use std::time::Instant;

/// Slows down whoever keeps failing to get in. Each address has a few
/// strikes, and gets one back every second.
#[derive(Default)]
pub(crate) struct Strikes {
    /// How many, and since when that number counts.
    list: HashMap<IpAddr, (f64, Instant)>,
}

const MOST: f64 = 10.0;
const FORGIVEN_A_SECOND: f64 = 1.0;
/// Beyond this the oldest are forgotten. It bounds the memory, and the number
/// of handshakes at a time bounds the rest.
const ADDRESSES: usize = 1024;

impl Strikes {
    pub(crate) fn may_try(&self, address: IpAddr, now: Instant) -> bool {
        self.count(address, now) < MOST
    }

    pub(crate) fn strike(&mut self, address: IpAddr, now: Instant) {
        if self.list.len() >= ADDRESSES && !self.list.contains_key(&address) {
            let oldest = self.list.iter().min_by_key(|(_, (_, since))| *since);
            if let Some(oldest) = oldest.map(|(address, _)| *address) {
                self.list.remove(&oldest);
            }
        }
        let count = self.count(address, now) + 1.0;
        self.list.insert(address, (count, now));
    }

    fn count(&self, address: IpAddr, now: Instant) -> f64 {
        self.list.get(&address).map_or(0.0, |(count, since)| {
            let forgiven = now.saturating_duration_since(*since).as_secs_f64();
            (count - forgiven * FORGIVEN_A_SECOND).max(0.0)
        })
    }
}

#[cfg(test)]
#[path = "gate_tests.rs"]
mod tests;
