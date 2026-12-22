//! Every packet is decoded, in order, because each picture builds on the one
//! before it. Only what comes out may be skipped.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Instant;

use farhand_platform::{Decoder, Frame};
use farhand_proto::VideoParams;

use crate::codec;

/// The host keeps a few pictures on their way at once. More than this waiting
/// means that decoding can't keep up.
const MOST: usize = 12;

#[derive(Debug, PartialEq, Eq)]
enum Item {
    Params(VideoParams),
    Picture { seq: u64, bytes: Vec<u8> },
}

/// What waits for the decoder.
#[derive(Default)]
struct Queue {
    items: VecDeque<Item>,
    /// Nothing makes sense before the next key frame.
    broken: bool,
}

impl Queue {
    fn params(&mut self, params: VideoParams) {
        // What is left of the old stream won't be seen.
        self.items.clear();
        self.items.push_back(Item::Params(params));
        self.broken = false;
    }

    /// Whether the host has to send a key frame.
    fn picture(&mut self, seq: u64, key: bool, bytes: &[u8]) -> bool {
        let asks = !self.broken && self.items.len() >= MOST;
        if asks {
            self.skip();
        }
        if key {
            self.broken = false;
        }
        if !self.broken {
            self.items.push_back(Item::Picture {
                seq,
                bytes: bytes.to_vec(),
            });
        }
        asks && self.broken
    }

    /// Drops the pictures, keeps a change of stream.
    fn skip(&mut self) {
        self.items.retain(|item| matches!(item, Item::Params(_)));
        self.broken = true;
    }
}

struct Shared {
    queue: Mutex<Queue>,
    wake: Condvar,
    /// A running mean, in microseconds.
    cost: AtomicU32,
    over: std::sync::atomic::AtomicBool,
}

impl Shared {
    fn queue(&self) -> MutexGuard<'_, Queue> {
        self.queue.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// What the decoder's thread tells the session.
pub trait Sink: Send + 'static {
    fn frame(&self, frame: Frame, seq: u64);
    fn need_key(&self);
    /// It can't go on, in words for people.
    fn failed(&self, why: String);
}

/// Stops the thread when it is dropped.
pub struct Feed(Arc<Shared>);

impl Feed {
    pub fn start(sink: impl Sink) -> Self {
        let shared = Arc::new(Shared {
            queue: Mutex::default(),
            wake: Condvar::new(),
            cost: AtomicU32::new(0),
            over: false.into(),
        });
        let theirs = Arc::clone(&shared);
        let started = thread::Builder::new()
            .name("farhand-decode".into())
            .spawn(move || match codec::pictures() {
                Ok(decoder) => run(&theirs, decoder, &sink),
                Err(error) => sink.failed(error.to_string()),
            });
        // Without the thread nothing is shown and the queue stays at its
        // limit. The system is out of memory then, and says so elsewhere.
        drop(started);
        Self(shared)
    }

    pub fn params(&self, params: VideoParams) {
        self.0.queue().params(params);
        self.0.wake.notify_one();
    }

    /// Whether the host has to send a key frame. Returns at once.
    pub fn picture(&self, seq: u64, key: bool, bytes: &[u8]) -> bool {
        let asks = self.0.queue().picture(seq, key, bytes);
        self.0.wake.notify_one();
        asks
    }

    pub fn cost_us(&self) -> u32 {
        self.0.cost.load(Ordering::Relaxed)
    }
}

impl Drop for Feed {
    fn drop(&mut self) {
        self.0.over.store(true, Ordering::Release);
        // Under the lock, so that it isn't missed between check and wait.
        drop(self.0.queue());
        self.0.wake.notify_one();
    }
}

fn run(shared: &Shared, mut decoder: Box<dyn Decoder>, sink: &impl Sink) {
    let mut cost = 0.0;
    // A decoder that fails on key frames too will never work.
    let mut failures = 0;
    loop {
        let item = {
            let mut queue = shared.queue();
            loop {
                if shared.over.load(Ordering::Acquire) {
                    return;
                }
                if let Some(item) = queue.items.pop_front() {
                    break item;
                }
                queue = shared
                    .wake
                    .wait(queue)
                    .unwrap_or_else(PoisonError::into_inner);
            }
        };
        match item {
            Item::Params(params) => {
                if let Err(error) = decoder.configure(&params) {
                    sink.failed(error.to_string());
                }
            }
            Item::Picture { seq, bytes } => {
                let start = Instant::now();
                match decoder.decode(&bytes) {
                    Ok(frame) => {
                        failures = 0;
                        cost += (start.elapsed().as_micros() as f32 - cost) * 0.05;
                        shared.cost.store(cost as u32, Ordering::Relaxed);
                        if let Some(frame) = frame {
                            sink.frame(frame, seq);
                        }
                    }
                    Err(error) => {
                        failures += 1;
                        if failures == 10 {
                            sink.failed(error.to_string());
                        }
                        shared.queue().skip();
                        sink.need_key();
                    }
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "decode_tests.rs"]
mod tests;
