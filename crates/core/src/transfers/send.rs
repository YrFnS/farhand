use std::sync::Arc;
use std::time::Duration;

use farhand_proto::{DeviceId, EndReason, PointerLook, ScreenId, StreamKind};
use tokio::sync::Semaphore;

use super::report::{OnItsWay, Report};
use super::{Job, Queue, STREAMS};
use crate::files::{Files, send_file};
use crate::session::Session;
use crate::session::handle::{Progress, ViewerHandle};
use crate::session::viewer;
use crate::shared::Shared;
use crate::util::lock;
use crate::wire::{give_up, open_bi};
use crate::{Direction, Error, Result, TransferId, ViewerEvents};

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
    if shared.store.device(device).is_none() {
        return Err(Error::NotPaired);
    }
    let jobs: Vec<Job> = files
        .into_outgoing()
        .into_iter()
        .map(|file| Job {
            ticket: shared.transfers.ticket(),
            file,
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
            start(shared, device, &job).failed("Cancelled.");
            continue;
        }
        // Before the connection, which could be gone by the time that a place
        // is free.
        let place = tokio::select! {
            place = Arc::clone(&places).acquire_owned() => place,
            () = job.ticket.cancel.cancelled() => {
                start(shared, device, &job).failed("Cancelled.");
                continue;
            }
        };
        let Ok(place) = place else { continue };
        let session = tokio::select! {
            session = connection(shared, device, &mut own, last.as_deref()) => session,
            () = job.ticket.cancel.cancelled() => {
                start(shared, device, &job).failed("Cancelled.");
                continue;
            }
        };
        let session = match session {
            Ok(session) => Arc::clone(last.insert(session)),
            Err(reason) => {
                // The same would come of trying it for each of the others.
                let rest = std::mem::take(&mut *lock(&queue.jobs));
                for job in std::iter::once(job).chain(rest) {
                    start(shared, device, &job).failed(reason);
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
    let Some(own) = own else { return };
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

/// An open session with the device, or a new one that only carries files.
async fn connection(
    shared: &Arc<Shared>,
    device: DeviceId,
    own: &mut Option<Arc<ViewerHandle>>,
    last: Option<&Session>,
) -> Result<Arc<Session>, &'static str> {
    if let Some(session) = shared.sessions.open_with(device) {
        return Ok(session);
    }
    // Someone who ended the session on purpose doesn't want a new one for
    // the rest of the files.
    if let Some(last) = last.filter(|last| last.stop.is_cancelled())
        && matches!(
            last.reason(),
            EndReason::Stopped | EndReason::NotAllowed | EndReason::Unpaired
        )
    {
        return Err(explain(last.reason()));
    }
    let handle = viewer::start(shared, device, Arc::new(NobodyLooks))
        .map_err(|_| "This device is out of threads.")?;
    let mut progress = handle.progress.subscribe();
    *own = Some(handle);
    let settled = progress
        .wait_for(|progress| !matches!(progress, Progress::Calling))
        .await
        .map(|progress| progress.clone());
    match settled {
        Ok(Progress::Open(session)) => Ok(session),
        Ok(Progress::Over(reason)) => Err(explain(reason)),
        Ok(Progress::Calling) | Err(_) => Err(BROKE_OFF),
    }
}

fn explain(reason: EndReason) -> &'static str {
    match reason {
        EndReason::Closed | EndReason::Failed => {
            "The other device can't be reached. Check that it is on, and on the same network or \
             VPN."
        }
        EndReason::Stopped => "Someone at the other device stopped it.",
        EndReason::NotAllowed => "Nobody at the other device said yes.",
        EndReason::Unpaired => "The two devices aren't paired any more. Pair them again.",
        EndReason::Version => "The other device runs a different version of farhand. Update both.",
    }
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
        Err(reason) => report.failed(reason),
    }
}

/// A connection for files has no window.
struct NobodyLooks;

impl ViewerEvents for NobodyLooks {
    fn welcome(
        &self,
        _: &farhand_proto::DeviceInfo,
        _: &farhand_proto::Rights,
        _: &[farhand_proto::Screen],
    ) {
    }
    fn screens(&self, _: &[farhand_proto::Screen]) {}
    fn rights(&self, _: &farhand_proto::Rights) {}
    fn video(&self, _: &farhand_proto::VideoParams) {}
    fn picture(&self, _: &farhand_proto::PacketHeader, _: &[u8]) {}
    fn video_stopped(&self, _: &str) {}
    fn audio(&self, _: &farhand_proto::AudioParams) {}
    fn audio_packet(&self, _: &[u8]) {}
    fn audio_stopped(&self, _: &str) {}
    fn pointer(&self, _: PointerLook) {}
    fn own_screen(&self, _: Option<ScreenId>) {}
    fn stats(&self, _: &crate::Stats) {}
    fn refused(&self, _: &str) {}
    fn ended(&self, _: EndReason) {}
}
