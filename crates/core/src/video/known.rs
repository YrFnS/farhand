//! What a device's network carried the last time, for the next one.

use std::time::Duration;

use farhand_proto::DeviceId;

use super::rate::{First, RateControl};
use crate::endpoint::route;
use crate::line::Line;
use crate::store::Store;

/// A shorter way than this, and no relay on it, is a home network.
const NEAR: Duration = Duration::from_millis(15);

pub(super) fn first(line: &Line, store: &Store, device: DeviceId) -> First {
    let near = route(&line.conn).is_some_and(|(time, relayed)| !relayed && time < NEAR);
    let rates = store.device(device).map(|device| device.rates);
    let rates = rates.unwrap_or_default();
    First {
        near,
        known: if near { rates.near } else { rates.far },
    }
}

/// The way there may be another by now than at the start, as one through a
/// relay often becomes a direct one.
pub(super) fn remember(line: &Line, store: &Store, device: DeviceId, rate: &RateControl) {
    let relayed = route(&line.conn).is_some_and(|route| route.1);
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
