//! What follows a change of the rights of a session that is served.

use farhand_proto::{EndReason, HostMessage, Rights};

use super::{Host, screens};

impl Host {
    /// Acts on a right that was taken at once, and tells the viewer. The two
    /// don't wait for each other: a viewer that stops reading holds up only
    /// what it is told.
    pub(super) async fn follow_rights(&self, before: Rights) -> EndReason {
        tokio::select! {
            reason = self.act_on_rights(before) => reason,
            reason = self.tell_rights(before) => reason,
        }
    }

    async fn act_on_rights(&self, mut before: Rights) -> EndReason {
        let mut changes = self.session.rights.subscribe();
        if before.control {
            self.expect_input();
        }
        loop {
            let rights = match changes.wait_for(|rights| *rights != before).await {
                Ok(rights) => *rights,
                Err(_) => return EndReason::Failed,
            };
            if !rights.control {
                self.input.release();
            } else if !before.control {
                self.expect_input();
            }
            if !(rights.control && rights.view) {
                self.own_screen.taken();
                self.dark_screen.taken();
            }
            self.video.wake();
            self.audio.poke();
            before = rights;
        }
    }

    async fn tell_rights(&self, mut before: Rights) -> EndReason {
        let mut changes = self.session.rights.subscribe();
        loop {
            let rights = match changes.wait_for(|rights| *rights != before).await {
                Ok(rights) => *rights,
                Err(_) => return EndReason::Failed,
            };
            self.tell(HostMessage::Rights(rights)).await;
            if rights.view && !before.view {
                let screens = screens(&self.shared, rights).await;
                self.tell(HostMessage::Screens(screens)).await;
            }
            before = rights;
        }
    }

    fn expect_input(&self) {
        if self.shared.backend.opens_input_early() {
            self.input.ready();
            self.input_thread.start();
        }
    }
}
