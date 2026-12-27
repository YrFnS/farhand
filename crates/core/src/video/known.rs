//! What a device's network carried the last time, for the next one.

use std::thread;
use std::time::Duration;

use farhand_proto::DeviceId;

use super::rate::{First, RateControl};
use crate::endpoint::{Route, route};
use crate::line::Line;
use crate::store::Store;

/// A shorter way than this, and no relay on it, is a home network.
const NEAR: Duration = Duration::from_millis(15);

pub(super) fn first(line: &Line, store: &Store, device: DeviceId) -> First {
    // The shortest, as when it is remembered: both have to agree on the way.
    let mut way = route(&line.conn);
    for _ in 0..10 {
        if !way.is_some_and(only_handshake) {
            break;
        }
        thread::sleep(Duration::from_millis(5));
        way = route(&line.conn);
    }
    let near = way.is_some_and(near);
    let rates = store.device(device).map(|device| device.rates);
    let rates = rates.unwrap_or_default();
    First {
        near,
        known: if near { rates.near } else { rates.far },
    }
}

/// Whether the way looks far, but nothing was measured yet except the
/// handshake, for which the other device has to compute.
fn only_handshake(way: Route) -> bool {
    !way.relayed && !near(way) && way.quickest == way.round_trip
}

fn near(way: Route) -> bool {
    !way.relayed && way.quickest < NEAR
}

/// The way there may be another by now than at the start, as one through a
/// relay often becomes a direct one.
pub(super) fn remember(line: &Line, store: &Store, device: DeviceId, rate: &RateControl) {
    let relayed = route(&line.conn).is_some_and(|way| way.relayed);
    let near = !relayed && rate.lowest_round_trip().is_some_and(|time| time < NEAR);
    let known = store.device(device).map(|device| device.rates);
    let Some(known) = known.map(|rates| if near { rates.near } else { rates.far }) else {
        return;
    };
    if let Some(kbps) = rate.worth_knowing(known) {
        // Losing it costs the next session a few seconds.
        let _ = store.carried(device, near, kbps);
    }
}

#[cfg(test)]
#[path = "known_tests.rs"]
mod tests;
