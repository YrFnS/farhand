use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use farhand_proto::{ALPN_SESSION, DeviceId, EndReason};
use iroh::endpoint::Connection;

use crate::RelayMode;
use crate::endpoint::{address, connect};
use crate::shared::Shared;
use crate::wire::Close;

/// Through a relay both sides first have to find a way.
const TIME: Duration = Duration::from_secs(10);
/// Without one a device answers in the time of a few round trips or isn't
/// there. Each question comes later than the one before it, so a new try
/// finds a device that just came back sooner than waiting on does.
const TIME_DIRECT: Duration = Duration::from_secs(4);
/// A device on the home network answers a call for it well within this.
const LOOK_AROUND: Duration = Duration::from_secs(3);

/// Connects to a paired device: where the home network shows it, where it was
/// last reached, and through a relay if the settings have one. All are tried
/// at once.
pub(crate) async fn dial(shared: &Arc<Shared>, id: DeviceId) -> Result<Connection, EndReason> {
    let device = shared.store.device(id).ok_or(EndReason::Unpaired)?;
    let relay = shared.relay.clone();
    let mut tried: Vec<SocketAddr> = shared.nearby.addresses(id);
    let known = device.addresses.iter();
    tried.extend(known.filter_map(|text| text.parse::<SocketAddr>().ok()));
    if tried.is_empty() {
        tried = shared.nearby.wait_for(id, LOOK_AROUND).await;
        if tried.is_empty() && relay == RelayMode::Off {
            return Err(EndReason::Failed);
        }
    }
    let mut closed = match reach(shared, id, &tried, &relay).await {
        Ok(conn) => return Ok(conn),
        Err(closed) => closed,
    };
    // It may have moved since, and shown up on the home network meanwhile.
    let now = shared.nearby.addresses(id);
    if closed.is_none() && now.iter().any(|address| !tried.contains(address)) {
        closed = match reach(shared, id, &now, &relay).await {
            Ok(conn) => return Ok(conn),
            Err(closed) => closed,
        };
    }
    match closed {
        Some(Close::End(reason)) => Err(reason),
        Some(Close::NotPairing | Close::WrongCode | Close::Busy | Close::Paired) | None => {
            Err(EndReason::Failed)
        }
    }
}

async fn reach(
    shared: &Shared,
    id: DeviceId,
    addresses: &[SocketAddr],
    relay: &RelayMode,
) -> Result<Connection, Option<Close>> {
    let address = address(id, addresses.iter().copied(), relay).map_err(|_| None)?;
    let time = if *relay == RelayMode::Off {
        TIME_DIRECT
    } else {
        TIME
    };
    connect(&shared.endpoint, address, ALPN_SESSION, time)
        .await
        .map_err(|failed| failed.0)
}
