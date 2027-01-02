use std::sync::Arc;

use farhand_proto::{DeviceId, DeviceInfo, Platform};

use crate::kind::Kind;
use crate::running::Running;
use crate::shared::Shared;
use crate::{Event, NodeConfig, PairedDevice, Result, SessionStatus, endpoint, session};

/// A farhand that belongs to a PC and not to a person, for the screens where
/// no person's farhand runs: the sign-in, the lock screen and administrator
/// prompts.
///
/// It can only be looked at and controlled. It pairs with nobody, calls no
/// device, isn't announced on the home network, asks nobody for a yes, and
/// has no part in clipboards, files or folders. Only devices on its own list
/// come in. What else a viewer may ask for, such as sound, a dark screen or a
/// restart, is there only if the backend has it.
///
/// With a relay in its settings it waits there too, as every farhand does.
///
/// Dropping it ends every session.
pub struct Door {
    shared: Arc<Shared>,
    /// Ends everything when it is dropped.
    _running: Running,
}

impl Door {
    /// The folder is the door's own. It holds its key and its list, and who
    /// installs the door lets only its account and administrators at it. The
    /// port in the first settings is another one than that of the person's
    /// farhand, or the two take it from each other. They count only where the
    /// folder has no settings yet.
    pub fn start(config: NodeConfig) -> Result<Self> {
        let running = Running::start(config, Kind::Door, |builder| builder)?;
        Ok(Self {
            shared: Arc::clone(&running.shared),
            _running: running,
        })
    }

    pub fn id(&self) -> DeviceId {
        self.shared.id
    }

    /// Where it listens: another port than the settings name when that one
    /// was taken. As it isn't announced, viewers have to be told.
    pub fn port(&self) -> u16 {
        endpoint::port(&self.shared.endpoint).unwrap_or(self.shared.port)
    }

    pub fn allowed(&self) -> Vec<PairedDevice> {
        self.shared.store.devices()
    }

    /// Puts a device on the list. Whoever calls this has made sure that an
    /// administrator wants it.
    ///
    /// Not while a device controls this PC through the door, and for a moment
    /// after: it may be the one who asks. A device that controls it through
    /// the person's farhand isn't seen here, so the caller looks for that.
    pub fn allow(&self, device: DeviceId, name: &str, platform: Platform) -> Result<()> {
        self.shared.guard.may_give(&self.shared.sessions)?;
        let info = DeviceInfo {
            name: name.into(),
            platform,
            app_version: String::new(),
        };
        self.shared.store.pair(device, &info)?;
        for session in self.shared.sessions.with(device) {
            session.follow_store(&self.shared.store);
        }
        self.shared.events.send(Event::DevicesChanged);
        Ok(())
    }

    /// Takes a device off the list and ends its sessions. This always works.
    /// When it can't be saved that is an error, and it counts until the door
    /// ends. Another try saves it.
    pub fn disallow(&self, device: DeviceId) -> Result<()> {
        session::shut_out(&self.shared, device)
    }

    pub fn sessions(&self) -> Vec<SessionStatus> {
        session::open_ones(&self.shared)
    }

    /// The stop key.
    pub fn stop_all(&self) {
        session::stop_hosted(&self.shared);
    }

    #[cfg(test)]
    pub(crate) fn shared(&self) -> &Arc<Shared> {
        &self.shared
    }
}
