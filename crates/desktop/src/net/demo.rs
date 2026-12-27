//! A pretend network with a few devices, so that every window can be seen
//! and tried with one PC. What is changed here is kept until it closes.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use farhand_core::{
    ApprovalId, Direction, Error, Event, Events, Files, NearbyDevice, NodeConfig, PairedDevice,
    PairingOffer, Rates, Result, Role, SessionId, SessionStatus, Settings, TransferId,
    TransferState, TransferStatus, ViewerEvents,
};
use farhand_proto::{DeviceId, EndReason, MacAddress, Platform, Rights, WakeTarget};

use super::demo_viewer::DemoViewer;
use crate::words::now;

struct State {
    settings: Settings,
    devices: Vec<PairedDevice>,
    nearby: Vec<NearbyDevice>,
    sessions: Vec<SessionStatus>,
    cancelled: Vec<TransferId>,
}

#[derive(Clone)]
pub struct Demo {
    state: Arc<Mutex<State>>,
    pub(super) events: Arc<dyn Events>,
    next: Arc<AtomicU64>,
}

fn device(n: u8, name: &str, platform: Platform, rights: Rights, ago: Option<u64>) -> PairedDevice {
    PairedDevice {
        id: DeviceId([n; 32]),
        name: name.into(),
        platform,
        rights,
        addresses: vec![],
        last_seen: ago.map(|ago| now().saturating_sub(ago)),
        relays: vec![],
        wake: match platform {
            Platform::Windows | Platform::Linux => vec![WakeTarget {
                mac: MacAddress([2, 0, 0, 0, 0, n]),
                broadcast: vec![[192, 168, 1, 255].into()],
            }],
            Platform::Android => vec![],
        },
        rates: Rates::default(),
    }
}

