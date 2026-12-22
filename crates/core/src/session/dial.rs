use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use farhand_proto::{ALPN_SESSION, DeviceId, EndReason};
use iroh::endpoint::Connection;

use crate::endpoint::{address, connect};
use crate::shared::Shared;
use crate::wire::Close;
use crate::{PairedDevice, RelayMode};

const TIME: Duration = Duration::from_secs(10);
/// A device on the home network answers a call for it well within this.
const LOOK_AROUND: Duration = Duration::from_secs(3);

/// Connects to a paired device: where the home network shows it, where it was
/// last reached, and through the relays of both if the settings have one. All are tried
/// at once.
pub(crate) async fn dial(shared: &Arc<Shared>, id: DeviceId) -> Result<Connection, EndReason> {
    let device = shared.store.device(id).ok_or(EndReason::Unpaired)?;
    let relay = shared.relay.borrow().clone();
    let mut tried: Vec<SocketAddr> = shared.nearby.addresses(id);
    let known = device.addresses.iter();
    tried.extend(known.filter_map(|text| text.parse::<SocketAddr>().ok()));
    if tried.is_empty() {
        tried = shared.nearby.wait_for(id, LOOK_AROUND).await;
        if tried.is_empty() && relay == RelayMode::Off {
            return Err(EndReason::Failed);
        }
    }
    let mut closed = match reach(shared, &device, &tried, &relay).await {
        Ok(conn) => return Ok(conn),
        Err(closed) => closed,
    };
    // It may have moved since, and shown up on the home network meanwhile.
    let now = shared.nearby.addresses(id);
    if closed.is_none() && now.iter().any(|address| !tried.contains(address)) {
        closed = match reach(shared, &device, &now, &relay).await {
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
    device: &PairedDevice,
    addresses: &[SocketAddr],
    relay: &RelayMode,
) -> Result<Connection, Option<Close>> {
    let direct = addresses.iter().copied();
    let address = address(device.id, direct, relay, &device.relays).map_err(|_| None)?;
    connect(&shared.endpoint, address, ALPN_SESSION, TIME)
        .await
        .map_err(|failed| failed.0)
}
