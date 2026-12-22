use std::sync::{Arc, Mutex};
use std::time::Duration;

use farhand_proto::{FileAnswer, FileOffer};
use iroh::endpoint::{RecvStream, SendStream};

use super::report::{OnItsWay, Report};
use crate::Direction;
use crate::files::receive_file;
use crate::session::Session;
use crate::shared::Shared;
use crate::util::lock;
use crate::wire::{RESET, give_up, read_message, write_message};

/// Takes a file from the other device, if it may leave files here.
pub(crate) async fn receive(
    shared: &Arc<Shared>,
    session: &Session,
    mut send: SendStream,
    mut recv: RecvStream,
) {
    let _on_its_way = OnItsWay::new(session);
    let folder = shared.store.settings().download_dir;
    let mut rights = session.rights.subscribe();
    if folder.as_os_str().is_empty() {
        shared.events.notice(
            "A device wants to send a file, but there is no folder for received files. Pick one \
             in the settings.",
        );
        return refuse(session, send, recv).await;
    }
    if !rights.borrow().files {
        return refuse(session, send, recv).await;
    }

    let ticket = shared.transfers.ticket();
    // Both functions below work with it, though never at the same time.
    let report: Mutex<Option<Report>> = Mutex::new(None);
    let mut on_offer = |offer: &FileOffer| {
        *lock(&report) = Some(Report::start(
            shared.events.clone(),
            ticket.id,
            session.device,
            Direction::Receiving,
            &offer.path,
            offer.size,
        ));
    };
    let mut progress = |done| {
        if let Some(report) = lock(&report).as_mut() {
            report.progress(done);
        }
    };
    let result = {
        let receiving = receive_file(&folder, &mut send, &mut recv, &mut on_offer, &mut progress);
        tokio::select! {
            biased;
            () = ticket.cancel.cancelled() => Err(String::from("Cancelled.")),
            _ = rights.wait_for(|rights| !rights.files) => {
                Err(String::from("The device isn't allowed to send files any more."))
            }
            _ = session.over() => Err(String::from(super::send::BROKE_OFF)),
            result = receiving => {
                result.map_err(|error| super::send::explain_break(session, &error))
            }
        }
    };
    let report = lock(&report).take();
    match result {
        Ok(path) => {
            let _ = send.finish();
            if let Some(report) = report {
                report.done(Some(path));
            }
        }
        Err(reason) => {
            // The other side may still be told why, so what was written
            // stays, and only the rest of the file is turned down.
            let _ = recv.stop(RESET);
            if ticket.cancel.is_cancelled() {
                give_up(&mut send);
            } else {
                let _ = send.finish();
            }
            if let Some(report) = report {
                report.failed(reason);
            }
        }
    }
}

/// Says no, without looking at what it is. The other side hears it when it
/// has made its offer, so its stream has to stay open until then.
async fn refuse(session: &Session, mut send: SendStream, mut recv: RecvStream) {
    let said = write_message(&mut send, &FileAnswer::Refused).await;
    let _ = send.finish();
    if said.is_ok() {
        let offer = tokio::time::timeout(
            Duration::from_secs(600),
            read_message::<_, FileOffer>(&mut recv),
        );
        tokio::select! {
            _ = offer => {}
            _ = session.over() => {}
        }
    }
}
