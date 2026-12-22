//! Hands events to the app, one at a time, from a thread that holds no lock.

use std::sync::{Arc, Mutex, mpsc};
use std::thread::{self, JoinHandle};

use crate::util::lock;
use crate::{Event, Events};

/// A handle for whoever has something to tell the app.
#[derive(Clone)]
pub(crate) struct EventSender(mpsc::Sender<Option<Event>>);

impl EventSender {
    /// Never waits. The queue can't grow without end: what the network can
    /// cause is limited where it comes in.
    pub(crate) fn send(&self, event: Event) {
        // Nobody listens any more once the node is being dropped.
        let _ = self.0.send(Some(event));
    }

    pub(crate) fn notice(&self, text: impl Into<String>) {
        self.send(Event::Notice(text.into()));
    }
}

pub(crate) struct EventThread {
    sender: EventSender,
    thread: Mutex<Option<JoinHandle<()>>>,
}

impl EventThread {
    pub(crate) fn start(events: Arc<dyn Events>) -> std::io::Result<Self> {
        let (sender, receiver) = mpsc::channel::<Option<Event>>();
        let thread = thread::Builder::new()
            .name(String::from("farhand-events"))
            .spawn(move || {
                while let Ok(Some(event)) = receiver.recv() {
                    events.event(event);
                }
            })?;
        Ok(Self {
            sender: EventSender(sender),
            thread: Mutex::new(Some(thread)),
        })
    }

    pub(crate) fn sender(&self) -> EventSender {
        self.sender.clone()
    }

    /// Delivers what was sent before, and nothing after. An app may drop its
    /// node from within an event, and then there is nothing to wait for.
    pub(crate) fn stop(&self) {
        let _ = self.sender.0.send(None);
        let thread = lock(&self.thread).take();
        if let Some(thread) = thread
            && thread.thread().id() != thread::current().id()
        {
            // An error says that the app's own code panicked in there.
            let _ = thread.join();
        }
    }
}
