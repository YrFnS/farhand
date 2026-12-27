use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use farhand_platform::HostBackend;
use farhand_proto::{ClipboardContent, DeviceId, EndReason, Platform, Rights};

use crate::api::{
    ApprovalId, Event, Events, NearbyDevice, PairedDevice, PairingOffer, Role, SessionId,
    SessionStatus, TransferId, ViewerEvents,
};
use crate::files::Files;
use crate::folders::Browser;
use crate::pairing::exchange::By;
use crate::pairing::link::PairingLink;
use crate::running::Running;
use crate::session::{self, viewer};
use crate::shared::Shared;
use crate::viewer::Viewer;
use crate::{Error, Result, Settings, copy, endpoint, guard, pairing, relays, transfers, wake};

pub struct NodeConfig {
    /// Holds the private key, the paired devices and the settings. Only this
    /// person's account may read it.
    pub data_dir: PathBuf,
    pub platform: Platform,
    pub app_version: String,
    /// Used where the settings file doesn't exist yet.
    pub first_settings: Settings,
    pub backend: Arc<dyn HostBackend>,
    pub events: Arc<dyn Events>,
}

/// This device on the network. Dropping it ends every session.
pub struct Node {
    shared: Arc<Shared>,
    /// Ends everything when it is dropped.
    _running: Running,
}

impl Node {
    pub fn start(config: NodeConfig) -> Result<Self> {
        Self::start_adjusted(config, |builder| builder)
    }

    pub(crate) fn start_adjusted(config: NodeConfig, adjust: endpoint::Adjust) -> Result<Self> {
        let running = Running::start(config, adjust)?;
        Ok(Self {
            shared: Arc::clone(&running.shared),
            _running: running,
        })
    }

    pub fn id(&self) -> DeviceId {
        self.shared.id
    }

    pub fn settings(&self) -> Settings {
        self.shared.store.settings()
    }

    /// Saves them and applies what can be applied while running. Returns
    /// whether the rest waits for a restart.
    pub fn set_settings(&self, settings: Settings) -> Result<bool> {
        let old = self.settings().new_device_rights;
        if guard::gives(old, settings.new_device_rights) {
            self.may_give()?;
        }
        let before = self.shared.store.set_settings(settings)?;
        let now = self.settings();
        let announced =
            |settings: &Settings| settings.discoverable.then(|| settings.device_name.clone());
        if announced(&before) != announced(&now) {
            self.shared.nearby.announce(announced(&now).as_deref());
        }
        let follows = relays::can_follow(&self.shared.relay.borrow(), &now);
        if follows {
            // Open sessions tell the other devices, too.
            self.shared.relay.send_if_modified(|relay| {
                let changed = *relay != now.relay;
                *relay = now.relay;
                changed
            });
        }
        if !now.sync_clipboard {
            // What is on its way stops, as for a newer copy.
            for session in self.shared.sessions.all() {
                session.copy.send_replace(None);
            }
        }
        Ok(self.shared.port != now.port || !follows)
    }

    /// The system says that the network is another one now. Only Android has
    /// to call this: elsewhere farhand notices by itself. It does no harm
    /// when nothing changed.
    pub fn network_changed(&self) {
        let shared = Arc::clone(&self.shared);
        self.shared.spawn(async move {
            shared.endpoint.network_change().await;
            shared.knocks.again();
        });
    }

    /// For what gives a device more than it had. It is an error while one may
    /// be pressing the button itself.
    pub fn may_give(&self) -> Result<()> {
        self.shared.guard.may_give(&self.shared.sessions)
    }

    /// Opens pairing, in place of an offer that is still open. Not while
    /// another device sees this screen: it would see the code too.
    pub fn open_pairing(&self) -> Result<PairingOffer> {
        self.open_pairing_for(self.settings().pairing_seconds)
    }

    /// A test has no patience for the shortest time a person may set.
    pub(crate) fn open_pairing_for(&self, seconds: u32) -> Result<PairingOffer> {
        self.may_give()?;
        let time = Duration::from_secs(seconds.into());
        let (number, passwords) = self.shared.offers.open(time)?;
        // After it is open, so that a device which is let in right now either
        // closes it or is seen here.
        if guard::eyes(&self.shared.sessions) {
            self.shared.offers.close();
            return Err(Error::Watched);
        }
        // The free relays are found by the device's key.
        let relay = endpoint::own_relays(&self.shared.relay.borrow())?
            .into_iter()
            .next();
        let link = PairingLink {
            id: self.shared.id,
            secret: passwords.secret,
            addresses: endpoint::own_addresses(&self.shared.endpoint),
            relay,
        };
        let shared = Arc::clone(&self.shared);
        self.shared.spawn(async move {
            tokio::select! {
                () = shared.stop.cancelled() => {}
                () = tokio::time::sleep(time) => {
                    if shared.offers.close_number(number) {
                        shared.events.send(Event::PairingClosed);
                    }
                }
            }
        });
        Ok(PairingOffer {
            link: link.format(),
            code: passwords.code,
            seconds,
        })
    }

