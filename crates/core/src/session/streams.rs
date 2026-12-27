use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use farhand_proto::{EndReason, FrameError, StreamKind};
use iroh::endpoint::{RecvStream, SendStream};
use serde::Serialize;
use tokio::sync::mpsc;

use super::Session;
use crate::shared::Shared;
use crate::wire::{self, read_message, write_message};
use crate::{folders, sync, transfers};

/// A stream has to say what it is for by then.
pub(crate) const PROMPT: Duration = Duration::from_secs(5);

/// The next stream that the other side opened, in the order it opened them,
/// and what it is for. The error is how the session ends.
///
/// The number of streams open at once has a limit, which QUIC sees to.
pub(crate) async fn next_one_way(session: &Session) -> Result<(StreamKind, RecvStream), EndReason> {
    loop {
        let mut stream = match session.conn.accept_uni().await {
            Ok(stream) => stream,
            Err(error) => return Err(wire::end_reason(&error)),
        };
        if let Some(kind) = kind(&mut stream).await? {
            return Ok((kind, stream));
        }
    }
}

/// Files, and looking for them, are what streams in both directions are for.
pub(crate) async fn two_way(shared: &Arc<Shared>, session: &Arc<Session>) -> EndReason {
    loop {
        let (send, mut recv) = match session.conn.accept_bi().await {
            Ok(streams) => streams,
            Err(error) => return wire::end_reason(&error),
        };
        match kind(&mut recv).await {
            Ok(Some(StreamKind::File)) => {
                let (shared, session) = (Arc::clone(shared), Arc::clone(session));
                tokio::spawn(async move {
                    transfers::receive(&shared, &session, send, recv).await;
                });
            }
            Ok(Some(StreamKind::Folder)) => {
                let (shared, session) = (Arc::clone(shared), Arc::clone(session));
                tokio::spawn(async move {
                    folders::serve(&shared, &session, send, recv).await;
                });
            }
            Ok(Some(
                StreamKind::Input
                | StreamKind::Audio
                | StreamKind::Video
                | StreamKind::Clipboard
                | StreamKind::CopiedFiles,
            )) => return EndReason::Failed,
            Ok(None) => {}
            Err(reason) => return reason,
        }
    }
}

/// `None` for a stream that was given up before it said anything.
async fn kind(stream: &mut RecvStream) -> Result<Option<StreamKind>, EndReason> {
    match tokio::time::timeout(PROMPT, read_message(stream)).await {
        Ok(Ok(kind)) => Ok(Some(kind)),
        Ok(Err(FrameError::Io(_))) => Ok(None),
        Ok(Err(FrameError::TooLarge(_) | FrameError::Malformed(_))) | Err(_) => {
            Err(EndReason::Failed)
        }
    }
}

/// A copy, of either kind.
pub(crate) fn copy(shared: &Arc<Shared>, session: &Arc<Session>, stream: RecvStream, files: bool) {
    // Here and not in the task, as of two tasks the second may run first.
    let number = session.copies.fetch_add(1, Ordering::Relaxed) + 1;
    let (shared, session) = (Arc::clone(shared), Arc::clone(session));
    tokio::spawn(async move { sync::receive(&shared, &session, stream, files, number).await });
}

/// Writes the control stream. After the last message it returns once that
/// one has arrived.
pub(super) async fn write_control<T: Serialize>(
    mut to: SendStream,
    mut messages: mpsc::Receiver<T>,
    is_last: fn(&T) -> bool,
) {
    while let Some(message) = messages.recv().await {
        if write_message(&mut to, &message).await.is_err() {
            return;
        }
        if is_last(&message) {
            let _ = to.finish();
            let _ = to.stopped().await;
            return;
        }
    }
}
