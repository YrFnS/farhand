//! The desktop's clipboard through data control, which works while farhand
//! has no window in front.

mod control;
mod read;
mod serve;
mod uris;

use std::io::pipe;
use std::os::fd::{AsFd, OwnedFd};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel, sync_channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{Builder, JoinHandle};
use std::time::Duration;

use farhand_platform::{Clipboard, Error, OnClipboard, Result};
use farhand_proto::ClipboardContent;

use crate::place::Place;
use crate::wire::{Link, Woke};
use control::{Desk, Device, Offer};
use serve::Offered;

/// How long `set` waits for the desktop to take the content.
const TAKEN: Duration = Duration::from_secs(6);

/// What the thread that owns the connection is asked to do.
enum Order {
    Set(Arc<Offered>, std::sync::mpsc::SyncSender<Result<()>>),
}

/// What readers on other threads share with it.
#[derive(Default)]
struct Shared {
    on_change: Mutex<Option<Arc<OnClipboard>>>,
    /// Goes up with every copy, so that reading an old one stops.
    copies: AtomicU64,
    closed: AtomicBool,
}

impl Shared {
    fn is_current(&self, copy: u64) -> bool {
        self.copies.load(Ordering::Acquire) == copy && !self.closed.load(Ordering::Acquire)
    }
}

pub struct LinuxClipboard {
    shared: Arc<Shared>,
    orders: Mutex<Sender<Order>>,
    /// Closing it wakes the thread, and so does a byte in it.
    wake: Mutex<Option<std::io::PipeWriter>>,
    thread: Option<JoinHandle<()>>,
}

impl LinuxClipboard {
    pub(crate) fn open(place: &Place, largest: usize) -> Result<Self> {
        let mut link = Link::open(place, Desk::default())?;
        let device = Device::open(&mut link)?;
        // What was copied before this moment is not news.
        link.state.offers.clear();
        let failed = |e: std::io::Error| Error::Failed(format!("The clipboard can't start: {e}."));
        let (woken, wake) = pipe().map_err(failed)?;
        let (orders, received) = channel();
        let shared = Arc::new(Shared::default());
        let worker = Worker {
            link,
            device,
            shared: shared.clone(),
            largest,
            orders: received,
            woken: woken.into(),
        };
        let thread = Builder::new()
            .name("clipboard".into())
            .spawn(move || worker.run())
            .map_err(failed)?;
        Ok(Self {
            shared,
            orders: Mutex::new(orders),
            wake: Mutex::new(Some(wake)),
            thread: Some(thread),
        })
    }

    /// False once the desktop has ended the connection.
    pub(crate) fn is_open(&self) -> bool {
        !self.shared.closed.load(Ordering::Acquire)
    }
}

fn over() -> Error {
    Error::Lost("The desktop's clipboard isn't there any more.".into())
}

impl Clipboard for LinuxClipboard {
    fn watch(&self, on_change: OnClipboard) -> Result<()> {
        if !self.is_open() {
            return Err(over());
        }
        let mut current = self
            .shared
            .on_change
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        *current = Some(Arc::new(on_change));
        Ok(())
    }

    fn set(&self, content: &ClipboardContent) -> Result<()> {
        self.offer(Offered::new(content))
    }

    fn set_files(&self, files: &[PathBuf]) -> Result<()> {
        self.offer(Offered::files(files))
    }
}

impl LinuxClipboard {
    fn offer(&self, offered: Offered) -> Result<()> {
        let (done, taken) = sync_channel(1);
        let order = Order::Set(Arc::new(offered), done);
        self.orders
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .send(order)
            .map_err(|_| over())?;
        let wake = self.wake.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(mut wake) = wake.as_ref() {
            std::io::Write::write_all(&mut wake, &[1]).map_err(|_| over())?;
        }
        drop(wake);
        taken.recv_timeout(TAKEN).map_err(|_| over())?
    }
}

impl Drop for LinuxClipboard {
    fn drop(&mut self) {
        self.shared.closed.store(true, Ordering::Release);
        *self.wake.lock().unwrap_or_else(PoisonError::into_inner) = None;
        if let Some(thread) = self.thread.take() {
            _ = thread.join();
        }
    }
}

struct Worker {
    link: Link<Desk>,
    device: Device,
    shared: Arc<Shared>,
    /// Copies with more bytes than this stay here.
    largest: usize,
    orders: Receiver<Order>,
    woken: OwnedFd,
}

impl Worker {
    fn run(mut self) {
        loop {
            if self.shared.closed.load(Ordering::Acquire) || self.turn().is_err() {
                break;
            }
        }
        self.shared.closed.store(true, Ordering::Release);
        // The person's own copies go on; only ours ends here.
    }

    fn turn(&mut self) -> Result<()> {
        if let Woke::Other = self.link.step(None, Some(self.woken.as_fd()))? {
            let mut bytes = [0; 64];
            let read = rustix::io::read(&self.woken, &mut bytes).unwrap_or(0);
            if read == 0 {
                return Err(over());
            }
            while let Ok(Order::Set(content, done)) = self.orders.try_recv() {
                self.device.set(&self.link, content);
                let result = self.link.sync();
                let ended = result.clone();
                _ = done.send(result);
                ended?;
            }
        }
        if self.link.state.finished {
            return Err(over());
        }
        // Only the newest of several copies matters.
        let newest = self.link.state.offers.drain(..).next_back();
        if let Some(offer) = newest {
            self.copied(offer);
        }
        Ok(())
    }

    fn copied(&self, offer: Option<Offer>) {
        let copy = self.shared.copies.fetch_add(1, Ordering::AcqRel) + 1;
        let Some(offer) = offer.filter(|offer| !offer.is_ours() && !offer.is_empty()) else {
            return;
        };
        let on_change = self
            .shared
            .on_change
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        let Some(on_change) = on_change else {
            return;
        };
        let (shared, connection) = (self.shared.clone(), self.link.connection.clone());
        let largest = self.largest;
        // A program may take its time to hand its copy over, or never do it.
        _ = Builder::new().name("clipboard read".into()).spawn(move || {
            let is_current = || shared.is_current(copy);
            if let Some(copied) = read::copied(&offer, &connection, largest, &is_current)
                && is_current()
            {
                on_change(copied);
            }
        });
    }
}

#[cfg(test)]
#[path = "../clipboard_tests.rs"]
mod tests;
