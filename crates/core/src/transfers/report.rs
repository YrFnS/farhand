use std::path::PathBuf;
use std::time::{Duration, Instant};

use farhand_proto::DeviceId;

use crate::events::EventSender;
use crate::{Direction, Event, TransferId, TransferState, TransferStatus};

const EVERY: Duration = Duration::from_millis(250);

/// Tells the app how one transfer goes: at the start, a few times a second,
/// and at the end.
pub(super) struct Report {
    events: EventSender,
    status: TransferStatus,
    last: Instant,
}

impl Report {
    pub(super) fn start(
        events: EventSender,
        id: TransferId,
        device: DeviceId,
        direction: Direction,
        name: &str,
        size: u64,
    ) -> Self {
        let report = Self {
            events,
            status: TransferStatus {
                id,
                device,
                direction,
                name: name.chars().filter(|c| !c.is_control()).take(512).collect(),
                size,
                done: 0,
                state: TransferState::Running,
            },
            last: Instant::now(),
        };
        report.tell();
        report
    }

    pub(super) fn progress(&mut self, done: u64) {
        self.status.done = done.min(self.status.size);
        if self.last.elapsed() >= EVERY {
            self.last = Instant::now();
            self.tell();
        }
    }

    pub(super) fn done(mut self, saved_at: Option<PathBuf>) {
        self.status.done = self.status.size;
        self.status.state = TransferState::Done(saved_at);
        self.tell();
    }

    pub(super) fn failed(mut self, reason: impl Into<String>) {
        self.status.state = TransferState::Failed(reason.into());
        self.tell();
    }

    fn tell(&self) {
        self.events.send(Event::Transfer(self.status.clone()));
    }
}

/// Counts a file on its way over a session, so that a connection made only
/// for files stays while there are any.
pub(super) struct OnItsWay<'a>(pub(super) &'a crate::session::Session);

impl<'a> OnItsWay<'a> {
    pub(super) fn new(session: &'a crate::session::Session) -> Self {
        session.files.send_modify(|files| *files += 1);
        Self(session)
    }
}

impl Drop for OnItsWay<'_> {
    fn drop(&mut self) {
        self.0.files.send_modify(|files| *files -= 1);
    }
}
