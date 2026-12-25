//! The door. Everyone who connects has to prove a key in the handshake, and
//! this looks the key up before reading anything else.

use std::net::IpAddr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use farhand_proto::{ALPN_KNOCK, ALPN_PAIR, DeviceId, EndReason};
use iroh::endpoint::{Connection, Incoming, IncomingAddr};
use tokio::sync::Semaphore;

use crate::gate::Strikes;
use crate::shared::Shared;
use crate::util::lock;
use crate::wire::Close;
use crate::{knock, pairing, session};

/// Handshakes at a time. Each costs this device some work before anyone has
/// proven anything.
const HANDSHAKES: usize = 16;
/// With fewer places left than this, a caller first has to show that it
/// really is at the address it says.
const GETTING_FULL: usize = 8;
const HANDSHAKE_TIME: Duration = Duration::from_secs(if cfg!(test) { 2 } else { 5 });

pub(crate) async fn run(shared: Arc<Shared>) {
    let strikes = Arc::new(Mutex::new(Strikes::default()));
    let places = Arc::new(Semaphore::new(HANDSHAKES));
    loop {
        let incoming = tokio::select! {
            () = shared.stop.cancelled() => return,
            incoming = shared.endpoint.accept() => incoming,
        };
        let Some(incoming) = incoming else { return };
        let address = ip(&incoming);
        if address.is_some_and(|ip| !lock(&strikes).may_try(ip, Instant::now())) {
            incoming.ignore();
            continue;
        }
        if places.available_permits() < GETTING_FULL && !incoming.remote_addr_validated() {
            // An error says that it was validated after all.
            let _ = incoming.retry();
            continue;
        }
        let Ok(place) = Arc::clone(&places).try_acquire_owned() else {
            incoming.refuse();
            continue;
        };
        // Anyone can write any address on a first packet. A failure counts
        // only against one that proved to be there, or a stranger could keep
        // a paired device out by knocking in its name.
        let proven = incoming.remote_addr_validated();
        let (task, strikes) = (Arc::clone(&shared), Arc::clone(&strikes));
        shared.spawn(async move {
            let conn = tokio::select! {
                () = task.stop.cancelled() => return,
                conn = handshake(incoming) => conn,
            };
            drop(place);
            let strike = || {
                if let Some(ip) = address {
                    lock(&strikes).strike(ip, Instant::now());
                }
            };
            match conn {
                Some(conn) => {
                    if !admit(&task, conn).await {
                        strike();
                    }
                }
                None if proven => strike(),
                None => {}
            }
        });
    }
}

/// Devices behind a relay have no address of their own here. The number of
/// handshakes at a time is their only limit.
fn ip(incoming: &Incoming) -> Option<IpAddr> {
    if let IncomingAddr::Ip(address) = incoming.remote_addr() {
        Some(address.ip().to_canonical())
    } else {
        None
    }
}

async fn handshake(incoming: Incoming) -> Option<Connection> {
    let accepting = incoming.accept().ok()?;
    tokio::time::timeout(HANDSHAKE_TIME, accepting)
        .await
        .ok()?
        .ok()
}

/// Serves the caller, or hangs up at once. Returns false for one that had no
/// business here.
async fn admit(shared: &Arc<Shared>, conn: Connection) -> bool {
    let id = DeviceId(*conn.remote_id().as_bytes());
    if conn.alpn() == ALPN_PAIR {
        return pairing::answer(shared, conn, id).await;
    }
    if let Some(device) = shared.store.device(id) {
        if conn.alpn() == ALPN_KNOCK {
            knock::answer(shared, &conn, id);
            return true;
        }
        session::host::run(Arc::clone(shared), conn, device).await;
        true
    } else {
        Close::End(EndReason::Unpaired).close(&conn);
        false
    }
}
