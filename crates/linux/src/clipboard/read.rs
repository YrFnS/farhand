//! Reads what another program copied. That program writes when it likes, so
//! every wait has an end and every size a limit.

use std::io::pipe;
use std::os::fd::{AsFd, OwnedFd};
use std::time::{Duration, Instant};

use farhand_platform::Copied;
use farhand_proto::ClipboardContent;
use rustix::event::{PollFd, PollFlags};
use rustix::fs::{OFlags, fcntl_setfl};
use rustix::io::{Errno, read};
use wayland_client::Connection;

use super::control::Offer;
use super::uris;
use crate::wire::wait_for;

/// For all of one copy, and between two of its pieces.
const PATIENCE: Duration = Duration::from_secs(20);
const SILENCE: Duration = Duration::from_secs(3);
/// How soon a read notices that something else was copied.
const GLANCE: Duration = Duration::from_millis(100);

/// The best kinds of text first.
const TEXTS: [&str; 6] = [
    "text/plain;charset=utf-8",
    "text/plain;charset=UTF-8",
    "UTF8_STRING",
    "text/plain",
    "TEXT",
    "STRING",
];
const HTML: &str = "text/html";
const PNG: &str = "image/png";
/// Password managers put this next to a password, with the text `secret`.
const HINT: &str = "x-kde-passwordManagerHint";

/// `None` when there is nothing farhand can carry, when it is a secret, or
/// when something newer was copied. The core has a limit of its own that the
/// person can change. `largest` only keeps a runaway program from filling the
/// memory.
pub fn copied(
    offer: &Offer,
    connection: &Connection,
    largest: usize,
    is_current: &dyn Fn() -> bool,
) -> Option<Copied> {
    let deadline = Instant::now() + PATIENCE;
    let get = |kind: &str| {
        let (from, to) = pipe().ok()?;
        offer.receive(kind, to.as_fd());
        connection.flush().ok()?;
        // Ours has to go, or the end never comes.
        drop(to);
        let bytes = drain(from.into(), largest, deadline, is_current)?;
        Some(bytes).filter(|bytes| !bytes.is_empty())
    };
    if offer.has(HINT) {
        let hint = get(HINT);
        // One that can't be read may well be a secret.
        if hint.is_none_or(|hint| hint.trim_ascii() == b"secret") {
            return None;
        }
    }
    // File managers offer the names as text too, and some a picture.
    if offer.has(uris::LIST)
        && let Some(files) = get(uris::LIST).map(text).and_then(|list| uris::read(&list))
    {
        return is_current().then_some(Copied::Files(files));
    }
    let content = ClipboardContent {
        text: TEXTS
            .iter()
            .find(|kind| offer.has(kind))
            .and_then(|kind| get(kind))
            .map(text),
        html: offer.has(HTML).then(|| get(HTML)).flatten().map(text),
        png: offer
            .has(PNG)
            .then(|| get(PNG))
            .flatten()
            .filter(|bytes| bytes.starts_with(b"\x89PNG\r\n\x1a\n")),
    };
    (!content.is_empty() && is_current()).then_some(Copied::Content(content))
}

/// Programs from X11 may end a text with a zero, and Windows programs under
/// Wine may use two bytes a letter.
fn text(bytes: Vec<u8>) -> String {
    if let Some(wide) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        let units: Vec<u16> = wide
            .as_chunks()
            .0
            .iter()
            .map(|pair| u16::from_le_bytes(*pair))
            .collect();
        return String::from_utf16_lossy(&units);
    }
    let mut text = String::from_utf8(bytes)
        .unwrap_or_else(|error| String::from_utf8_lossy(error.as_bytes()).into_owned());
    text.truncate(text.trim_end_matches('\0').len());
    text
}

/// Everything until the other side closes. `None` when it takes too long,
/// grows too big, or `goes_on` says to stop.
fn drain(
    from: OwnedFd,
    most: usize,
    deadline: Instant,
    goes_on: &dyn Fn() -> bool,
) -> Option<Vec<u8>> {
    fcntl_setfl(&from, OFlags::NONBLOCK).ok()?;
    let mut all = Vec::new();
    let mut piece = vec![0; 64 << 10];
    let mut last = Instant::now();
    loop {
        match read(&from, &mut piece) {
            Ok(0) => return Some(all),
            Ok(count) if all.len() + count > most => return None,
            Ok(count) => {
                all.extend_from_slice(&piece[..count]);
                last = Instant::now();
            }
            Err(Errno::INTR) => {}
            Err(Errno::AGAIN) => {
                let now = Instant::now();
                if !goes_on() || now >= deadline || now - last >= SILENCE {
                    return None;
                }
                wait_for(&mut [PollFd::new(&from, PollFlags::IN)], Some(GLANCE)).ok()?;
            }
            Err(_) => return None,
        }
    }
}

#[cfg(test)]
#[path = "read_tests.rs"]
mod tests;