    pub fn close_pairing(&self) {
        self.shared.offers.close();
    }

    /// Pairs with the device whose QR code said `link`.
    pub fn pair_with_link(&self, link: &str) -> Result<()> {
        self.may_give()?;
        let link = PairingLink::parse(link)?;
        if link.id == self.shared.id {
            return Err(Error::BadLink);
        }
        let address = endpoint::address_in(&link, &self.shared.relay.borrow())?;
        let shared = Arc::clone(&self.shared);
        self.shared.spawn(async move {
            pairing::join(&shared, address, By::Link, link.secret.to_vec()).await;
        });
        Ok(())
    }

    /// Pairs with a nearby device by the short code on its screen.
    pub fn pair_with_code(&self, device: DeviceId, code: &str) -> Result<()> {
        self.may_give()?;
        let code = digits(code).ok_or_else(|| {
            Error::BadSetting(String::from("the code is the 8 digits on the other device"))
        })?;
        let found = self.shared.nearby.addresses(device);
        let address = endpoint::address(device, found, &self.shared.relay.borrow(), &[])
            .ok()
            .filter(|address| device != self.shared.id && !address.is_empty())
            .ok_or_else(|| {
                Error::Network(String::from(
                    "the other device isn't on this home network any more",
                ))
            })?;
        let shared = Arc::clone(&self.shared);
        self.shared.spawn(async move {
            pairing::join(&shared, address, By::Code, code.into_bytes()).await;
        });
        Ok(())
    }

    pub fn nearby(&self) -> Vec<NearbyDevice> {
        let mut devices: Vec<NearbyDevice> = self
            .shared
            .nearby
            .devices()
            .into_iter()
            .map(|(id, name)| NearbyDevice {
                id,
                name,
                paired: self.shared.store.device(id).is_some(),
            })
            .collect();
        devices.sort_by(|a, b| (&a.name, a.id).cmp(&(&b.name, b.id)));
        devices
    }

    pub fn devices(&self) -> Vec<PairedDevice> {
        self.shared.store.devices()
    }

    /// Applies to open sessions at once. While another device controls this
    /// one it can only take rights away.
    pub fn set_rights(&self, device: DeviceId, rights: Rights) -> Result<()> {
        if guard::gives(self.shared.store.rights(device), rights) {
            self.may_give()?;
        }
        for session in self.sessions_with(device) {
            self.shared.guard.hands_go(&session);
        }
        // An error can still have taken something away.
        let saved = self.shared.store.set_rights(device, rights);
        for session in self.sessions_with(device) {
            session.follow_store(&self.shared.store);
        }
        session::close_pairing_from(&self.shared, Role::Host);
        self.shared.events.send(Event::DevicesChanged);
        saved
    }

    pub fn rename(&self, device: DeviceId, name: &str) -> Result<()> {
        self.shared.store.rename(device, name)?;
        self.shared.events.send(Event::DevicesChanged);
        Ok(())
    }

    /// Forgets the device and ends its sessions. It has to pair again. When
    /// that can't be saved it counts until farhand ends, and the error says so.
    pub fn unpair(&self, device: DeviceId) -> Result<()> {
        let saved = self.shared.store.unpair(device);
        if matches!(saved, Err(Error::Storage { .. })) {
            self.shared.events.notice(
                "The device is out, but that couldn't be saved. Make room on the disk before \
                 farhand starts again, or it will be back.",
            );
        }
        for session in self.sessions_with(device) {
            self.shared.guard.hands_go(&session);
            session.rights.send_replace(Rights::NONE);
            session.end(EndReason::Unpaired);
        }
        self.shared.events.send(Event::DevicesChanged);
        self.shared.events.send(Event::NearbyChanged);
        saved
    }

