//! Screens that show nothing to whoever is in front of the host, while a
//! device that controls it goes on seeing them.
//!
//! The host's own mark that it is controlled can't be seen then. So it goes
//! only with a device that may control it, ends with that session, and
//! leaves the host locked.

use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use farhand_platform::{Darkness, OnLight};
use farhand_proto::{DeviceId, HostMessage};
use tokio::sync::mpsc::{self, error::TrySendError};

use crate::SessionId;
use crate::session::Session;
use crate::session::worker::Worker;
use crate::shared::Shared;
use crate::util::lock;
use crate::wanted::Wanted;

const NOT_ALLOWED: &str = "The other device doesn't let this one make its screen dark.";
const TAKEN: &str = "Another device keeps that screen dark already.";

/// What holds the screens dark now. There is one at most for all sessions.
#[derive(Default)]
pub(crate) struct DarkScreens(Mutex<State>);

#[derive(Default)]
struct State {
    held: Option<Held>,
    /// How many there have been.
    count: u64,
}

struct Held {
    number: u64,
    session: SessionId,
    device: DeviceId,
    /// Of the session that has it.
    desk: Arc<Wanted<Order>>,
    /// Why they have lit up by themselves.
    lit: Option<String>,
    darkness: Box<dyn Darkness>,
}

#[derive(Clone, Copy)]
enum Order {
    On,
    Off,
    /// The right to it is gone.
    Taken,
    /// Look whether they are still dark.
    Look,
}

/// One session's way to it. A system takes a moment for each wish.
pub(crate) struct DarkScreen {
    desk: Arc<Wanted<Order>>,
    thread: Worker,
}

impl DarkScreen {
    pub(crate) fn new(
        shared: &Arc<Shared>,
        session: &Arc<Session>,
        control: &mpsc::Sender<HostMessage>,
    ) -> Self {
        let desk = Arc::new(Wanted::new());
        let thread = DarkThread {
            desk: Arc::clone(&desk),
            shared: Arc::clone(shared),
            session: Arc::clone(session),
            control: control.clone(),
        };
        Self {
            desk,
            thread: Worker::new("farhand-dark", move || thread.run()),
        }
    }

    pub(crate) fn ask(&self, on: bool) {
        self.desk.set(Some(if on { Order::On } else { Order::Off }));
        self.thread.start();
    }

    /// The device may not have it any more. Without the thread it never had.
    pub(crate) fn taken(&self) {
        self.desk.set(Some(Order::Taken));
    }

    pub(crate) async fn close(&self) {
        self.desk.close();
        self.thread.ended().await;
    }
}

/// Nobody closes it where the session's own task has crashed.
impl Drop for DarkScreen {
    fn drop(&mut self) {
        self.desk.close();
    }
}

struct DarkThread {
    desk: Arc<Wanted<Order>>,
    shared: Arc<Shared>,
    session: Arc<Session>,
    control: mpsc::Sender<HostMessage>,
}

/// Its drop locks the host and lights its screens, also after a panic.
struct Holder<'a>(&'a DarkThread);

impl DarkThread {
    fn run(self) {
        let holder = Holder(&self);
        while let Some((order, version)) = self.desk.next() {
            self.desk.clear(version);
            let (on, trouble) = match order {
                Order::On => match holder.darken() {
                    Ok(()) => (true, None),
                    Err(why) => (false, Some(why)),
                },
                Order::Off => {
                    // This may have taken the place of `Taken`, so without
                    // the right it ends as that does, locked.
                    if self.may() {
                        holder.let_go(|held| held.darkness.light());
                    } else {
                        holder.let_go(drop);
                    }
                    (false, None)
                }
                // Nothing changes for a session that had none.
                Order::Taken => match holder.let_go(drop) {
                    Some(()) => (false, None),
                    None => continue,
                },
                Order::Look => match holder.lit() {
                    Some(why) => (false, Some(why)),
                    None => continue,
                },
            };
            self.tell(HostMessage::DarkScreen(on));
            if let Some(reason) = trouble {
                self.tell(HostMessage::Refused { reason });
            }
        }
    }

    /// Nobody there sees any more what is done, so seeing isn't enough.
    fn may(&self) -> bool {
        let rights = *self.session.rights.borrow();
        rights.view && rights.control
    }

    /// Waits for a viewer that is slow to read only while nothing else is
    /// wanted: one that stops reading mustn't keep the screens as they are.
    fn tell(&self, mut message: HostMessage) {
        loop {
            let pokes = self.desk.pokes();
            // The writer ends only with the connection.
            let Err(TrySendError::Full(unsent)) = self.control.try_send(message) else {
                return;
            };
            if !self.desk.is_idle() {
                return;
            }
            message = unsent;
            self.desk.wait(pokes, Duration::from_millis(20));
        }
    }

    /// Locked for as long as a change takes, so that two never do this at
    /// once.
    fn state(&self) -> MutexGuard<'_, State> {
        lock(&self.shared.dark_screens.0)
    }
}

impl Holder<'_> {
    fn darken(&self) -> Result<(), String> {
        let DarkThread {
            desk,
            shared,
            session,
            ..
        } = self.0;
        if !self.0.may() {
            self.let_go(drop);
            return Err(NOT_ALLOWED.into());
        }
        let mut state = self.0.state();
        if let Some(held) = &mut state.held
            && held.lit.is_none()
        {
            // One that lost its connection may be back before the old one is
            // noticed to be gone, and goes on with what it has.
            if held.device != session.device {
                return Err(TAKEN.into());
            }
            held.session = session.id;
            held.desk = Arc::clone(desk);
            return Ok(());
        }
        state.held = None;
        state.count += 1;
        let number = state.count;
        let darkness = shared.backend.darken(on_light(shared, number));
        state.held = Some(Held {
            number,
            session: session.id,
            device: session.device,
            desk: Arc::clone(desk),
            lit: None,
            darkness: darkness.map_err(|error| error.to_string())?,
        });
        Ok(())
    }

    /// Ends it as `how` says, unless a newer session of the same device has
    /// it by now.
    fn let_go<T>(&self, how: impl FnOnce(Held) -> T) -> Option<T> {
        let mut state = self.0.state();
        let ours = |held: &mut Held| held.session == self.0.session.id;
        state.held.take_if(ours).map(how)
    }

    /// Why they aren't dark any more, if they have lit up by themselves.
    fn lit(&self) -> Option<String> {
        let mut state = self.0.state();
        let ours = |held: &mut Held| held.session == self.0.session.id && held.lit.is_some();
        state.held.take_if(ours)?.lit.take()
    }
}

impl Drop for Holder<'_> {
    fn drop(&mut self) {
        self.let_go(drop);
    }
}

/// Whoever has it by then hears of it.
fn on_light(shared: &Arc<Shared>, number: u64) -> OnLight {
    let shared = Arc::downgrade(shared);
    Box::new(move |why| {
        if let Some(shared) = shared.upgrade()
            && let Some(held) = &mut lock(&shared.dark_screens.0).held
            && held.number == number
        {
            held.lit = Some(why.to_string());
            held.desk.set(Some(Order::Look));
        }
    })
}
