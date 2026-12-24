//! Who looks at which screen, for a system that gives each screen's picture
//! to one at a time.

use std::sync::{Arc, Mutex};

use farhand_proto::{DeviceId, HostMessage, ScreenId};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use super::desk::VideoDesk;
use crate::SessionId;
use crate::util::lock;

pub(super) const TAKEN: &str = "Another device looks at that screen now, and Windows gives its \
                                picture to one at a time. It comes here when that one stops.";
const REPLACED: &str = "This device looks at that screen in a newer session.";

#[derive(Default)]
pub(crate) struct Looks(Mutex<Vec<Look>>);

pub(super) struct Look {
    pub session: SessionId,
    pub device: DeviceId,
    pub screen: ScreenId,
    pub desk: Arc<VideoDesk>,
    pub control: mpsc::Sender<HostMessage>,
    /// Ends what this look still waits for on the network.
    pub over: CancellationToken,
}

impl Looks {
    /// Whether the screen is free for it. A device that lost its connection
    /// comes back before the old one is noticed to be gone, so it takes the
    /// screen from itself.
    pub(super) fn begin(&self, look: Look) -> bool {
        let mut looks = lock(&self.0);
        looks.retain(|old| old.session != look.session);
        let old = looks.iter().position(|old| old.screen == look.screen);
        if let Some(old) = old {
            if looks[old].device != look.device {
                return false;
            }
            let old = looks.remove(old);
            old.desk.stop();
            old.over.cancel();
            // One that is gone doesn't read it.
            let _ = old.control.try_send(HostMessage::VideoStopped {
                screen: old.screen,
                reason: String::from(REPLACED),
            });
        }
        looks.push(look);
        true
    }

    pub(super) fn end(&self, session: SessionId) {
        lock(&self.0).retain(|look| look.session != session);
    }
}
