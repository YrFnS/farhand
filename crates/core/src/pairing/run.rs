//! Pairing over a real connection, from either end.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use farhand_proto::{ALPN_PAIR, DeviceId, DeviceInfo, EndReason, FrameError, Reach};
use iroh::EndpointAddr;
use iroh::endpoint::{Connection, SendStream};

use super::exchange::{self, Binding, By, ExchangeError};
use super::offer::{Begin, Try};
use crate::shared::Shared;
use crate::wire::{Close, read_message, write_message};
use crate::{Event, PairedDevice, endpoint, reach};

/// One device may not keep the others from trying.
const ONE_TRY: Duration = Duration::from_secs(8);
const JOINING: Duration = Duration::from_secs(12);

const HALFWAY: &str = "The other device hung up before pairing was done. Try again.";

/// Someone wants to pair with this device. Returns false for one that had no
/// business here.
pub(crate) async fn answer(shared: &Arc<Shared>, conn: Connection, id: DeviceId) -> bool {
    let attempt = match shared.offers.begin() {
        Begin::Try(attempt) => attempt,
        Begin::Closed => {
            Close::NotPairing.close(&conn);
            return false;
        }
        Begin::Busy => {
            Close::Busy.close(&conn);
            return true;
        }
    };
    let used = AtomicBool::new(false);
    let serve = serve(shared, &conn, id, &attempt, &used);
    let result = tokio::select! {
        () = shared.stop.cancelled() => return true,
        result = tokio::time::timeout(ONE_TRY, serve) => result,
    };
    let (close, text, fair) = match result {
        Ok(Ok((device, mut send))) => {
            // It is trusted from here on, whatever becomes of the connection.
            // The owner has to know that.
            paired(shared, device);
            shared.events.send(Event::PairingClosed);
            tokio::select! {
                () = shared.stop.cancelled() => return true,
                _ = tokio::time::timeout(ONE_TRY, tell(shared, &mut send)) => {}
            }
            // The other side hangs up once it has saved the pairing too.
            tokio::select! {
                () = shared.stop.cancelled() => {}
                _ = conn.closed() => {}
                () = tokio::time::sleep(Duration::from_secs(3)) => {}
            }
            Close::Paired.close(&conn);
            return true;
        }
        Ok(Err(ExchangeError::Wrong)) => {
            if attempt.wrong() {
                used.store(true, Ordering::Relaxed);
            }
            let text = "A device tried to pair with a wrong code.";
            (Close::WrongCode, text, false)
        }
        Ok(Err(ExchangeError::Version)) => {
            let text = "The other device runs a different version of farhand. Update both.";
            (Close::End(EndReason::Version), text, true)
        }
        Ok(Err(ExchangeError::Closed)) => {
            let text = "Pairing was closed before the other device was done.";
            (Close::NotPairing, text, true)
        }
        Ok(Err(ExchangeError::Io(_))) | Err(_) => (Close::End(EndReason::Failed), HALFWAY, true),
    };
    close.close(&conn);
    shared.events.send(Event::PairingFailed(String::from(text)));
    if used.load(Ordering::Relaxed) {
        shared.events.send(Event::PairingClosed);
    }
    fair
}

/// Ends once the device is saved: nothing may come between that and the word
/// that it is. The stream is for what it still has to be told.
///
/// `used` says that the offer was used up, whatever comes after.
async fn serve(
    shared: &Shared,
    conn: &Connection,
    id: DeviceId,
    attempt: &Try<'_>,
    used: &AtomicBool,
) -> Result<(PairedDevice, SendStream), ExchangeError> {
    let (mut send, mut recv) = conn.accept_bi().await.map_err(lost)?;
    let binding = Binding {
        joiner: id,
        offerer: shared.id,
        session: session_secret(conn)?,
    };
    let password = |by| attempt.passwords.get(by);
    let accept = || {
        let accepted = attempt.accept();
        used.store(accepted, Ordering::Relaxed);
        accepted
    };
    exchange::offer(&mut send, &mut recv, password, &binding, accept).await?;
    let info: DeviceInfo = read_message(&mut recv).await?;
    let told: Reach = read_message(&mut recv).await?;
    let device = save(shared, conn, id, &info, told)?;
    Ok((device, send))
}

/// Who this is, for a device that has just been saved. One that doesn't get it
/// has to pair again to have this one on its list.
async fn tell(shared: &Shared, send: &mut SendStream) -> Result<(), FrameError> {
    write_message(send, &shared.info()).await?;
    write_message(send, &reach::mine(shared).await).await?;
    let _ = send.finish();
    Ok(())
}

