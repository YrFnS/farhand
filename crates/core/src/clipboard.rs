//! What of the clipboard leaves this device and what doesn't. Every device
//! sends what is copied on it to the others. Setting the clipboard is
//! reported like a copy, so a device has to know its own echo, or two of
//! them would send the same text back and forth for ever.

use std::collections::VecDeque;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use blake3::Hash;
use farhand_proto::ClipboardContent;
use tokio::io::{AsyncRead, AsyncWrite};

use crate::files::wire::{read_message, write_message};
use crate::pairing::link;
use crate::{Error, Result};

/// What postcard and the frame add to the content itself, and a little more.
const OVERHEAD: usize = 64;

const PNG_SIGNATURE: [u8; 8] = *b"\x89PNG\r\n\x1a\n";

/// After an echo, the system may report the same thing again for this long.
/// Later it is a person who copied it.
const ECHOES: Duration = Duration::from_secs(2);

/// How long an echo may still come once something newer took its place.
const OVERTAKEN: Duration = Duration::from_secs(5);

/// How long after setting a picture another one of the same size is taken
/// for it. Its bytes can't tell: systems write their own PNG of it.
const SAME_PICTURE: Duration = Duration::from_secs(10);

/// One copy that a system reports in several steps.
const ONE_COPY: Duration = Duration::from_millis(500);

/// Copies set in quick succession whose echoes are still to come.
const KEPT: usize = 8;

/// Knows what this device was told to put on its clipboard.
pub(crate) struct ClipboardGuard {
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    /// Set here for other devices, the oldest first.
    set: VecDeque<Set>,
    /// The last copy sent, and when.
    sent: Option<(Hash, Instant)>,
}

struct Set {
    print: Print,
    at: Instant,
    /// When its echo is no longer expected. `None` until the first echo of
    /// the newest one: a phone may report it only when farhand is opened.
    until: Option<Instant>,
    echoed: bool,
}

impl ClipboardGuard {
    pub(crate) fn new() -> Self {
        Self {
            state: Mutex::new(State::default()),
        }
    }

    /// What to send of something the system reported: `None` when it is the
    /// echo of what was set here, or holds nothing that may be sent.
    ///
    /// A copy a person makes goes out each time, also when it is the same as
    /// before: the others may hold something else by now that never came
    /// here.
    pub(crate) fn outgoing(
        &self,
        content: ClipboardContent,
        max_bytes: usize,
    ) -> Option<ClipboardContent> {
        self.outgoing_at(content, max_bytes, Instant::now())
    }

    /// Call it before `content` is put on this device's clipboard.
    pub(crate) fn incoming(&self, content: &ClipboardContent) {
        self.incoming_at(content, Instant::now());
    }

    fn outgoing_at(
        &self,
        content: ClipboardContent,
        max_bytes: usize,
        now: Instant,
    ) -> Option<ClipboardContent> {
        let print = Print::of(&content);
        if print.is_empty() || lets_in(&content) {
            return None;
        }
        let whole = hash_all(&content);
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if state.is_echo(&print, now) {
            return None;
        }
        if state
            .sent
            .is_some_and(|(hash, at)| hash == whole && now.duration_since(at) < ONE_COPY)
        {
            return None;
        }
        state.sent = Some((whole, now));
        drop(state);
        fitting(content, max_bytes)
    }

    fn incoming_at(&self, content: &ClipboardContent, now: Instant) {
        let print = Print::of(content);
        if print.is_empty() {
            return;
        }
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        state.overtaken(now);
        state.sent = None;
        if state.set.len() == KEPT {
            state.set.pop_front();
        }
        state.set.push_back(Set {
            print,
            at: now,
            until: None,
            echoed: false,
        });
    }
}

impl State {
    fn is_echo(&mut self, print: &Print, now: Instant) -> bool {
        self.set.retain(|set| set.until.is_none_or(|t| now < t));
        let found = self.set.iter().rposition(|set| {
            let recent = now.duration_since(set.at) < SAME_PICTURE;
            set.print.matches(print, recent)
        });
        let Some(at) = found else {
            // A person copied something. What was echoed before it is over.
            self.set.retain(|set| !set.echoed);
            self.overtaken(now);
            return false;
        };
        // Reports come in order, so older echoes aren't coming any more.
        self.set.drain(..at);
        if let Some(set) = self.set.front_mut()
            && !set.echoed
        {
            set.echoed = true;
            set.until = Some(set.until.map_or(now + ECHOES, |t| t.min(now + ECHOES)));
        }
        true
    }

    fn overtaken(&mut self, now: Instant) {
        for set in &mut self.set {
            set.until.get_or_insert(now + OVERTAKEN);
        }
    }
}

/// A pairing link that someone copies here lets its holder into this device.
/// It is for the one device it is meant for, not for all that are connected.
fn lets_in(content: &ClipboardContent) -> bool {
    [&content.text, &content.html]
        .into_iter()
        .flatten()
        .any(|text| link::is_in(text))
}

