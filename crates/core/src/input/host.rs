//! The host's input thread. It holds the sink, and nothing that arrives after
//! the right was taken or the session ended gets to it.

use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

use farhand_platform::{Error, HostBackend, InputSink};
use farhand_proto::{HostMessage, InputEvent, Rights};
use iroh::endpoint::RecvStream;
use tokio::sync::{Notify, mpsc, watch};

use super::check::checked;
use super::queue::InputQueue;
use crate::util::lock;
use crate::video::desk::VideoDesk;
use crate::wire::read_message;

/// More than this waiting means that the system is slower than the hand.
/// Reading stops then, and the viewer joins its movements instead.
const CROWDED: usize = 256;
/// The same complaint again for each event would only fill the screen.
const SAY_AGAIN: Duration = Duration::from_secs(3);

pub(crate) struct InputDesk {
    state: Mutex<State>,
    arrived: Condvar,
    room: Notify,
}

#[derive(Default)]
struct State {
    queue: InputQueue,
    /// Let go of everything first.
    release: bool,
    /// The right to control was given.
    ready: bool,
    closed: bool,
}

enum Next {
    Event(InputEvent),
    Release,
    Ready,
    Closed,
}

impl InputDesk {
    pub(crate) fn new() -> Self {
        Self {
            state: Mutex::new(State::default()),
            arrived: Condvar::new(),
            room: Notify::new(),
        }
    }

    /// Waits while the system is far behind, but not after the end.
    pub(crate) async fn push(&self, event: InputEvent) {
        loop {
            let room = self.room.notified();
            {
                let mut state = lock(&self.state);
                if state.closed {
                    return;
                }
                if state.queue.len() < CROWDED {
                    // It fits, as the queue takes far more than this.
                    let _ = state.queue.push(event);
                    break;
                }
            }
            room.await;
        }
        self.arrived.notify_one();
    }

    /// Forgets what waits, and lets go of what is held.
    pub(crate) fn release(&self) {
        let mut state = lock(&self.state);
        state.queue.clear();
        state.release = true;
        drop(state);
        self.arrived.notify_one();
        self.room.notify_one();
    }

    /// The first event may come soon.
    pub(crate) fn ready(&self) {
        lock(&self.state).ready = true;
        self.arrived.notify_one();
    }

    /// The thread lets go of everything and ends.
    pub(crate) fn close(&self) {
        let mut state = lock(&self.state);
        state.queue.clear();
        state.closed = true;
        drop(state);
        self.arrived.notify_one();
        self.room.notify_one();
    }

    fn next(&self) -> Next {
        let mut state = self
            .arrived
            .wait_while(lock(&self.state), |state| {
                !state.closed && !state.release && !state.ready && state.queue.len() == 0
            })
            .unwrap_or_else(PoisonError::into_inner);
        if state.closed {
            return Next::Closed;
        }
        if std::mem::take(&mut state.release) {
            return Next::Release;
        }
        if std::mem::take(&mut state.ready) {
            return Next::Ready;
        }
        let event = state.queue.pop();
        drop(state);
        self.room.notify_one();
        event.map_or(Next::Release, Next::Event)
    }
}

pub(crate) struct InputThread {
    pub desk: Arc<InputDesk>,
    pub backend: Arc<dyn HostBackend>,
    pub rights: watch::Receiver<Rights>,
    pub control: mpsc::Sender<HostMessage>,
    pub video: Arc<VideoDesk>,
}

impl InputThread {
    pub(crate) fn run(self) {
        // Dropping the sink lets go of everything it holds down, also when
        // this thread panics.
        let mut sink: Option<Box<dyn InputSink>> = None;
        let mut said: Option<(String, Instant)> = None;
        loop {
            let event = match self.desk.next() {
                Next::Closed => return,
                Next::Release => {
                    sink = None;
                    continue;
                }
                Next::Ready => {
                    if self.rights.borrow().control && sink.is_none() {
                        // What is wrong is said when it matters: with the
                        // first event, which tries again.
                        sink = self.backend.open_input().ok();
                    }
                    continue;
                }
                Next::Event(event) => event,
            };
            if !self.rights.borrow().control {
                sink = None;
                continue;
            }
            if let Err(error) = self.act(&mut sink, &event) {
                let text = error.to_string();
                let again = said
                    .as_ref()
                    .is_some_and(|(last, at)| *last == text && at.elapsed() < SAY_AGAIN);
                if !again {
                    // Full means that the viewer has enough to read.
                    let _ = self.control.try_send(HostMessage::Refused {
                        reason: text.clone(),
                    });
                    said = Some((text, Instant::now()));
                }
            }
        }
    }

    fn act(&self, sink: &mut Option<Box<dyn InputSink>>, event: &InputEvent) -> Result<(), Error> {
        if sink.is_none() && *event == InputEvent::ReleaseAll {
            return Ok(());
        }
        self.video.hand.does(event);
        for _ in 0..2 {
            let open = match sink {
                Some(open) => open,
                None => sink.insert(self.backend.open_input()?),
            };
            match open.send(event) {
                // The desktop changed under it. A new one may work.
                Err(Error::Lost(_)) => *sink = None,
                result => return result,
            }
        }
        Err(Error::Lost(String::from(
            "The other device doesn't take input at the moment.",
        )))
    }
}

/// Takes in one stream of input for as long as this device lets it.
pub(crate) async fn read(
    mut from: RecvStream,
    desk: Arc<InputDesk>,
    rights: watch::Receiver<Rights>,
    control: mpsc::Sender<HostMessage>,
) {
    let mut told = false;
    while let Ok(event) = read_message(&mut from).await {
        if !rights.borrow().control {
            if !told {
                told = true;
                let reason = String::from("The other device doesn't let this one control it.");
                let _ = control.try_send(HostMessage::Refused { reason });
            }
            continue;
        }
        told = false;
        if let Some(event) = checked(event) {
            desk.push(event).await;
        }
    }
}

#[cfg(test)]
#[path = "host_tests.rs"]
mod tests;