impl Demo {
    pub fn start(config: NodeConfig) -> Self {
        let asks = Rights {
            unattended: false,
            ..Rights::ALL
        };
        let state = State {
            settings: config.first_settings,
            devices: vec![
                device(1, "Phone", Platform::Android, Rights::ALL, Some(240)),
                device(2, "Desk", Platform::Windows, Rights::ALL, Some(8000)),
                device(3, "Laptop", Platform::Linux, asks, Some(200_000)),
            ],
            nearby: vec![
                NearbyDevice {
                    id: DeviceId([1; 32]),
                    name: "Phone".into(),
                    paired: true,
                },
                NearbyDevice {
                    id: DeviceId([2; 32]),
                    name: "Desk".into(),
                    paired: true,
                },
                NearbyDevice {
                    id: DeviceId([4; 32]),
                    name: "Tablet".into(),
                    paired: false,
                },
            ],
            sessions: vec![],
            cancelled: vec![],
        };
        let demo = Self {
            state: Arc::new(Mutex::new(state)),
            events: config.events,
            next: Arc::new(AtomicU64::new(1)),
        };
        demo.script();
        demo
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn number(&self) -> u64 {
        self.next.fetch_add(1, Ordering::Relaxed)
    }

    /// What the other side does by itself, asked for by name in
    /// `FARHAND_DEMO`: `approval`, `controlled`, `transfers`.
    fn script(&self) {
        let wants = std::env::var("FARHAND_DEMO").unwrap_or_default();
        let demo = self.clone();
        thread::spawn(move || {
            thread::sleep(Duration::from_millis(800));
            if wants.contains("approval") {
                demo.events.event(Event::Approval {
                    id: ApprovalId(1),
                    device: DeviceId([3; 32]),
                    name: "Laptop".into(),
                });
            }
            if wants.contains("controlled") {
                demo.host(DeviceId([1; 32]), "Phone");
            }
            if wants.contains("transfers") {
                let receive = Direction::Receiving;
                demo.clone()
                    .transfer(DeviceId([1; 32]), "IMG_2041.jpg", 4_100_000, receive, 0);
                demo.clone().transfer(
                    DeviceId([2; 32]),
                    "backup.tar.zst",
                    7_300_000_000,
                    receive,
                    60,
                );
            }
        });
    }

    fn host(&self, device: DeviceId, name: &str) {
        let status = SessionStatus {
            id: SessionId(self.number()),
            device,
            name: name.into(),
            role: Role::Host,
            since: now(),
        };
        self.state().sessions.push(status.clone());
        self.events.event(Event::SessionStarted(status));
    }

    pub(super) fn transfer(
        self,
        device: DeviceId,
        name: &str,
        size: u64,
        direction: Direction,
        seconds: u64,
    ) {
        let name = name.to_owned();
        let id = TransferId(self.number());
        thread::spawn(move || {
            let steps = seconds * 5;
            for step in 0..=steps {
                let cancelled = self.state().cancelled.contains(&id);
                let state = if cancelled {
                    TransferState::Failed("Cancelled".into())
                } else if step == steps {
                    TransferState::Done(
                        (direction == Direction::Receiving)
                            .then(|| PathBuf::from("/tmp").join(&name)),
                    )
                } else {
                    TransferState::Running
                };
                self.events.event(Event::Transfer(TransferStatus {
                    id,
                    device,
                    direction,
                    name: name.clone(),
                    size,
                    done: size * step.min(steps) / steps.max(1),
                    state,
                }));
                if cancelled {
                    return;
                }
                thread::sleep(Duration::from_millis(200));
            }
        });
    }

    fn change<T>(&self, change: impl FnOnce(&mut State) -> T) -> T {
        let result = change(&mut self.state());
        self.events.event(Event::DevicesChanged);
        result
    }

    pub fn id(&self) -> DeviceId {
        DeviceId([0xA7; 32])
    }

    pub fn settings(&self) -> Settings {
        self.state().settings.clone()
    }

    pub fn set_settings(&self, settings: Settings) -> Result<bool> {
        let restart = self.settings().port != settings.port;
        self.state().settings = settings;
        Ok(restart)
    }

    pub fn open_pairing(&self) -> Result<PairingOffer> {
        Ok(PairingOffer {
            link: format!("farhand://pair/{}?secret=demo", self.id()),
            code: "48213907".into(),
            seconds: self.settings().pairing_seconds,
        })
    }

    pub fn close_pairing(&self) {
        self.events.event(Event::PairingClosed);
    }

    pub fn pair_with_link(&self, _link: &str) -> Result<()> {
        self.events.event(Event::PairingFailed(
            "That link has run out. Show a new one on the other device.".into(),
        ));
        Ok(())
    }

    pub fn pair_with_code(&self, id: DeviceId, _code: &str) -> Result<()> {
        let device = device(id.0[0], "Tablet", Platform::Android, Rights::ALL, Some(0));
        self.state().nearby.retain(|near| near.id != id);
        self.change(|state| state.devices.push(device.clone()));
        self.events.event(Event::NearbyChanged);
        self.events.event(Event::Paired(device));
        Ok(())
    }

    pub fn nearby(&self) -> Vec<NearbyDevice> {
        self.state().nearby.clone()
    }

    pub fn devices(&self) -> Vec<PairedDevice> {
        self.state().devices.clone()
    }

    fn one(&self, id: DeviceId, change: impl FnOnce(&mut PairedDevice)) -> Result<()> {
        self.change(|state| {
            let device = state.devices.iter_mut().find(|device| device.id == id);
            device
                .map(change)
                .ok_or_else(|| Error::Network("this device isn't paired".into()))
        })
    }

    pub fn set_rights(&self, id: DeviceId, rights: Rights) -> Result<()> {
        self.one(id, |device| device.rights = rights)
    }

    #[cfg(windows)]
    pub fn may_give(&self) -> Result<()> {
        Ok(())
    }

    pub fn rename(&self, id: DeviceId, name: &str) -> Result<()> {
        self.one(id, |device| device.name = name.into())
    }

    pub fn unpair(&self, id: DeviceId) -> Result<()> {
        self.change(|state| state.devices.retain(|device| device.id != id));
        Ok(())
    }

    pub fn wake(&self, _: DeviceId) -> Result<()> {
        Ok(())
    }

    pub fn answer(&self, id: ApprovalId, yes: bool) {
        self.events.event(Event::ApprovalOver(id));
        if yes {
            self.host(DeviceId([3; 32]), "Laptop");
        }
    }

    pub fn connect(&self, id: DeviceId, events: Arc<dyn ViewerEvents>) -> Result<DemoViewer> {
        let device = self
            .devices()
            .into_iter()
            .find(|device| device.id == id)
            .ok_or_else(|| Error::Network("this device isn't paired".into()))?;
        let session = SessionId(self.number());
        let status = SessionStatus {
            id: session,
            device: id,
            name: device.name.clone(),
            role: Role::Viewer,
            since: now(),
        };
        self.state().sessions.push(status.clone());
        self.events.event(Event::SessionStarted(status));
        Ok(DemoViewer::start(self.clone(), session, &device, events))
    }

    pub fn sessions(&self) -> Vec<SessionStatus> {
        self.state().sessions.clone()
    }

    pub fn end(&self, id: SessionId) {
        let before = self.sessions().len();
        self.state().sessions.retain(|session| session.id != id);
        if self.sessions().len() != before {
            self.events.event(Event::SessionEnded {
                id,
                reason: EndReason::Closed,
            });
        }
    }

    pub fn stop_all(&self) {
        for session in self.sessions() {
            if session.role == Role::Host {
                self.end(session.id);
            }
        }
    }

    pub fn send(&self, device: DeviceId, files: Files) -> Result<Vec<TransferId>> {
        for (name, size) in files.list() {
            self.clone()
                .transfer(device, name, size, Direction::Sending, 5);
        }
        Ok(vec![])
    }

    /// The pretend network never breaks off.
    pub fn send_again(&self, id: TransferId) -> Result<TransferId> {
        Ok(id)
    }

    pub fn cancel_transfer(&self, id: TransferId) {
        self.state().cancelled.push(id);
    }
}
