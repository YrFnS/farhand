use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use farhand_proto::{EndReason, InputEvent, ViewerMessage};
use tokio::sync::{Notify, mpsc, watch};
use tokio_util::sync::CancellationToken;

use super::Session;
use crate::clock::Clock;
use crate::input::check::{checked, split_text};
use crate::input::queue::InputQueue;
use crate::stats::Meter;
use crate::util::lock;
use crate::{Error, Result, SessionId};

/// What the app holds on to, and what the session's task works with.
pub(crate) struct ViewerHandle {
    pub id: SessionId,
    pub stop: CancellationToken,
    pub(super) control: mpsc::Sender<ViewerMessage>,
    pub(super) input: Mutex<InputQueue>,
    pub(super) input_arrived: Notify,
    /// More input piled up than a live connection ever leaves.
    pub(super) overflow: Notify,
    pub(super) meter: Arc<Mutex<Meter>>,
    /// The app asked for sound. A host that sends some unasked isn't heard.
    pub(super) audio_wanted: AtomicBool,
    /// The app knows what the packets are.
    pub(super) audio_known: watch::Sender<bool>,
    pub progress: watch::Sender<Progress>,
}

/// How far a session has come.
#[derive(Clone)]
pub(crate) enum Progress {
    Calling,
    Open(Arc<Session>),
    Over(EndReason),
}

impl ViewerHandle {
    /// Messages wait until the host has let this device in.
    pub(crate) fn tell(&self, message: ViewerMessage) -> Result<()> {
        if self.stop.is_cancelled() {
            return Err(Error::Ended);
        }
        self.control.try_send(message).map_err(|error| match error {
            mpsc::error::TrySendError::Closed(_) => Error::Ended,
            mpsc::error::TrySendError::Full(_) => {
                Error::Network(String::from("the other device doesn't answer"))
            }
        })
    }

    pub(crate) fn set_audio(&self, on: bool) {
        self.audio_wanted.store(on, Ordering::Relaxed);
        if on {
            let _ = self.tell(ViewerMessage::StartAudio);
        } else {
            self.audio_known.send_replace(false);
            let _ = self.tell(ViewerMessage::StopAudio);
        }
    }

    pub(crate) fn input(&self, event: InputEvent) {
        if self.stop.is_cancelled() {
            return;
        }
        let fits = {
            let mut queue = lock(&self.input);
            if let InputEvent::Text(text) = &event {
                split_text(text).all(|part| queue.push(InputEvent::Text(String::from(part))))
            } else {
                checked(event).is_none_or(|event| queue.push(event))
            }
        };
        if fits {
            self.input_arrived.notify_one();
        } else {
            // Leaving out a key's release would be worse than ending here,
            // and the host lets go of everything then.
            self.overflow.notify_one();
        }
    }

    pub(crate) fn shown(&self, seq: u64) {
        lock(&self.meter).shown(seq);
    }

    pub(crate) fn end(&self) {
        self.stop.cancel();
    }
}

impl ViewerHandle {
    pub(super) fn new(
        id: SessionId,
        stop: CancellationToken,
        clock: Clock,
    ) -> (Self, mpsc::Receiver<ViewerMessage>) {
        let (control, messages) = mpsc::channel(256);
        let handle = Self {
            id,
            stop,
            control,
            input: Mutex::new(InputQueue::default()),
            input_arrived: Notify::new(),
            overflow: Notify::new(),
            meter: Arc::new(Mutex::new(Meter::new(clock))),
            audio_wanted: AtomicBool::new(false),
            audio_known: watch::Sender::new(false),
            progress: watch::Sender::new(Progress::Calling),
        };
        (handle, messages)
    }
}