/// Pairs with a device that offers it.
pub(crate) async fn join(shared: &Arc<Shared>, address: EndpointAddr, by: By, password: Vec<u8>) {
    let id = DeviceId(*address.id.as_bytes());
    let conn = endpoint::connect(&shared.endpoint, address, ALPN_PAIR, JOINING).await;
    let text = match conn {
        Ok(conn) => {
            let try_it = try_to_join(shared, &conn, id, by, &password);
            let result = tokio::select! {
                () = shared.stop.cancelled() => return,
                result = tokio::time::timeout(JOINING, try_it) => result,
            };
            match result {
                Ok(Ok(device)) => {
                    Close::Paired.close(&conn);
                    paired(shared, device);
                    return;
                }
                Ok(Err(ExchangeError::Version)) => {
                    explain(Some(Close::End(EndReason::Version))).to_owned()
                }
                // The other end couldn't prove that it knows the code.
                Ok(Err(ExchangeError::Wrong)) => explain(Some(Close::WrongCode)).to_owned(),
                Ok(Err(error @ (ExchangeError::Closed | ExchangeError::Io(_)))) => {
                    let gone = tokio::time::timeout(Duration::from_millis(300), conn.closed());
                    match gone.await.ok().as_ref().and_then(Close::of) {
                        Some(close) => explain(Some(close)).to_owned(),
                        None => format!("{HALFWAY} ({error})"),
                    }
                }
                Err(_) => String::from("The other device took too long to answer. Try again."),
            }
        }
        Err(failed) => explain(failed.0).to_owned(),
    };
    shared.events.send(Event::PairingFailed(text));
}

async fn try_to_join(
    shared: &Shared,
    conn: &Connection,
    id: DeviceId,
    by: By,
    password: &[u8],
) -> Result<PairedDevice, ExchangeError> {
    let (mut send, mut recv) = conn.open_bi().await.map_err(lost)?;
    let binding = Binding {
        joiner: shared.id,
        offerer: id,
        session: session_secret(conn)?,
    };
    exchange::join(&mut send, &mut recv, by, password, &binding).await?;
    write_message(&mut send, &shared.info()).await?;
    write_message(&mut send, &reach::mine(shared).await).await?;
    let info: DeviceInfo = read_message(&mut recv).await?;
    let told: Reach = read_message(&mut recv).await?;
    save(shared, conn, id, &info, told)
}

fn save(
    shared: &Shared,
    conn: &Connection,
    id: DeviceId,
    info: &DeviceInfo,
    told: Reach,
) -> Result<PairedDevice, ExchangeError> {
    let failed = |error: crate::Error| {
        shared.events.notice(error.to_string());
        lost(error)
    };
    let device = shared.store.pair(id, info).map_err(failed)?;
    // Without its address it is still paired, only harder to find.
    if let Err(error) = shared.store.seen(id, &endpoint::remote_addresses(conn)) {
        shared.events.notice(error.to_string());
    }
    reach::heard(shared, id, told);
    Ok(shared.store.device(id).unwrap_or(device))
}

fn paired(shared: &Shared, device: PairedDevice) {
    shared.events.send(Event::Paired(device));
    shared.events.send(Event::DevicesChanged);
    // It may be on the list of nearby devices, now with a mark.
    shared.events.send(Event::NearbyChanged);
    shared.knocks.again();
}

/// Bytes that only the two ends of this TLS session know.
fn session_secret(conn: &Connection) -> Result<[u8; 32], ExchangeError> {
    let mut secret = [0; 32];
    conn.export_keying_material(&mut secret, b"farhand pairing 1", b"")
        .map_err(|_| lost("the connection has no secret to export"))?;
    Ok(secret)
}

fn lost(error: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> ExchangeError {
    ExchangeError::Io(std::io::Error::other(error).into())
}

fn explain(close: Option<Close>) -> &'static str {
    match close {
        Some(Close::WrongCode) => "The code is wrong. Look at the other device and try again.",
        Some(Close::NotPairing) => {
            "Pairing isn't open on the other device. Open it there and use the new code."
        }
        Some(Close::Busy) => "Another device is pairing at the moment. Try again in a few seconds.",
        Some(Close::End(EndReason::Version)) => {
            "The other device runs a different version of farhand. Update both."
        }
        Some(
            Close::End(
                EndReason::Closed
                | EndReason::Stopped
                | EndReason::NotAllowed
                | EndReason::Unpaired
                | EndReason::Failed,
            )
            | Close::Paired
            | Close::Heard,
        ) => HALFWAY,
        None => {
            "The other device can't be reached. Check that both are on the same network or VPN \
             and that no firewall blocks farhand."
        }
    }
}
