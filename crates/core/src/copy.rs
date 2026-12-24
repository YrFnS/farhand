//! One copy for another device, sent because a person said so and not because
//! they copied something. That goes through `sync`.

use std::sync::Arc;
use std::time::Duration;

use farhand_proto::{ClipboardContent, DeviceId, StreamKind};

use crate::clipboard::send_content;
use crate::session::errand::connection;
use crate::session::handle::ViewerHandle;
use crate::shared::Shared;
use crate::sync::most;
use crate::wire::{COPY_FAILED, COPY_REFUSED, open_uni};
use crate::{Error, Result};

/// A copy that isn't there by then won't be.
const TIME: Duration = Duration::from_secs(60);

const REFUSED: &str = "The other device doesn't take copies from this one. Look there at the \
                       clipboard's switches, for this device and under Settings.";

const FAILED: &str = "The other device couldn't put the copy on its clipboard. It may be too large \
                      for the limit there.";

pub(crate) async fn send(
    shared: &Arc<Shared>,
    device: DeviceId,
    content: &ClipboardContent,
) -> Result<()> {
    if shared.store.device(device).is_none() {
        return Err(Error::NotPaired);
    }
    let mut own = None;
    let sent = tokio::time::timeout(TIME, deliver(shared, device, content, &mut own))
        .await
        .unwrap_or_else(|_| {
            Err(Error::Network(String::from(
                "the copy took too long to arrive",
            )))
        });
    if let Some(own) = own {
        own.end();
    }
    sent
}

async fn deliver(
    shared: &Arc<Shared>,
    device: DeviceId,
    content: &ClipboardContent,
    own: &mut Option<Arc<ViewerHandle>>,
) -> Result<()> {
    let session = connection(shared, device, own, None)
        .await
        .map_err(|reason| Error::Refused(String::from(reason)))?;
    let refused = || Error::Refused(String::from(REFUSED));
    if session
        .theirs
        .borrow()
        .is_some_and(|rights| !rights.clipboard)
    {
        return Err(refused());
    }
    let mut stream = open_uni(&session.conn, StreamKind::Clipboard)
        .await
        .map_err(|_| broke_off())?;
    let most = most(shared);
    let written = send_content(&mut stream, content, most).await;
    if content.size() > most {
        return written;
    }
    // Else it broke off because the other device said no, or is gone. It lets go of the stream once the copy is on its clipboard.
    match stream.stopped().await {
        Ok(Some(COPY_REFUSED)) => Err(refused()),
        Ok(Some(COPY_FAILED)) => Err(Error::Refused(String::from(FAILED))),
        Ok(_) => Ok(()),
        Err(_) => Err(broke_off()),
    }
}

fn broke_off() -> Error {
    Error::Network(String::from("the connection ended before the copy arrived"))
}
