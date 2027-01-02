//! Devices on the home network, found by mDNS. Nothing a device says about
//! itself here is proven: a name is only shown, and an address is only tried,
//! where the other end then has to prove its key.

use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use farhand_proto::DeviceId;
use mdns_sd::{IfKind, ResolvedService, ServiceDaemon, ServiceEvent, ServiceInfo};
use tokio::sync::watch;

use crate::events::EventSender;
use crate::util::{clean_name, lock};
use crate::{Event, addresses};

const SERVICE: &str = "_farhand._udp.local.";
/// Anyone on the network can make up devices.
const MOST: usize = 64;

pub(crate) struct Nearby {
    id: DeviceId,
    port: u16,
    daemon: Option<ServiceDaemon>,
    found: Arc<Found>,
}

/// What was found, for the thread of the mDNS library and everyone else.
struct Found {
    devices: Mutex<HashMap<DeviceId, Seen>>,
    changed: watch::Sender<()>,
    events: EventSender,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Seen {
    name: String,
    /// What mDNS calls it, to know which one left.
    service: String,
    addresses: Vec<SocketAddr>,
}

impl Nearby {
    /// Looks around from now on. Without mDNS everything else still works,
    /// so a failure is only reported.
    pub(crate) fn start(id: DeviceId, port: u16, events: EventSender) -> Self {
        let found = Arc::new(Found::new(events));
        let daemon = match browse(id, &found) {
            Ok(daemon) => Some(daemon),
            Err(error) => {
                found.events.notice(format!(
                    "Can't look for devices on the home network ({error}). A device can still \
                     be paired with its QR code."
                ));
                None
            }
        };
        Self {
            id,
            port,
            daemon,
            found,
        }
    }

    /// Neither looks around nor ever tells the network anything.
    pub(crate) fn silent(id: DeviceId, port: u16, events: EventSender) -> Self {
        Self {
            id,
            port,
            daemon: None,
            found: Arc::new(Found::new(events)),
        }
    }

    /// Tells the network that this device is here, or stops telling it.
    pub(crate) fn announce(&self, name: Option<&str>) {
        let Some(daemon) = &self.daemon else { return };
        let result = match name {
            Some(name) => self
                .service(name)
                .and_then(|service| daemon.register(service)),
            None => daemon
                .unregister(&format!("{}.{SERVICE}", instance(self.id)))
                .map(drop),
        };
        if let Err(error) = result {
            self.found.events.notice(format!(
                "Other devices on the home network may not see this one ({error})."
            ));
        }
    }

    fn service(&self, name: &str) -> mdns_sd::Result<ServiceInfo> {
        let instance = instance(self.id);
        let host = format!("farhand-{instance}.local.");
        let id = self.id.to_string();
        // A DNS text can hold 255 bytes, and letters take up to four.
        let name = &name[..name.floor_char_boundary(200)];
        let texts = [("id", id.as_str()), ("name", name)];
        let service = ServiceInfo::new(SERVICE, &instance, &host, "", self.port, &texts[..])?;
        Ok(service.enable_addr_auto())
    }

    pub(crate) fn devices(&self) -> Vec<(DeviceId, String)> {
        lock(&self.found.devices)
            .iter()
            .map(|(id, seen)| (*id, seen.name.clone()))
            .collect()
    }

    pub(crate) fn addresses(&self, id: DeviceId) -> Vec<SocketAddr> {
        lock(&self.found.devices)
            .get(&id)
            .map_or_else(Vec::new, |seen| seen.addresses.clone())
    }

    /// The same, but waits a moment for a device that hasn't shown up yet.
    pub(crate) async fn wait_for(&self, id: DeviceId, time: Duration) -> Vec<SocketAddr> {
        if self.daemon.is_none() {
            return self.addresses(id);
        }
        let mut changed = self.found.changed.subscribe();
        let found = async {
            loop {
                let addresses = self.addresses(id);
                if !addresses.is_empty() || changed.changed().await.is_err() {
                    return addresses;
                }
            }
        };
        tokio::time::timeout(time, found).await.unwrap_or_default()
    }

    /// Says goodbye, so that other devices don't show this one any longer.
    pub(crate) fn stop(&self) {
        if let Some(daemon) = &self.daemon
            && let Ok(done) = daemon.shutdown()
        {
            let _ = done.recv_timeout(Duration::from_millis(500));
        }
    }

    /// Whether the network hears anything of this.
    #[cfg(test)]
    pub(crate) fn is_heard(&self) -> bool {
        self.daemon.is_some()
    }

    /// Makes a device appear, where a test has no network to find it on.
    #[cfg(test)]
    pub(crate) fn insert(&self, id: DeviceId, name: &str, addresses: Vec<SocketAddr>) {
        self.found.add(
            id,
            Seen {
                name: name.into(),
                service: String::new(),
                addresses,
            },
        );
    }
}

/// Short enough for a DNS name, and still nobody else's.
fn instance(id: DeviceId) -> String {
    id.to_string()[..32].to_owned()
}

fn browse(own: DeviceId, found: &Arc<Found>) -> mdns_sd::Result<ServiceDaemon> {
    let daemon = ServiceDaemon::new()?;
    daemon.disable_interface(vec![IfKind::LoopbackV4, IfKind::LoopbackV6])?;
    let events = daemon.browse(SERVICE)?;
    let found = Arc::clone(found);
    // It ends when the daemon does, which closes the channel.
    tokio::spawn(async move {
        while let Ok(event) = events.recv_async().await {
            #[expect(
                clippy::wildcard_enum_match_arm,
                reason = "the library may add more, and only these two matter"
            )]
            match event {
                ServiceEvent::ServiceResolved(service) => {
                    if let Some((id, seen)) = parse(&service).filter(|(id, _)| *id != own) {
                        found.add(id, seen);
                    }
                }
                ServiceEvent::ServiceRemoved(_, service) => found.remove(&service),
                _ => {}
            }
        }
    });
    Ok(daemon)
}

fn parse(service: &ResolvedService) -> Option<(DeviceId, Seen)> {
    let id: DeviceId = service.get_property_val_str("id")?.parse().ok()?;
    let name = clean_name(service.get_property_val_str("name").unwrap_or_default());
    let addresses: Vec<IpAddr> = service
        .get_addresses()
        .iter()
        .map(mdns_sd::ScopedIp::to_ip_addr)
        .collect();
    let seen = Seen {
        name,
        service: service.get_fullname().to_owned(),
        addresses: addresses::best(
            addresses
                .into_iter()
                .map(|ip| SocketAddr::new(ip, service.get_port())),
        ),
    };
    Some((id, seen))
}

impl Found {
    fn new(events: EventSender) -> Self {
        Self {
            devices: Mutex::new(HashMap::new()),
            changed: watch::Sender::new(()),
            events,
        }
    }

    fn add(&self, id: DeviceId, seen: Seen) {
        self.change(|devices| {
            if devices.len() >= MOST && !devices.contains_key(&id) {
                return false;
            }
            devices
                .insert(id, seen.clone())
                .is_none_or(|old| old != seen)
        });
    }

    fn remove(&self, service: &str) {
        self.change(|devices| {
            let before = devices.len();
            devices.retain(|_, seen| seen.service != service);
            devices.len() != before
        });
    }

    fn change(&self, change: impl FnOnce(&mut HashMap<DeviceId, Seen>) -> bool) {
        let changed = change(&mut lock(&self.devices));
        if changed {
            self.changed.send_replace(());
            self.events.send(Event::NearbyChanged);
        }
    }
}

#[cfg(test)]
#[path = "nearby_tests.rs"]
mod tests;
