//! One connection to the desktop, with an end to every wait.

use std::io::ErrorKind;
use std::os::fd::{BorrowedFd, OwnedFd};
use std::os::unix::net::UnixStream;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use farhand_platform::{Error, Result};
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::io::Errno;
use wayland_client::backend::protocol::Message;
use wayland_client::backend::{Backend, ObjectData, ObjectId, WaylandError};
use wayland_client::protocol::wl_callback::WlCallback;
use wayland_client::protocol::wl_display;
use wayland_client::protocol::wl_registry::{self, WlRegistry};
use wayland_client::{Connection, Dispatch, DispatchError, EventQueue, Proxy, QueueHandle};

use crate::place::Place;

/// How long a working desktop may take to answer a simple question.
pub const ANSWER: Duration = Duration::from_secs(5);

pub enum Woke {
    Desktop,
    /// The other descriptor has something.
    Other,
    Time,
}

pub struct Link<S> {
    pub connection: Connection,
    queue: EventQueue<S>,
    pub state: S,
    pub globals: Globals,
}

impl<S: 'static> Link<S> {
    /// Connects and learns what the desktop offers.
    pub fn open(place: &Place, state: S) -> Result<Self> {
        let socket = UnixStream::connect(&place.wayland).map_err(|e| {
            Error::Unsupported(format!(
                "No desktop answers here ({e}). Start farhand from inside Hyprland."
            ))
        })?;
        let connection = Connection::from_socket(socket)
            .map_err(|e| Error::Failed(format!("The desktop can't be reached: {e}.")))?;
        let list = Arc::new(GlobalList::default());
        let registry = connection
            .display()
            .send_constructor(wl_display::Request::GetRegistry {}, list.clone())
            .map_err(|_| gone(&connection))?;
        let queue = connection.new_event_queue();
        let mut link = Self {
            connection,
            queue,
            state,
            globals: Globals { registry, list },
        };
        link.sync()?;
        Ok(link)
    }

    pub fn handle(&self) -> QueueHandle<S> {
        self.queue.handle()
    }

    pub fn bind<I>(&self, newest: u32) -> Option<I>
    where
        I: Proxy + 'static,
        S: Dispatch<I, ()>,
    {
        let global = self.globals.find(I::interface().name)?;
        let version = global.version.min(newest);
        Some(
            self.globals
                .registry
                .bind(global.name, version, &self.handle(), ()),
        )
    }

    /// Sends what was asked so far.
    pub fn flush(&self) -> Result<()> {
        let late = Instant::now() + ANSWER;
        loop {
            match self.connection.flush() {
                Ok(()) => return Ok(()),
                Err(WaylandError::Io(e)) if e.kind() == ErrorKind::WouldBlock => {
                    let left = late.saturating_duration_since(Instant::now());
                    if left.is_zero() {
                        return Err(Error::Lost("The desktop doesn't respond any more.".into()));
                    }
                    let mut fds = [PollFd::new(&self.connection, PollFlags::OUT)];
                    wait_for(&mut fds, Some(left))?;
                }
                Err(_) => return Err(gone(&self.connection)),
            }
        }
    }

    /// Handles what has already come, waiting for nothing.
    pub fn pump(&mut self) -> Result<()> {
        while matches!(self.step(Some(Instant::now()), None)?, Woke::Desktop) {}
        Ok(())
    }

    /// Waits for `done`. False says that `deadline` came first.
    pub fn wait(&mut self, deadline: Instant, done: impl Fn(&S) -> bool) -> Result<bool> {
        self.dispatch()?;
        while !done(&self.state) {
            if matches!(self.step(Some(deadline), None)?, Woke::Time) {
                return Ok(done(&self.state));
            }
        }
        Ok(true)
    }

    /// Waits until the desktop has handled everything asked so far.
    pub fn sync(&mut self) -> Result<()> {
        self.sync_within(ANSWER)
    }

    pub fn sync_within(&mut self, most: Duration) -> Result<()> {
        let answered = Arc::new(Answer::default());
        self.connection
            .display()
            .send_constructor::<WlCallback>(wl_display::Request::Sync {}, answered.clone())
            .map_err(|_| gone(&self.connection))?;
        if self.wait(Instant::now() + most, |_| {
            answered.0.load(Ordering::Acquire)
        })? {
            Ok(())
        } else {
            Err(Error::Lost("The desktop doesn't respond.".into()))
        }
    }

    /// Handles one lot of events, or says what else ended the wait.
    pub fn step(&mut self, until: Option<Instant>, other: Option<BorrowedFd<'_>>) -> Result<Woke> {
        self.flush()?;
        let Some(read) = self.connection.prepare_read() else {
            self.dispatch()?;
            return Ok(Woke::Desktop);
        };
        // Events that were read earlier but not handled don't wake a poll.
        if self.dispatch()? > 0 {
            return Ok(Woke::Desktop);
        }
        let socket = read.connection_fd();
        let mut fds = vec![PollFd::new(&socket, PollFlags::IN)];
        fds.extend(other.as_ref().map(|fd| PollFd::new(fd, PollFlags::IN)));
        let left = until.map(|t| t.saturating_duration_since(Instant::now()));
        if wait_for(&mut fds, left)? == 0 {
            return Ok(Woke::Time);
        }
        let woken = |fd: &PollFd<'_>| !fd.revents().is_empty();
        let (desktop, other) = (woken(&fds[0]), fds.get(1).is_some_and(woken));
        drop(fds);
        if desktop {
            match read.read() {
                Ok(_) => {}
                Err(WaylandError::Io(e)) if e.kind() == ErrorKind::WouldBlock => {}
                Err(_) => return Err(gone(&self.connection)),
            }
            self.dispatch()?;
            return Ok(Woke::Desktop);
        }
        Ok(if other { Woke::Other } else { Woke::Time })
    }

    fn dispatch(&mut self) -> Result<usize> {
        self.queue
            .dispatch_pending(&mut self.state)
            .map_err(|e| match e {
                DispatchError::Backend(_) => gone(&self.connection),
                DispatchError::BadMessage { .. } => {
                    Error::Lost("The desktop sent something farhand can't read.".into())
                }
            })
    }
}

