//! A connection between two paired devices, from either end.

pub(crate) mod approval;
mod asks;
pub(crate) mod calls;
pub(crate) mod dial;
pub(crate) mod errand;
pub(crate) mod handle;
pub(crate) mod heard;
pub(crate) mod host;
pub(crate) mod streams;
pub(crate) mod viewer;
pub(crate) mod worker;

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use farhand_proto::{DeviceId, EndReason, Rights};
use iroh::endpoint::Connection;
use tokio::sync::watch;
use tokio_util::sync::CancellationToken;

use crate::shared::Shared;
use crate::store::Store;
use crate::sync::Parcel;
use crate::util::{lock, unix_seconds};
use crate::wire::{Close, end_reason};
use crate::{Error, Event, Result, Role, SessionId, SessionStatus, endpoint, guard};

/// Sessions of one device, and of all, in which this device is controlled. A
/// device that lost its connection may come back before the old one is
/// noticed to be gone, and send files next to it.
const MOST_OF_ONE: usize = 4;
const MOST: usize = 16;

/// How long to try to tell the other side something before hanging up.
pub(crate) const FAREWELL: Duration = Duration::from_millis(300);

pub(crate) struct Session {
    pub id: SessionId,
    pub device: DeviceId,
    pub role: Role,
    pub conn: Connection,
    pub since: u64,
    /// What the other device may do here, at this moment. Whichever end
    /// called, each device guards itself.
    pub rights: watch::Sender<Rights>,
    /// What this device may do there, as far as a host has said.
    pub theirs: watch::Sender<Option<Rights>>,
    /// The newest copy made here, on its way to the other device.
    pub copy: watch::Sender<Option<Arc<Parcel>>>,
    /// Counts the copies that began to arrive, so that a large one that was
    /// overtaken doesn't replace a newer one.
    pub copies: AtomicU64,
    /// Whoever is here was told that the other device looks through the
    /// files.
    pub browsed: AtomicBool,
    /// Files on their way, in both directions.
    pub files: watch::Sender<usize>,
    pub stop: CancellationToken,
    reason: OnceLock<EndReason>,
    /// Both sides have agreed to it.
    open: OnceLock<()>,
}

impl Session {
    /// Takes over what the list of devices says now. It is read while nobody
    /// else can set the rights here, so an older answer never lands on top of
    /// a newer one.
    pub(crate) fn follow_store(&self, store: &Store) {
        follow(&self.rights, || store.rights(self.device));
    }

    /// Ends it now. The first reason given counts.
    pub(crate) fn end(&self, reason: EndReason) {
        let _ = self.reason.set(reason);
        self.stop.cancel();
    }

    /// Resolves when this side ends the session or the connection is gone.
    pub(crate) async fn over(&self) -> EndReason {
        tokio::select! {
            biased;
            () = self.stop.cancelled() => self.reason(),
            error = self.conn.closed() => end_reason(&error),
        }
    }

    pub(crate) fn reason(&self) -> EndReason {
        self.reason.get().copied().unwrap_or(EndReason::Closed)
    }

    pub(crate) fn is_open(&self) -> bool {
        self.was_open() && !self.stop.is_cancelled()
    }

    /// Also while it ends.
    pub(crate) fn was_open(&self) -> bool {
        self.open.get().is_some()
    }
}

fn follow(rights: &watch::Sender<Rights>, now: impl FnOnce() -> Rights) {
    rights.send_modify(|rights| *rights = now());
}

#[derive(Default)]
pub(crate) struct Sessions {
    list: Mutex<Vec<Arc<Session>>>,
    count: AtomicU64,
}

impl Sessions {
    pub(crate) fn next_id(&self) -> SessionId {
        SessionId(self.count.fetch_add(1, Ordering::Relaxed) + 1)
    }

    /// `None` when there are too many already.
    pub(crate) fn add(
        &self,
        id: SessionId,
        role: Role,
        device: DeviceId,
        conn: Connection,
        rights: Rights,
        stop: CancellationToken,
    ) -> Option<Arc<Session>> {
        let mut list = lock(&self.list);
        if role == Role::Host {
            let hosted = || list.iter().filter(|session| session.role == Role::Host);
            let of_one = hosted().filter(|session| session.device == device);
            if of_one.count() >= MOST_OF_ONE || hosted().count() >= MOST {
                return None;
            }
        }
        let session = Arc::new(Session {
            id,
            device,
            role,
            conn,
            since: unix_seconds(),
            rights: watch::Sender::new(rights),
            theirs: watch::Sender::new(None),
            copy: watch::Sender::new(None),
            copies: AtomicU64::new(0),
            browsed: AtomicBool::new(false),
            files: watch::Sender::new(0),
            stop,
            reason: OnceLock::new(),
            open: OnceLock::new(),
        });
        list.push(Arc::clone(&session));
        Some(session)
    }

