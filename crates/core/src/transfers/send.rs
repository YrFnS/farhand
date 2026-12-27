use std::sync::Arc;
use std::time::Duration;

use farhand_proto::{DeviceId, StreamKind};
use tokio::sync::Semaphore;

use super::report::{OnItsWay, Report};
use super::{Job, Queue, STREAMS};
use crate::files::{Files, Outgoing, send_file};
use crate::session::Session;
use crate::session::errand::connection;
use crate::session::handle::{Progress, ViewerHandle};
use crate::shared::Shared;
use crate::util::lock;
use crate::wire::{give_up, open_bi};
use crate::{Direction, Error, Result, TransferId};

pub(super) const BROKE_OFF: &str =
    "The connection ended before the file was through. Send it again to carry on from there.";

/// A connection made for files stays this long after the last one, as the
/// next often comes soon.
const LINGER: Duration = Duration::from_secs(2);

/// Puts the files in line and returns. What comes of each arrives as events.
pub(crate) fn send(
    shared: &Arc<Shared>,
    device: DeviceId,
    files: Files,
) -> Result<Vec<TransferId>> {
    line_up(shared, device, files.into_outgoing(), false)
}

/// The same for files that the device asked for. They stop when it may not
/// browse any more.
pub(crate) fn send_fetched(
    shared: &Arc<Shared>,
    device: DeviceId,
    files: Files,
) -> Result<Vec<TransferId>> {
    line_up(shared, device, files.into_outgoing(), true)
}

/// Sends a file again that didn't go through. It carries on where it stopped.
pub(crate) fn again(shared: &Arc<Shared>, id: TransferId) -> Result<TransferId> {
    let unknown = || {
        Error::File(String::from(
            "That file isn't known any more. Pick it again.",
        ))
    };
    let unsent = shared.transfers.take(id).ok_or_else(unknown)?;
    let ids = line_up(shared, unsent.device, vec![unsent.file], unsent.fetched)?;
    ids.into_iter().next().ok_or_else(unknown)
}

fn line_up(
    shared: &Arc<Shared>,
    device: DeviceId,
    files: Vec<Outgoing>,
    fetched: bool,
) -> Result<Vec<TransferId>> {
    if shared.store.device(device).is_none() {
        return Err(Error::NotPaired);
    }
    let jobs: Vec<Job> = files
        .into_iter()
        .map(|file| Job {
            ticket: shared.transfers.ticket(),
            file,
            fetched,
        })
        .collect();
    let ids = jobs.iter().map(|job| job.ticket.id).collect();

    let mut queues = lock(&shared.transfers.queues);
    let known = queues.get(&device).cloned();
    let queue = known.clone().unwrap_or_default();
    lock(&queue.jobs).extend(jobs);
    queue.more.notify_one();
    if known.is_none() {
        queues.insert(device, Arc::clone(&queue));
        let task = Arc::clone(shared);
        shared.spawn(async move { work(&task, device, &queue).await });
    }
    Ok(ids)
}

/// Sends what is in line for one device, a few files at a time.
async fn work(shared: &Arc<Shared>, device: DeviceId, queue: &Arc<Queue>) {
    let places = Arc::new(Semaphore::new(STREAMS as usize));
    // A connection of its own, where the person has none open.
    let mut own: Option<Arc<ViewerHandle>> = None;
    let mut last: Option<Arc<Session>> = None;
    loop {
        let job = lock(&queue.jobs).pop_front();
        let Some(job) = job else {
            tokio::select! {
                () = queue.more.notified() => continue,
                () = idle(&places, own.as_deref()) => {}
            }
            // New files find this queue or none, so look again before it
            // goes.
            let mut queues = lock(&shared.transfers.queues);
            if lock(&queue.jobs).is_empty() {
                queues.remove(&device);
                break;
            }
            continue;
        };
        if job.ticket.cancel.is_cancelled() {
            fail(shared, device, job, "Cancelled.");
            continue;
        }
        // Before the connection, which could be gone by the time that a place
        // is free.
        let place = tokio::select! {
            place = Arc::clone(&places).acquire_owned() => place,
            () = job.ticket.cancel.cancelled() => {
                fail(shared, device, job, "Cancelled.");
                continue;
            }
        };
        let Ok(place) = place else { continue };
        let session = tokio::select! {
            session = connection(shared, device, &mut own, last.as_deref()) => session,
            () = job.ticket.cancel.cancelled() => {
                fail(shared, device, job, "Cancelled.");
                continue;
            }
        };
        let session = match session {
            Ok(session) => Arc::clone(last.insert(session)),
            Err(reason) => {
                // The same would come of trying it for each of the others.
                let rest = std::mem::take(&mut *lock(&queue.jobs));
                for job in std::iter::once(job).chain(rest) {
                    fail(shared, device, job, reason);
                }
                continue;
            }
        };
        let shared = Arc::clone(shared);
        tokio::spawn(async move {
            send_one(&shared, &session, job).await;
            drop(place);
        });
    }
    if let Some(own) = own {
        own.end();
    }
}

