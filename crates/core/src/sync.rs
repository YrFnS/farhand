//! Keeps the clipboards of two devices in a session the same.
//!
//! A copy goes from one device to the other only when both have the setting
//! on and each lets the other at its clipboard.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Weak};
use std::time::Duration;

use farhand_proto::{ClipboardContent, EndReason, StreamKind};
use iroh::endpoint::RecvStream;
use tokio::sync::Mutex;

use crate::clipboard::{ClipboardGuard, receive_content, send_content};
use crate::session::Session;
use crate::shared::Shared;
use crate::wire::{give_up, open_uni};

pub(crate) struct Clipboards {
    guard: ClipboardGuard,
    watching: AtomicBool,
    /// One copy is put on the clipboard at a time.
    setting: Mutex<()>,
}

/// A copy that takes longer than this is of no use any more.
const TIME: Duration = Duration::from_secs(120);

impl Clipboards {
    pub(crate) fn new() -> Self {
        Self {
            guard: ClipboardGuard::new(),
            watching: AtomicBool::new(false),
            setting: Mutex::new(()),
        }
    }
}

fn allowed(shared: &Shared, session: &Session) -> bool {
    session.rights.borrow().clipboard && shared.store.settings().sync_clipboard
}

fn most(shared: &Shared) -> usize {
    usize::try_from(shared.store.settings().clipboard_max_bytes).unwrap_or(usize::MAX)
}

/// Starts listening for copies with the first session, and not before: some
/// systems ask the person for it.
async fn watch(shared: &Arc<Shared>) {
    if shared.clipboards.watching.swap(true, Ordering::Relaxed) {
        return;
    }
    let Some(clipboard) = shared.backend.clipboard() else {
        return;
    };
    // The system keeps this function, and must not keep the node alive.
    let weak = Arc::downgrade(shared);
    let watching = tokio::task::spawn_blocking(move || {
        clipboard.watch(Box::new(move |content| copied(&weak, content)))
    });
    if let Ok(Err(error)) = watching.await {
        shared.events.notice(format!(
            "What is copied here won't reach other devices: {error}"
        ));
    }
}

/// Someone copied something on this device.
fn copied(shared: &Weak<Shared>, content: ClipboardContent) {
    let Some(shared) = shared.upgrade() else {
        return;
    };
    let Some(content) = shared.clipboards.guard.outgoing(content, most(&shared)) else {
        return;
    };
    let content = Arc::new(content);
    for session in shared.sessions.all() {
        if session.is_open() && allowed(&shared, &session) {
            session.copy.send_replace(Some(Arc::clone(&content)));
        }
    }
}

/// Sends copies made here for as long as the session lasts, always the
/// newest. It never returns.
pub(crate) async fn send(shared: &Arc<Shared>, session: &Session) -> EndReason {
    let mut copies = session.copy.subscribe();
    // One may have been made since the session opened.
    copies.mark_changed();
    let mut rights = session.rights.subscribe();
    let _ = rights.wait_for(|rights| rights.clipboard).await;
    watch(shared).await;
    let mut newer = false;
    loop {
        if !newer && copies.changed().await.is_err() {
            return std::future::pending().await;
        }
        newer = false;
        let content = copies.borrow_and_update().clone();
        let Some(content) = content.filter(|_| allowed(shared, session)) else {
            continue;
        };
        let Ok(mut stream) = open_uni(&session.conn, StreamKind::Clipboard).await else {
            // The connection is gone, and the session is about to notice.
            continue;
        };
        let sent = tokio::select! {
            biased;
            changed = copies.changed() => {
                newer = changed.is_ok();
                false
            }
            sent = send_content(&mut stream, &content, most(shared)) => sent.is_ok(),
        };
        if sent {
            let _ = stream.finish();
        } else {
            give_up(&mut stream);
        }
    }
}

/// Takes a copy from the other device.
pub(crate) async fn receive(shared: &Arc<Shared>, session: &Session, mut stream: RecvStream) {
    let number = session.copies.fetch_add(1, Ordering::Relaxed) + 1;
    if !allowed(shared, session) {
        return;
    }
    let Some(clipboard) = shared.backend.clipboard() else {
        return;
    };
    let receiving = tokio::time::timeout(TIME, receive_content(&mut stream, most(shared)));
    let content = tokio::select! {
        _ = session.over() => return,
        content = receiving => match content {
            Ok(Ok(content)) => content,
            // It was too large, or a newer one took its place.
            Ok(Err(_)) | Err(_) => return,
        },
    };
    let _setting = shared.clipboards.setting.lock().await;
    if session.copies.load(Ordering::Relaxed) != number || !allowed(shared, session) {
        return;
    }
    shared.clipboards.guard.incoming(&content);
    let set = tokio::task::spawn_blocking(move || clipboard.set(&content)).await;
    if let Ok(Err(error)) = set {
        shared.events.notice(format!(
            "A copy from another device didn't reach this one's clipboard: {error}"
        ));
    }
}