/// What is left of a copy after a system has had it: hashes of its forms, as
/// far as systems keep them.
struct Print {
    text: Option<Hash>,
    /// The HTML's own text. Looked at when a side has no plain text.
    html: Option<Hash>,
    /// The text again, with its spaces joined, to hold against HTML.
    words: Option<Hash>,
    png: Option<Picture>,
}

#[derive(PartialEq, Eq)]
struct Picture {
    hash: Hash,
    /// Width and height, as they stand in the file.
    size: Option<[u8; 8]>,
}

impl Print {
    fn of(content: &ClipboardContent) -> Self {
        let text = content.text.as_deref().map(plain);
        let text = text.filter(|text| !text.is_empty());
        let html = content.html.as_deref().filter(|html| !html.is_empty());
        let png = content.png.as_deref().filter(|png| !png.is_empty());
        Self {
            words: text.as_deref().map(|text| hash(&joined(text))),
            text: text.as_deref().map(hash),
            html: html.map(|html| hash(&joined(&without_tags(html)))),
            png: png.map(|png| Picture {
                hash: blake3::hash(png),
                size: png.get(16..24).and_then(|size| size.try_into().ok()),
            }),
        }
    }

    fn is_empty(&self) -> bool {
        self.text.is_none() && self.html.is_none() && self.png.is_none()
    }

    /// Whether `seen` is this, as a system would hand it back. The first
    /// form that both have decides.
    fn matches(&self, seen: &Self, recent: bool) -> bool {
        if let (Some(ours), Some(theirs)) = (&self.text, &seen.text) {
            return ours == theirs;
        }
        if let (Some(ours), Some(theirs)) = (&self.png, &seen.png) {
            return ours.hash == theirs.hash
                || (recent && ours.size.is_some() && ours.size == theirs.size);
        }
        let ours = self.words.or(self.html);
        ours.is_some() && ours == seen.words.or(seen.html)
    }
}

/// Windows ends lines with \r\n, and some programs add a line or a NUL at the
/// end.
fn plain(text: &str) -> String {
    let text = text.trim_end_matches(['\0', '\r', '\n']);
    text.replace("\r\n", "\n").replace('\r', "\n")
}

fn joined(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Good enough to know a text again, not to show it.
fn without_tags(html: &str) -> String {
    let mut text = String::new();
    let mut rest = html;
    while let Some((before, tag)) = rest.split_once('<') {
        text.push_str(before);
        rest = tag.split_once('>').map_or("", |(_, after)| after);
    }
    text.push_str(rest);
    text
}

fn hash(text: &str) -> Hash {
    blake3::hash(text.as_bytes())
}

fn hash_all(content: &ClipboardContent) -> Hash {
    let mut hasher = blake3::Hasher::new();
    let forms = [
        content.text.as_deref().map(str::as_bytes),
        content.html.as_deref().map(str::as_bytes),
        content.png.as_deref(),
    ];
    for form in forms {
        // A missing form isn't the same as an empty one.
        let len = form.map_or(u64::MAX, |bytes| bytes.len() as u64);
        hasher.update(&len.to_le_bytes());
        hasher.update(form.unwrap_or_default());
    }
    hasher.finalize()
}

/// As much as fits, the text first. Without its text a copy isn't the same
/// any more, so a text that is too long keeps everything here.
fn fitting(content: ClipboardContent, max_bytes: usize) -> Option<ClipboardContent> {
    let mut left = max_bytes;
    let mut fits = |len: usize| {
        let fits = len <= left;
        if fits {
            left -= len;
        }
        fits
    };
    if content.text.as_ref().is_some_and(|text| !fits(text.len())) {
        return None;
    }
    let content = ClipboardContent {
        text: content.text.filter(|text| !text.is_empty()),
        html: content.html.filter(|h| !h.is_empty() && fits(h.len())),
        png: content.png.filter(|p| !p.is_empty() && fits(p.len())),
    };
    (!content.is_empty()).then_some(content)
}

/// Sends one copy. The caller ends the stream.
pub(crate) async fn send_content<W: AsyncWrite + Unpin + Send>(
    to: &mut W,
    content: &ClipboardContent,
    max_bytes: usize,
) -> Result<()> {
    if content.size() > max_bytes {
        return Err(too_large());
    }
    write_message(to, content, max_bytes.saturating_add(OVERHEAD)).await
}

/// Reads one copy. Its size is checked before memory is set aside for it.
pub(crate) async fn receive_content<R: AsyncRead + Unpin + Send>(
    from: &mut R,
    max_bytes: usize,
) -> Result<ClipboardContent> {
    let limit = max_bytes.saturating_add(OVERHEAD);
    let content: ClipboardContent = read_message(from, limit).await?;
    if content.size() > max_bytes {
        return Err(too_large());
    }
    if content.is_empty() {
        return Err(Error::Network(String::from("the copy is empty")));
    }
    let picture = content.png.as_ref();
    if picture.is_some_and(|png| !png.starts_with(&PNG_SIGNATURE)) {
        return Err(Error::Network(String::from("the copied picture is no PNG")));
    }
    Ok(content)
}

fn too_large() -> Error {
    Error::Network(String::from("the copy is larger than allowed"))
}

#[cfg(test)]
#[path = "clipboard_tests.rs"]
mod tests;