/// Resolves when nothing is on its way any more, and for a connection made
/// for files, when nothing has been for a moment.
async fn idle(places: &Semaphore, own: Option<&ViewerHandle>) {
    let _all = places.acquire_many(STREAMS).await;
    if let Some(own) = own {
        linger(own).await;
    }
}

/// Resolves when no file has been on its way over a connection for a moment,
/// or when it is over.
pub(crate) async fn linger(own: &ViewerHandle) {
    let Progress::Open(session) = own.progress.borrow().clone() else {
        return;
    };
    let mut files = session.files.subscribe();
    loop {
        if files.wait_for(|files| *files == 0).await.is_err() {
            return;
        }
        tokio::select! {
            _ = files.changed() => {}
            () = tokio::time::sleep(LINGER) => return,
            _ = session.over() => return,
        }
    }
}

/// One that never got as far as a stream.
fn fail(shared: &Shared, device: DeviceId, job: Job, reason: &str) {
    let report = start(shared, device, &job);
    shared.transfers.keep(device, job);
    report.failed(reason);
}

fn start(shared: &Shared, device: DeviceId, job: &Job) -> Report {
    Report::start(
        shared.events.clone(),
        job.ticket.id,
        device,
        Direction::Sending,
        &job.file.relative,
        job.file.size,
    )
}

/// What a stream's end means for people. It says little itself, but whether
/// the connection is still there says the rest.
pub(super) fn explain_break(session: &Session, error: &Error) -> String {
    if session.conn.close_reason().is_some() {
        String::from(BROKE_OFF)
    } else if matches!(error, Error::Network(_)) {
        String::from("The other device stopped it.")
    } else {
        error.to_string()
    }
}

async fn send_one(shared: &Shared, session: &Session, job: Job) {
    let _on_its_way = OnItsWay::new(session);
    let mut report = start(shared, session.device, &job);
    let mut rights = session.rights.subscribe();
    let sending = async {
        let (mut send, mut recv) = open_bi(&session.conn, StreamKind::File)
            .await
            .map_err(|_| String::from(BROKE_OFF))?;
        let result = {
            let mut progress = |done| report.progress(done);
            let sending = send_file(&job.file, &mut send, &mut recv, &mut progress);
            tokio::select! {
                biased;
                () = job.ticket.cancel.cancelled() => Err(String::from("Cancelled.")),
                _ = session.over() => Err(String::from(BROKE_OFF)),
                _ = rights.wait_for(|rights| job.fetched && !rights.browse) => {
                    Err(String::from("The device may not take files from here any more."))
                }
                result = sending => result.map_err(|error| explain_break(session, &error)),
            }
        };
        if result.is_ok() {
            let _ = send.finish();
        } else {
            give_up(&mut send);
        }
        result
    };
    match sending.await {
        Ok(()) => report.done(None),
        Err(reason) => {
            // Before the app hears of it, which may send it again at once.
            shared.transfers.keep(session.device, job);
            report.failed(reason);
        }
    }
}
