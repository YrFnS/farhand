//! What a viewer asks of the host beside pictures, sound and input. The right
//! to it is looked at here, at the moment it happens.

use std::sync::Arc;

use farhand_proto::{HostMessage, PowerAct};
use tokio::sync::mpsc;

use super::Session;
use crate::Event;
use crate::kind::Kind;
use crate::shared::Shared;

const NO_FILES: &str = "The other device lets this one get files only when it may see its screen \
                        and control it.";
const NO_PERSON: &str = "Files can be picked there only once someone has signed in.";
const NO_POWER: &str = "The other device doesn't let this one control it.";

/// The app opens its own window for it, which the viewer then uses like any
/// other. So it gets at nothing that it couldn't send itself from there.
pub(super) async fn pick_files(
    shared: &Shared,
    session: &Session,
    control: &mpsc::Sender<HostMessage>,
) {
    let rights = *session.rights.borrow();
    match shared.kind {
        Kind::Device if rights.view && rights.control => {
            shared.events.send(Event::FilesWanted(session.device));
        }
        Kind::Device => refuse(control, NO_FILES).await,
        Kind::Door => refuse(control, NO_PERSON).await,
    }
}

pub(super) async fn power(
    shared: &Arc<Shared>,
    session: &Session,
    control: &mpsc::Sender<HostMessage>,
    act: PowerAct,
) {
    if !session.rights.borrow().control {
        refuse(control, NO_POWER).await;
        return;
    }
    let backend = Arc::clone(&shared.backend);
    let control = control.clone();
    // Some systems return only once the device is awake again.
    shared.runtime.spawn_blocking(move || {
        if let Err(error) = backend.power(act) {
            // The writer ends only with the connection.
            let _ = control.blocking_send(HostMessage::Refused {
                reason: error.to_string(),
            });
        }
    });
}

async fn refuse(control: &mpsc::Sender<HostMessage>, reason: &str) {
    let _ = control
        .send(HostMessage::Refused {
            reason: reason.into(),
        })
        .await;
}
