//! Being reached behind a router of one's own, as a phone is whose Wi-Fi hangs
//! on a second router in the same home. It can call the others there, and none
//! of them can call it: that router lets in only what answers something from
//! inside. So such a device knocks at its paired ones now and then. Each notes
//! where the knock came from and calls back there, through the same port.
//!
//! Whoever is knocked at says where it saw the knock come from. If that is the
//! knocking device's own address, there is no router in between and nothing to
//! keep open. With a relay in the settings the two meet there instead.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use farhand_proto::{ALPN_KNOCK, DeviceId};
use iroh::endpoint::{Connection, ConnectionError, VarInt};
use tokio::sync::Notify;
use tokio::task::JoinSet;
use tokio::time::{Instant, sleep_until, timeout};

use crate::shared::Shared;
use crate::util::lock;
use crate::wire::Close;
use crate::{PairedDevice, RelayMode, endpoint};

/// Routers forget a way out that nobody used, the hastiest after 30 seconds.
const OFTEN: Duration = Duration::from_secs(20);
/// For a device that doesn't answer. It may be off.
const LATER: Duration = Duration::from_secs(60);
/// Without a router in between. The network may be another one by then, and
/// not every system says so.
const SELDOM: Duration = Duration::from_secs(300);
/// An answer takes a few round trips at home.
const TIME: Duration = Duration::from_secs(4);

#[derive(Default)]
pub(crate) struct Knocks {
    /// Where the last one of each paired device came from.
    from: Mutex<HashMap<DeviceId, SocketAddr>>,
    again: Notify,
}

impl Knocks {
    pub(crate) fn from(&self, id: DeviceId) -> Option<SocketAddr> {
        lock(&self.from).get(&id).copied()
    }

    /// Knock at once: the network or the paired devices have changed.
    pub(crate) fn again(&self) {
        self.again.notify_one();
    }
}

pub(crate) async fn run(shared: Arc<Shared>) {
    let mut due: HashMap<DeviceId, Instant> = HashMap::new();
    loop {
        if *shared.relay.borrow() == RelayMode::Off {
            let now = Instant::now();
            let mut round = JoinSet::new();
            let devices = shared.store.devices();
            due.retain(|id, _| devices.iter().any(|device| device.id == *id));
            for device in devices {
                if due.get(&device.id).is_none_or(|due| *due <= now) {
                    let shared = Arc::clone(&shared);
                    round.spawn(async move { (device.id, knock(&shared, &device).await) });
                }
            }
            loop {
                let done = tokio::select! {
                    () = shared.stop.cancelled() => return,
                    done = round.join_next() => done,
                };
                match done {
                    Some(Ok((id, wait))) => due.insert(id, Instant::now() + wait),
                    Some(Err(_)) => continue,
                    None => break,
                };
            }
        }
        let next = due.values().min().copied();
        tokio::select! {
            () = shared.stop.cancelled() => return,
            () = sleep_until(next.unwrap_or_else(|| Instant::now() + LATER)) => {}
            () = shared.knocks.again.notified() => due.clear(),
        }
    }
}

/// Returns when to do it again.
async fn knock(shared: &Shared, device: &PairedDevice) -> Duration {
    // A session keeps the way open by itself.
    if shared.sessions.open_with(device.id).is_some() {
        return OFTEN;
    }
    let known = device.addresses.iter();
    let mut direct = shared.nearby.addresses(device.id);
    direct.extend(known.filter_map(|text| text.parse::<SocketAddr>().ok()));
    if direct.is_empty() {
        return LATER;
    }
    let Ok(address) = endpoint::address(device.id, direct, &RelayMode::Off, &[]) else {
        return LATER;
    };
    let Ok(conn) = endpoint::connect(&shared.endpoint, address, ALPN_KNOCK, TIME).await else {
        return LATER;
    };
    match timeout(TIME, conn.closed()).await {
        Ok(error) => match seen_at(&error) {
            Some(address) if endpoint::is_own(&shared.endpoint, address) => SELDOM,
            Some(_) => OFTEN,
            None => LATER,
        },
        Err(_) => LATER,
    }
}

/// Where the other device saw the knock come from.
pub(crate) fn seen_at(error: &ConnectionError) -> Option<SocketAddr> {
    if Close::of(error) != Some(Close::Heard) {
        return None;
    }
    if let ConnectionError::ApplicationClosed(close) = error {
        std::str::from_utf8(&close.reason).ok()?.parse().ok()
    } else {
        None
    }
}

/// A paired device knocked. It gets its answer and nothing else.
pub(crate) fn answer(shared: &Shared, conn: &Connection, id: DeviceId) {
    let from = endpoint::remote_addresses(conn).first().copied();
    let said = from.map(|from| {
        let from = SocketAddr::new(from.ip().to_canonical(), from.port());
        lock(&shared.knocks.from).insert(id, from);
        from.to_string()
    });
    conn.close(
        VarInt::from_u32(Close::Heard.code()),
        said.unwrap_or_default().as_bytes(),
    );
}
