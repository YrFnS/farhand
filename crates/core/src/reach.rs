//! What paired devices tell each other so that they meet again: the relays
//! they wait at, and how to wake them. No server is asked for either.

use std::sync::Arc;

use farhand_proto::{DeviceId, EndReason, Reach, WakeTarget};
use tokio::sync::mpsc;

use crate::settings_check::relay_url;
use crate::shared::Shared;
use crate::{Error, Event, RelayMode};

/// Nobody has more, and each costs a try when dialling.
pub(crate) const MOST_RELAYS: usize = 4;
const LONGEST_URL: usize = 255;
const MOST_CARDS: usize = 8;
const MOST_NETWORKS: usize = 8;

/// This device, as it is now.
pub(crate) async fn mine(shared: &Shared) -> Reach {
    let relays = match &*shared.relay.borrow() {
        // The free relays are found by the device's key. Naming one would
        // send a device that has only its own relays to somebody else's.
        RelayMode::Off | RelayMode::Public => Vec::new(),
        RelayMode::Own(urls) => urls.clone(),
    };
    let backend = Arc::clone(&shared.backend);
    let wake = tokio::task::spawn_blocking(move || backend.wake_targets()).await;
    // What is sent has to pass the other side's look at it.
    cleaned(Reach {
        relays,
        wake: wake.unwrap_or_default(),
    })
}

/// Tells the other device at once, and again when the relays change. It
/// never returns.
pub(crate) async fn tell<M>(
    shared: &Shared,
    to: &mpsc::Sender<M>,
    message: fn(Reach) -> M,
) -> EndReason {
    let mut relay = shared.relay.subscribe();
    loop {
        relay.mark_unchanged();
        // The writer ends only with the connection.
        let _ = to.send(message(mine(shared).await)).await;
        if relay.changed().await.is_err() {
            return std::future::pending().await;
        }
    }
}

/// Keeps what a paired device said about itself.
pub(crate) fn heard(shared: &Shared, device: DeviceId, reach: Reach) {
    match shared.store.reach(device, cleaned(reach)) {
        Ok(true) => shared.events.send(Event::DevicesChanged),
        // Nothing new, or it was unpaired a moment ago.
        Ok(false) | Err(Error::NotPaired) => {}
        Err(error) => shared.events.notice(error.to_string()),
    }
}

/// Only what makes sense, and not too much of it.
fn cleaned(mut reach: Reach) -> Reach {
    reach
        .relays
        .retain(|url| url.len() <= LONGEST_URL && relay_url(url).is_ok());
    reach.relays.truncate(MOST_RELAYS);
    for WakeTarget { broadcast, .. } in &mut reach.wake {
        broadcast.retain(|ip| !ip.is_unspecified() && !ip.is_multicast());
        broadcast.truncate(MOST_NETWORKS);
    }
    reach
        .wake
        .retain(|target| target.mac.is_of_one_card() && !target.broadcast.is_empty());
    reach.wake.truncate(MOST_CARDS);
    reach
}

#[cfg(test)]
#[path = "reach_tests.rs"]
mod tests;
