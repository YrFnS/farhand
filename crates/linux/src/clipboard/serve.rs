//! Hands out what farhand put on the clipboard.

use std::os::fd::OwnedFd;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread::Builder;
use std::time::{Duration, Instant};

use farhand_proto::ClipboardContent;
use rustix::event::{PollFd, PollFlags};
use rustix::fs::{OFlags, fcntl_setfl};
use rustix::io::{Errno, write};

use crate::wire::wait_for;

/// A program that stops reading for this long gets no more.
const SILENCE: Duration = Duration::from_secs(10);
/// Pasting asks once or twice. More at a time is a program gone wrong.
const MOST_READERS: usize = 16;

/// On every copy of ours, so that we know it again. Another farhand on the
/// same desktop has the same one: neither has to report the other's.
pub const MARK: &str = "application/x-farhand";

const TEXTS: [&str; 5] = [
    "text/plain;charset=utf-8",
    "text/plain",
    "UTF8_STRING",
    "TEXT",
    "STRING",
];

pub struct Offered {
    content: ClipboardContent,
    readers: AtomicUsize,
}

impl Offered {
    pub fn new(content: &ClipboardContent) -> Self {
        Self {
            content: content.clone(),
            readers: AtomicUsize::new(0),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.content.is_empty()
    }

    /// What other programs may ask for.
    pub fn kinds(&self) -> Vec<&'static str> {
        let mut kinds = Vec::new();
        if self.content.png.is_some() {
            kinds.push("image/png");
        }
        if self.content.html.is_some() {
            kinds.push("text/html");
        }
        if self.content.text.is_some() {
            kinds.extend(TEXTS);
        }
        kinds.push(MARK);
        kinds
    }

    fn bytes(&self, kind: &str) -> &[u8] {
        fn text(text: &Option<String>) -> &[u8] {
            text.as_deref().unwrap_or_default().as_bytes()
        }
        match kind {
            "image/png" => self.content.png.as_deref().unwrap_or_default(),
            "text/html" => text(&self.content.html),
            kind if TEXTS.contains(&kind) => text(&self.content.text),
            _ => &[],
        }
    }

    /// Writes on a thread of its own, at the reader's speed.
    pub fn send(self: &Arc<Self>, kind: String, to: OwnedFd) {
        if self.readers.fetch_add(1, Ordering::AcqRel) >= MOST_READERS {
            self.readers.fetch_sub(1, Ordering::AcqRel);
            return;
        }
        let offered = self.clone();
        let started = Builder::new()
            .name("clipboard write".into())
            .spawn(move || {
                pour(offered.bytes(&kind), &to);
                offered.readers.fetch_sub(1, Ordering::AcqRel);
            });
        if started.is_err() {
            self.readers.fetch_sub(1, Ordering::AcqRel);
        }
    }
}

fn pour(mut bytes: &[u8], to: &OwnedFd) {
    if fcntl_setfl(to, OFlags::NONBLOCK).is_err() {
        return;
    }
    let mut last = Instant::now();
    while !bytes.is_empty() {
        match write(to, bytes) {
            Ok(count) => {
                bytes = &bytes[count..];
                last = Instant::now();
            }
            Err(Errno::INTR) => {}
            Err(Errno::AGAIN) => {
                let left = SILENCE.saturating_sub(last.elapsed());
                let ready = wait_for(&mut [PollFd::new(to, PollFlags::OUT)], Some(left));
                if !matches!(ready, Ok(1..)) {
                    return;
                }
            }
            Err(_) => return,
        }
    }
}

#[cfg(test)]
#[path = "serve_tests.rs"]
mod tests;
