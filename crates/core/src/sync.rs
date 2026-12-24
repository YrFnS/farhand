//! Keeps the clipboards of two devices in a session the same.
//!
//! A copy goes from one device to the other only when both have the setting
//! on and each lets the other at its clipboard.

use std::sync::atomic::Ordering;
use std::sync::{Arc, Weak};
use std::time::Duration;

use farhand_proto::{ClipboardContent, EndReason, StreamKind};
use iroh::endpoint::{RecvStream, VarInt};
use tokio::sync::Mutex;

use crate::clipboard::{ClipboardGuard, receive_content, send_content};
use crate::session::Session;
use crate::shared::Shared;
use crate::wire::{COPY_FAILED, COPY_REFUSED, give_up, open_uni};

pub(crate) struct Clipboards {
    guard: ClipboardGuard,
    watching: Mutex<Watching>,
    /// One copy is put on the clipboard at a time.
    setting: Mutex<()>,
}

/// Whether the system tells of copies made here.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Watching {
    No,
    /// Not yet, and the person knows.
    Failed,
    Yes,
}

/// A clipboard that couldn't be reached is tried again after this long.
const TRY_AGAIN: Duration = Duration::from_secs(5);

/// A copy that takes longer than this is of no use any more.
const TIME: Duration = Duration::from_secs(120);

impl Clipboards {
    pub(crate) fn new() -> Self {
        Self {
            guard: ClipboardGuard::new(),
            watching: Mutex::new(Watching::No),
            setting: Mutex::new(()),
        }
    }
}

fn allowed(shared: &Shared, session: &Session) -> bool {
    session.rights.borrow().clipboard && shared.store.settings().sync_clipboard
}

pub(crate) fn most(shared: &Shared) -> usize {
    usize::try_from(shared.store.settings().clipboard_max_bytes).unwrap_or(usize::MAX)
}

/// Starts listening for copies with the first session, and not before: some
/// systems ask the person for it. Returns whether it does. A failure is said
/// once, and the next call tries again.
async fn watch(shared: &Arc<Shared>) -> bool {
    let mut watching = shared.clipboards.watching.lock().await;
    if *watching == Watching::Yes {
        return true;
    }
    let started = match shared.backend.clipboard() {
        Some(clipboard) => {
            // The system keeps this function, and must not keep the node
            // alive.
            let weak = Arc::downgrade(shared);
            let watching = tokio::task::spawn_blocking(move || {
                clipboard.watch(Box::new(move |content| copied(&weak, content)))
            });
            watching
                .await
                .unwrap_or_else(|error| Err(farhand_platform::Error::Failed(error.to_string())))
        }
        None => Err(farhand_platform::Error::Lost(
            "this device's clipboard can't be reached".into(),
        )),
    };
    let Err(error) = started else {
        *watching = Watching::Yes;
        return true;
    };
    // Who doesn't share copies has nothing to know.
    if !shared.store.settings().sync_clipboard {
        return false;
    }
    if *watching == Watching::No {
        shared.events.notice(format!(
            "What is copied here won't reach other devices for now: {error}"
        ));
    }
    *watching = Watching::Failed;
    false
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
    let mut watched = watch(shared).await;
    let mut newer = false;
    loop {
        if !newer {
            tokio::select! {
                changed = copies.changed() => if changed.is_err() {
                    return std::future::pending().await;
                },
                () = tokio::time::sleep(TRY_AGAIN), if !watched => {
                    watched = watch(shared).await;
                    continue;
                }
            }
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

/// Takes a copy from the other device. `number` counts them in the order in
/// which they began to arrive.
pub(crate) async fn receive(
    shared: &Arc<Shared>,
    session: &Session,
    mut stream: RecvStream,
    number: u64,
) {
    if let Err(why) = take(shared, session, &mut stream, number).await {
        // An error says that the other side gave up first.
        let _ = stream.stop(why);
    }
}

/// The error is what the other device hears.
async fn take(
    shared: &Arc<Shared>,
    session: &Session,
    stream: &mut RecvStream,
    number: u64,
) -> Result<(), VarInt> {
    if !allowed(shared, session) {
        return Err(COPY_REFUSED);
    }
    let clipboard = shared.backend.clipboard().ok_or(COPY_FAILED)?;
    let receiving = tokio::time::timeout(TIME, receive_content(stream, most(shared)));
    let content = tokio::select! {
        _ = session.over() => return Err(COPY_FAILED),
        content = receiving => match content {
            Ok(Ok(content)) => content,
            // It was too large, or a newer one took its place.
            Ok(Err(_)) | Err(_) => return Err(COPY_FAILED),
        },
    };
    let _setting = shared.clipboards.setting.lock().await;
    if !allowed(shared, session) {
        return Err(COPY_REFUSED);
    }
    if session.copies.load(Ordering::Relaxed) != number {
        return Ok(());
    }
    shared.clipboards.guard.incoming(&content);
    let set = tokio::task::spawn_blocking(move || clipboard.set(&content)).await;
    if let Ok(Err(error)) = set {
        shared.events.notice(format!(
            "A copy from another device didn't reach this one's clipboard: {error}"
        ));
        return Err(COPY_FAILED);
    }
    Ok(())
}
