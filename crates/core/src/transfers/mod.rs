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
pub(crate) use send::send_files;

use crate::TransferId;
use crate::files::Outgoing;
use crate::util::lock;

/// Files at a time in each direction of a connection.
pub(crate) const STREAMS: u32 = 3;

#[derive(Default)]
pub(crate) struct Transfers {
    count: AtomicU64,
    /// Those that can still be cancelled.
    cancel: Mutex<HashMap<TransferId, CancellationToken>>,
    /// Files that wait, for each device that some are being sent to.
    queues: Mutex<HashMap<DeviceId, Arc<Queue>>>,
}

#[derive(Default)]
struct Queue {
    jobs: Mutex<VecDeque<Job>>,
    more: Notify,
}

struct Job {
    ticket: Ticket,
    file: Outgoing,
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
