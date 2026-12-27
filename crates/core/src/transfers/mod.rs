//! Which files are on their way, and over which connection. What goes over
//! the stream of one file is in `files`.

mod receive;
mod report;
mod send;

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use farhand_proto::DeviceId;
use tokio::sync::Notify;
use tokio_util::sync::CancellationToken;

pub(crate) use receive::receive;
pub(crate) use send::{again, linger, send, send_fetched};

use crate::TransferId;
use crate::files::Outgoing;
use crate::util::lock;

/// Files that didn't go through and can be sent again by their number. The
/// oldest are forgotten.
const KEPT: usize = 200;

/// Files at a time in each direction of a connection.
pub(crate) const STREAMS: u32 = 3;

#[derive(Default)]
pub(crate) struct Transfers {
    count: AtomicU64,
    /// Those that can still be cancelled.
    cancel: Mutex<HashMap<TransferId, CancellationToken>>,
    /// Files that wait, for each device that some are being sent to.
    queues: Mutex<HashMap<DeviceId, Arc<Queue>>>,
    failed: Mutex<VecDeque<Unsent>>,
}

struct Unsent {
    id: TransferId,
    device: DeviceId,
    file: Outgoing,
    fetched: bool,
}

#[derive(Default)]
struct Queue {
    jobs: Mutex<VecDeque<Job>>,
    more: Notify,
}

struct Job {
    ticket: Ticket,
    file: Outgoing,
    /// The other device took it itself, and may only as long as it may
    /// browse.
    fetched: bool,
}

/// A transfer that a person can cancel. Dropping it takes it off that list.
struct Ticket {
    id: TransferId,
    cancel: CancellationToken,
    transfers: Arc<Transfers>,
}

impl Transfers {
    pub(crate) fn cancel(&self, id: TransferId) {
        if let Some(cancel) = lock(&self.cancel).get(&id) {
            cancel.cancel();
        }
    }

    fn keep(&self, device: DeviceId, job: Job) {
        let mut failed = lock(&self.failed);
        if failed.len() == KEPT {
            failed.pop_front();
        }
        failed.push_back(Unsent {
            id: job.ticket.id,
            device,
            file: job.file,
            fetched: job.fetched,
        });
    }

    /// How many files are in line for the device.
    pub(crate) fn waiting(&self, device: DeviceId) -> usize {
        let queue = lock(&self.queues).get(&device).cloned();
        queue.map_or(0, |queue| lock(&queue.jobs).len())
    }

    fn take(&self, id: TransferId) -> Option<Unsent> {
        let mut failed = lock(&self.failed);
        let place = failed.iter().position(|unsent| unsent.id == id)?;
        failed.remove(place)
    }

    fn ticket(self: &Arc<Self>) -> Ticket {
        let id = TransferId(self.count.fetch_add(1, Ordering::Relaxed) + 1);
        let cancel = CancellationToken::new();
        lock(&self.cancel).insert(id, cancel.clone());
        Ticket {
            id,
            cancel,
            transfers: Arc::clone(self),
        }
    }
}

impl Drop for Ticket {
    fn drop(&mut self) {
        lock(&self.transfers.cancel).remove(&self.id);
    }
}
