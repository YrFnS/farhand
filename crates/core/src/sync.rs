//! Keeps the clipboards of two devices in a session the same.
//!
//! A copy goes from one device to the other only when both have the setting
//! on and each lets the other at its clipboard.

use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

use farhand_platform::{Clipboard, Copied};
use farhand_proto::{ClipboardContent, EndReason, StreamKind};
use iroh::endpoint::{RecvStream, SendStream, VarInt};
use tokio::sync::Mutex;

use crate::clipboard::{ClipboardGuard, receive_content, send_content};
use crate::files::{self, Outgoing};
use crate::session::Session;
use crate::shared::Shared;
use crate::util::lock;
use crate::wire::{COPY_FAILED, COPY_REFUSED, give_up, open_uni};

pub(crate) struct Clipboards {
    guard: ClipboardGuard,
    watching: Mutex<Watching>,
    /// One copy is put on the clipboard at a time.
    setting: Mutex<()>,
    /// The files that were copied last. Systems report them more than once.
    files: std::sync::Mutex<Option<(Vec<PathBuf>, Instant)>>,
}

/// On its way to other devices.
pub(crate) enum Parcel {
    Content(ClipboardContent),
    Files(Vec<Outgoing>),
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

/// One copy of files that a system reports in several steps.
const ONE_COPY: Duration = Duration::from_millis(500);

/// A copy that takes longer than this is of no use any more.
const TIME: Duration = Duration::from_secs(120);

impl Clipboards {
    pub(crate) fn new() -> Self {
        Self {
            guard: ClipboardGuard::new(),
            watching: Mutex::new(Watching::No),
            setting: Mutex::new(()),
            files: std::sync::Mutex::new(None),
        }
    }
}

fn allowed(shared: &Shared, session: &Session) -> bool {
    session.rights.borrow().clipboard && shared.store.settings().sync_clipboard
}

/// Files need both rights: the clipboard isn't a way around the other one.
fn allows(shared: &Shared, session: &Session, files: bool) -> bool {
    allowed(shared, session) && (!files || session.rights.borrow().files)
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
fn copied(shared: &Weak<Shared>, copied: Copied) {
    let Some(shared) = shared.upgrade() else {
        return;
    };
    let copy = match copied {
        Copied::Content(content) => {
            let content = shared.clipboards.guard.outgoing(content, most(&shared));
            content.map(Parcel::Content)
        }
        Copied::Files(paths) => files_to_send(&shared, paths).map(Parcel::Files),
    };
    let Some(copy) = copy.map(Arc::new) else {
        return;
    };
    let files = matches!(*copy, Parcel::Files(_));
    for session in shared.sessions.all() {
        if session.is_open() && allows(&shared, &session, files) {
            session.copy.send_replace(Some(Arc::clone(&copy)));
        }
    }
}

fn files_to_send(shared: &Shared, paths: Vec<PathBuf>) -> Option<Vec<Outgoing>> {
    if files::came_here(shared.store.folder(), &paths) {
        return None;
    }
    let before = lock(&shared.clipboards.files).replace((paths.clone(), Instant::now()));
    if before.is_some_and(|(before, at)| before == paths && at.elapsed() < ONE_COPY) {
        return None;
    }
    files::sendable(&paths, most(shared) as u64)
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
        let copy = copies.borrow_and_update().clone();
        let Some(copy) = copy else { continue };
        let kind = match *copy {
            Parcel::Content(_) => StreamKind::Clipboard,
            Parcel::Files(_) => StreamKind::CopiedFiles,
        };
        let files = kind == StreamKind::CopiedFiles;
        if !allows(shared, session, files) {
            continue;
        }
        let Ok(mut stream) = open_uni(&session.conn, kind).await else {
            // The connection is gone, and the session is about to notice.
            continue;
        };
        let sent = tokio::select! {
            biased;
            changed = copies.changed() => {
                newer = changed.is_ok();
                false
            }
            // A large one can be on its way for long.
            _ = rights.wait_for(|now| !now.clipboard || (files && !now.files)) => false,
            sent = write(&mut stream, &copy, most(shared)) => sent.is_ok(),
        };
        if !sent {
            give_up(&mut stream);
        }
    }
}

/// Returns when all of it is there. What was only written can wait here for
/// long on a slow line.
async fn write(stream: &mut SendStream, copy: &Parcel, most: usize) -> crate::Result<()> {
    match copy {
        Parcel::Content(content) => send_content(stream, content, most).await?,
        Parcel::Files(files) => files::send_copied(stream, files).await?,
    }
    let _ = stream.finish();
    // Whether the other device wanted it is its own business.
    let _ = stream.stopped().await;
    Ok(())
}

/// Takes a copy from the other device. `number` counts them in the order in
/// which they began to arrive.
pub(crate) async fn receive(
    shared: &Arc<Shared>,
    session: &Session,
    mut stream: RecvStream,
    files: bool,
    number: u64,
) {
    if let Err(why) = take(shared, session, &mut stream, files, number).await {
        // An error says that the other side gave up first.
        let _ = stream.stop(why);
    }
}

/// The error is what the other device hears.
async fn take(
    shared: &Arc<Shared>,
    session: &Session,
    stream: &mut RecvStream,
    files: bool,
    number: u64,
) -> Result<(), VarInt> {
    if !allows(shared, session, files) {
        return Err(COPY_REFUSED);
    }
    let clipboard = shared.backend.clipboard().ok_or(COPY_FAILED)?;
    let receiving = tokio::time::timeout(TIME, read(shared, stream, files));
    let mut rights = session.rights.subscribe();
    let content = tokio::select! {
        _ = rights.wait_for(|now| !now.clipboard || (files && !now.files)) => {
            return Err(COPY_REFUSED);
        }
        _ = session.over() => return Err(COPY_FAILED),
        content = receiving => match content {
            Ok(Ok(content)) => content,
            // It was too large, or a newer one took its place.
            Ok(Err(_)) | Err(_) => return Err(COPY_FAILED),
        },
    };
    let _setting = shared.clipboards.setting.lock().await;
    if !allows(shared, session, files) {
        return Err(COPY_REFUSED);
    }
    if session.copies.load(Ordering::Relaxed) != number {
        return Ok(());
    }
    if let Copied::Content(content) = &content {
        shared.clipboards.guard.incoming(content);
    }
    let set = tokio::task::spawn_blocking(move || put(&*clipboard, &content)).await;
    if let Ok(Err(error)) = set {
        shared.events.notice(format!(
            "A copy from another device didn't reach this one's clipboard: {error}"
        ));
        return Err(COPY_FAILED);
    }
    Ok(())
}

async fn read(shared: &Shared, stream: &mut RecvStream, files: bool) -> crate::Result<Copied> {
    let most = most(shared);
    if files {
        let folder = shared.store.folder();
        let files = files::receive_copied(stream, folder, most as u64).await?;
        Ok(Copied::Files(files))
    } else {
        receive_content(stream, most).await.map(Copied::Content)
    }
}

fn put(clipboard: &dyn Clipboard, copied: &Copied) -> farhand_platform::Result<()> {
    match copied {
        Copied::Content(content) => clipboard.set(content),
        Copied::Files(files) => clipboard.set_files(files),
    }
}