    pub(crate) fn remove(&self, id: SessionId) {
        lock(&self.list).retain(|session| session.id != id);
    }

    pub(crate) fn all(&self) -> Vec<Arc<Session>> {
        lock(&self.list).clone()
    }

    pub(crate) fn with(&self, device: DeviceId) -> impl Iterator<Item = Arc<Session>> {
        let all = self.all().into_iter();
        all.filter(move |session| session.device == device)
    }

    /// One to send files over: the newest that is open.
    pub(crate) fn open_with(&self, device: DeviceId) -> Option<Arc<Session>> {
        self.all()
            .into_iter()
            .rfind(|session| session.device == device && session.is_open())
    }
}

/// Everything that has to happen the same way when a session begins.
pub(crate) fn begin(shared: &Arc<Shared>, session: &Arc<Session>) {
    let _ = session.open.set(());
    close_pairing_from(shared, session.role);
    remember_route(shared, session);
    shared
        .events
        .send(Event::SessionStarted(status(shared, session)));
}

/// And when it is over: nothing of it goes on, and the app hears so last.
pub(crate) fn finish(shared: &Arc<Shared>, session: &Arc<Session>, reason: EndReason) {
    session.end(reason);
    let reason = session.reason();
    Close::End(reason).close(&session.conn);
    shared.guard.hands_go(session);
    shared.sessions.remove(session.id);
    if session.open.get().is_some() {
        shared.events.send(Event::SessionEnded {
            id: session.id,
            reason,
        });
    }
}

/// Takes the device off the list and ends its sessions. It is out even when
/// that can't be saved, for as long as farhand runs.
pub(crate) fn shut_out(shared: &Shared, device: DeviceId) -> Result<()> {
    let saved = shared.store.unpair(device);
    if matches!(saved, Err(Error::Storage { .. })) {
        shared.events.notice(
            "The device is out, but that couldn't be saved. Make room on the disk before \
             farhand starts again, or it will be back.",
        );
    }
    for session in shared.sessions.with(device) {
        shared.guard.hands_go(&session);
        session.rights.send_replace(Rights::NONE);
        session.end(EndReason::Unpaired);
    }
    shared.events.send(Event::DevicesChanged);
    saved
}

/// Ends every session in which this device is controlled.
pub(crate) fn stop_hosted(shared: &Shared) {
    for session in shared.sessions.all() {
        if session.role == Role::Host {
            session.end(EndReason::Stopped);
        }
    }
}

/// A code that is open on a screen is no secret from someone who sees that
/// screen. Call it after a device was let in to look.
pub(crate) fn close_pairing_from(shared: &Shared, role: Role) {
    if role == Role::Host && guard::eyes(&shared.sessions) && shared.offers.close() {
        shared.events.send(Event::PairingClosed);
        shared.events.notice(
            "Pairing was closed, because another device can see this screen now, and the code \
             with it.",
        );
    }
}

pub(crate) fn open_ones(shared: &Shared) -> Vec<SessionStatus> {
    shared
        .sessions
        .all()
        .iter()
        .filter(|session| session.is_open())
        .map(|session| status(shared, session))
        .collect()
}

pub(crate) fn status(shared: &Shared, session: &Session) -> SessionStatus {
    SessionStatus {
        id: session.id,
        device: session.device,
        name: shared
            .store
            .device(session.device)
            .map_or_else(|| String::from("unpaired device"), |device| device.name),
        role: session.role,
        since: session.since,
    }
}

/// The first route is often not the one that is used in the end. So look
/// again once things have settled. It never returns.
pub(crate) async fn remember_later(shared: &Arc<Shared>, session: &Session) -> EndReason {
    tokio::time::sleep(Duration::from_secs(3)).await;
    remember_route(shared, session);
    std::future::pending().await
}

/// Saves where the device was reached, for a time when nothing finds it.
fn remember_route(shared: &Arc<Shared>, session: &Session) {
    let addresses = endpoint::remote_addresses(&session.conn);
    match shared.store.seen(session.device, &addresses) {
        Ok(()) => shared.events.send(Event::DevicesChanged),
        // It was unpaired a moment ago.
        Err(Error::NotPaired) => {}
        Err(error) => shared.events.notice(error.to_string()),
    }
}

#[cfg(test)]
#[path = "rights_tests.rs"]
mod tests;