/// `None` waits for ever. Being woken by a signal is not an end.
pub fn wait_for(fds: &mut [PollFd<'_>], most: Option<Duration>) -> Result<usize> {
    let end = most.map(|most| Instant::now() + most);
    loop {
        let left = end.map(|end| {
            let left = end.saturating_duration_since(Instant::now());
            Timespec {
                tv_sec: left.as_secs().try_into().unwrap_or(i64::MAX),
                tv_nsec: left.subsec_nanos().into(),
            }
        });
        match poll(fds, left.as_ref()) {
            Err(Errno::INTR) => {}
            Ok(ready) => return Ok(ready),
            Err(e) => return Err(Error::Failed(format!("Waiting failed: {e}."))),
        }
    }
}

pub fn gone(connection: &Connection) -> Error {
    Error::Lost(match connection.protocol_error() {
        Some(e) => format!("The desktop ended the connection: {e}."),
        None => "The desktop ended the connection.".into(),
    })
}

/// Says that this desktop lacks a protocol.
pub fn lacking(what: &str) -> Error {
    Error::Unsupported(format!(
        "This desktop doesn't let farhand {what}. farhand works on Hyprland and desktops made \
         like it; if this is Hyprland, update it."
    ))
}

#[derive(Default)]
struct Answer(AtomicBool);

impl ObjectData for Answer {
    fn event(
        self: Arc<Self>,
        _: &Backend,
        _: Message<ObjectId, OwnedFd>,
    ) -> Option<Arc<dyn ObjectData>> {
        self.0.store(true, Ordering::Release);
        None
    }

    fn destroyed(&self, _: ObjectId) {}
}

#[derive(Debug, Clone)]
pub struct Global {
    pub name: u32,
    pub interface: String,
    pub version: u32,
}

/// What the desktop offers right now.
#[derive(Clone)]
pub struct Globals {
    pub registry: WlRegistry,
    list: Arc<GlobalList>,
}

impl Globals {
    pub fn all(&self, interface: &str) -> Vec<Global> {
        let known = self.list.0.lock().unwrap_or_else(PoisonError::into_inner);
        known
            .iter()
            .filter(|global| global.interface == interface)
            .cloned()
            .collect()
    }

    pub fn find(&self, interface: &str) -> Option<Global> {
        self.all(interface).into_iter().next()
    }
}

#[derive(Default)]
struct GlobalList(Mutex<Vec<Global>>);

impl ObjectData for GlobalList {
    fn event(
        self: Arc<Self>,
        backend: &Backend,
        message: Message<ObjectId, OwnedFd>,
    ) -> Option<Arc<dyn ObjectData>> {
        let connection = Connection::from_backend(backend.clone());
        let Ok((_, event)) = WlRegistry::parse_event(&connection, message) else {
            return None;
        };
        let mut known = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        match event {
            wl_registry::Event::Global {
                name,
                interface,
                version,
            } => known.push(Global {
                name,
                interface,
                version,
            }),
            wl_registry::Event::GlobalRemove { name } => known.retain(|g| g.name != name),
            _ => {}
        }
        None
    }

    fn destroyed(&self, _: ObjectId) {}
}

/// Lets a state ignore the events of objects that need no answer.
macro_rules! ignore_events {
    ($state:ty: $($object:ty),* $(,)?) => {
        $(impl ::wayland_client::Dispatch<$object, ()> for $state {
            fn event(
                _: &mut Self,
                _: &$object,
                _: <$object as ::wayland_client::Proxy>::Event,
                (): &(),
                _: &::wayland_client::Connection,
                _: &::wayland_client::QueueHandle<Self>,
            ) {
            }
        })*
    };
}
pub(crate) use ignore_events;