    fn sessions_with(&self, device: DeviceId) -> impl Iterator<Item = Arc<session::Session>> {
        let all = self.shared.sessions.all().into_iter();
        all.filter(move |session| session.device == device)
    }

    /// Says yes or no to `Event::Approval`. A yes that another device may
    /// have pressed from afar is a no.
    pub fn answer(&self, id: ApprovalId, yes: bool) {
        let pressed_here = !yes || self.may_give().is_ok();
        if self.shared.approvals.answer(id, yes && pressed_here) && !pressed_here {
            self.shared.events.notice(
                "The device was not let in, because another one controls this one. Stop that \
                 session, then connect again.",
            );
        }
    }

    /// Wakes a sleeping PC on this home network, if it said how. Nobody
    /// answers: whether it worked shows when it can be reached.
    pub fn wake(&self, device: DeviceId) -> Result<()> {
        let device = self.shared.store.device(device).ok_or(Error::NotPaired)?;
        wake::wake(&device, wake::PORT)
    }

    /// Looks at another device. The session says how it went through
    /// `events`: `welcome`, or `ended`.
    pub fn connect(&self, device: DeviceId, events: Arc<dyn ViewerEvents>) -> Result<Viewer> {
        if self.shared.store.device(device).is_none() {
            return Err(Error::NotPaired);
        }
        let handle = viewer::start(&self.shared, device, events)?;
        Ok(Viewer { handle })
    }

    pub fn sessions(&self) -> Vec<SessionStatus> {
        self.shared
            .sessions
            .all()
            .iter()
            .filter(|session| session.is_open())
            .map(|session| session::status(&self.shared, session))
            .collect()
    }

    pub fn end(&self, session: SessionId) {
        for open in self.shared.sessions.all() {
            if open.id == session {
                open.end(match open.role {
                    Role::Host => EndReason::Stopped,
                    Role::Viewer => EndReason::Closed,
                });
            }
        }
    }

    /// The stop key: ends every session in which this device is controlled.
    pub fn stop_all(&self) {
        for session in self.shared.sessions.all() {
            if session.role == Role::Host {
                session.end(EndReason::Stopped);
            }
        }
    }

    /// Sends files, and folders with all that is in them. It opens a
    /// connection when there is none, and works in either direction of one
    /// that is open. Reads the disk first; an app that can't wait for that
    /// uses [`Files::find`] elsewhere and then [`Self::send`].
    pub fn send_files(&self, device: DeviceId, paths: Vec<PathBuf>) -> Result<Vec<TransferId>> {
        if self.shared.store.device(device).is_none() {
            return Err(Error::NotPaired);
        }
        self.send(device, Files::find(&paths)?)
    }

    pub fn send(&self, device: DeviceId, files: Files) -> Result<Vec<TransferId>> {
        transfers::send(&self.shared, device, files)
    }

    /// Sends a file again whose transfer failed. This one is a new transfer.
    pub fn send_again(&self, transfer: TransferId) -> Result<TransferId> {
        transfers::again(&self.shared, transfer)
    }

    /// Puts a copy on the other device's clipboard, also where the two don't
    /// share copies by themselves. It opens a connection when there is none,
    /// and waits until the copy is there: not for a thread that draws.
    pub fn send_clipboard(&self, device: DeviceId, content: &ClipboardContent) -> Result<()> {
        let sending = copy::send(&self.shared, device, content);
        self.shared.runtime.block_on(sending)
    }

    /// Looks through the files of another device, if it allows that.
    pub fn browse(&self, device: DeviceId) -> Result<Browser> {
        if self.shared.store.device(device).is_none() {
            return Err(Error::NotPaired);
        }
        Ok(Browser::new(&self.shared, device))
    }

    pub fn cancel_transfer(&self, transfer: TransferId) {
        self.shared.transfers.cancel(transfer);
    }

    #[cfg(test)]
    pub(crate) fn shared(&self) -> &Arc<Shared> {
        &self.shared
    }
}

/// Eight digits, however they are grouped, also from an Arabic or Persian
/// keyboard.
fn digits(code: &str) -> Option<String> {
    let digits: String = code
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-')
        .map(|c| match c {
            '\u{660}'..='\u{669}' => char::from_digit(u32::from(c) - 0x660, 10),
            '\u{6F0}'..='\u{6F9}' => char::from_digit(u32::from(c) - 0x6F0, 10),
            c => c.is_ascii_digit().then_some(c),
        })
        .collect::<Option<_>>()?;
    (digits.len() == 8).then_some(digits)
}
