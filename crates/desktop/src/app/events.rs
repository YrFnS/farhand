//! What the core reports.

use std::time::Instant;

use farhand_core::{Event, Role, TransferState};

use super::{App, post};
use crate::lang::tr;

/// More finished transfers than this and the oldest leave the list.
const MOST_TRANSFERS: usize = 200;
/// The number of the pairing page in the main window.
const PAIRING: i32 = 5;

impl App {
    pub(super) fn event(&mut self, event: Event) {
        match event {
            Event::Approval { id, name, .. } => {
                let seconds = self.net().map_or(30, |net| net.settings().approval_seconds);
                let theme = crate::options::theme(&self.prefs);
                let shown = self.hosting.ask(id, name, seconds, theme);
                self.check(shown);
                self.start_ticking();
            }
            Event::ApprovalOver(id) => self.hosting.answered(id),
            Event::Paired(device) => {
                self.offer = None;
                self.show_offer(Instant::now());
                self.pairing_busy(false);
                self.show_devices();
                self.say(tr!("{name} is paired", name = device.name), false);
                // On to where it can be connected to.
                if let Some(main) = self.main.as_ref().filter(|main| main.get_page() == PAIRING) {
                    main.set_page(0);
                }
            }
            Event::PairingFailed(why) => {
                self.pairing_busy(false);
                self.say(why, true);
            }
            Event::PairingClosed => {
                self.offer = None;
                self.show_offer(Instant::now());
            }
            Event::DevicesChanged => self.show_devices(),
            Event::NearbyChanged => {
                self.show_devices();
                self.look_for_lost();
            }
            Event::SessionStarted(status) => {
                self.sessions.retain(|session| session.id != status.id);
                self.sessions.push(status);
                self.sessions_changed();
            }
            Event::SessionEnded { id, .. } => {
                self.sessions.retain(|session| session.id != id);
                self.sessions_changed();
            }
            Event::Transfer(status) => {
                self.file_ended(&status);
                let old = self.transfers.iter_mut().find(|old| old.id == status.id);
                if let Some(old) = old {
                    *old = status;
                } else {
                    self.transfers.insert(0, status);
                }
                if self.transfers.len() > MOST_TRANSFERS {
                    let last = self
                        .transfers
                        .iter()
                        .rposition(|transfer| transfer.state != TransferState::Running);
                    last.map(|place| self.transfers.remove(place));
                }
                self.stay_awake();
                self.show_transfers();
            }
            Event::FilesWanted(device) => self.files_wanted(device),
            Event::Notice(text) => self.say(text, true),
        }
    }

    /// A device that a viewer waits for may have come back.
    fn look_for_lost(&mut self) {
        let Ok(net) = &self.net else {
            return;
        };
        let nearby: Vec<_> = net.nearby().iter().map(|near| near.id).collect();
        for id in self.viewers.waiting_for(&nearby) {
            self.viewers.connect(id, net);
        }
    }

    pub(super) fn sessions_changed(&mut self) {
        let names: Vec<String> = self
            .sessions
            .iter()
            .filter(|session| session.role == Role::Host)
            .map(|session| session.name.clone())
            .collect();
        let text = crate::words::controlled_by(&names);
        if let Some(tray) = &self.tray {
            tray.set_controlled_by(text.as_str().into());
        }
        let shown = self.hosting.controlled(&text);
        self.check(shown);
        self.stay_awake();
        self.show_sessions();
        self.show_trouble();
        // One that is connected needs no waking.
        self.show_devices();
    }

    /// The PC doesn't fall asleep in the middle of something.
    pub(super) fn stay_awake(&mut self) {
        let sends = self
            .transfers
            .iter()
            .any(|transfer| transfer.state == TransferState::Running);
        let works = sends || !self.sessions.is_empty();
        #[cfg(windows)]
        {
            let looks = self
                .sessions
                .iter()
                .any(|session| session.role == Role::Viewer);
            crate::sys::awake::Awake::when(looks, works).wish();
        }
        // Capturing keeps the screen on, and Hyprland itself never sleeps.
        #[cfg(target_os = "linux")]
        self.lid.ignore(works && self.prefs.lid_closed);
    }

    /// Ends every session in which this PC is controlled.
    pub(super) fn stop_hosting() {
        post(|app| {
            if let Ok(net) = &app.net {
                net.stop_all();
            }
        });
    }
}
