use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use farhand_proto::DeviceId;
use tokio::sync::oneshot;

use super::Session;
use crate::events::EventSender;
use crate::util::lock;
use crate::{ApprovalId, Event};

/// Questions that wait for someone at this device.
#[derive(Default)]
pub(crate) struct Approvals {
    waiting: Mutex<HashMap<ApprovalId, Question>>,
    count: AtomicU64,
}

struct Question {
    device: DeviceId,
    answer: oneshot::Sender<bool>,
}

impl Approvals {
    /// Returns whether someone still waited for it.
    pub(crate) fn answer(&self, id: ApprovalId, yes: bool) -> bool {
        let question = lock(&self.waiting).remove(&id);
        question.is_some_and(|question| question.answer.send(yes).is_ok())
    }

    /// Asks, and waits for a yes. A no and silence are both a no. Giving the
    /// device unattended access is a yes too. When the device hangs up,
    /// whoever waits for this stops doing so.
    pub(crate) async fn ask(
        &self,
        session: &Session,
        name: String,
        time: Duration,
        events: &EventSender,
    ) -> bool {
        let Some((id, answer)) = self.open(session.device) else {
            return false;
        };
        events.send(Event::Approval {
            id,
            device: session.device,
            name,
        });
        // Also when nobody waits for the answer any more.
        let _asked = Asked {
            approvals: self,
            id,
            events,
        };
        let mut rights = session.rights.subscribe();
        tokio::select! {
            answer = answer => answer.unwrap_or(false),
            rights = rights.wait_for(|rights| rights.unattended) => rights.is_ok(),
            () = tokio::time::sleep(time) => false,
        }
    }

    /// One question for each device is enough to answer.
    fn open(&self, device: DeviceId) -> Option<(ApprovalId, oneshot::Receiver<bool>)> {
        let mut waiting = lock(&self.waiting);
        if waiting.values().any(|question| question.device == device) {
            return None;
        }
        let id = ApprovalId(self.count.fetch_add(1, Ordering::Relaxed) + 1);
        let (answer, receiver) = oneshot::channel();
        waiting.insert(id, Question { device, answer });
        Some((id, receiver))
    }
}

struct Asked<'a> {
    approvals: &'a Approvals,
    id: ApprovalId,
    events: &'a EventSender,
}

impl Drop for Asked<'_> {
    fn drop(&mut self) {
        lock(&self.approvals.waiting).remove(&self.id);
        self.events.send(Event::ApprovalOver(self.id));
    }
}
