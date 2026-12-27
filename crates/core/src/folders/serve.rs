use std::sync::Arc;
use std::sync::atomic::Ordering;

use farhand_proto::{FolderAnswer, FolderAsk, FolderEntry, FrameError, MAX_MESSAGE};
use iroh::endpoint::{RecvStream, SendStream};

use super::disk::Disk;
use super::size;
use crate::session::Session;
use crate::session::streams::PROMPT;
use crate::shared::Shared;
use crate::wire::{read_message, write_message};
use crate::{Error, Result, transfers};

/// A device that keeps asking for more than this doesn't mean well.
const MOST_WAITING: usize = 100_000;

/// Answers one question of a device that looks through the files here.
pub(crate) async fn serve(
    shared: &Arc<Shared>,
    session: &Session,
    mut send: SendStream,
    mut recv: RecvStream,
) {
    let answering = async {
        let Ok(Ok(ask)) = tokio::time::timeout(PROMPT, read_message(&mut recv)).await else {
            return;
        };
        let answered = match answer(shared, session, ask).await {
            Ok(answers) => write(&mut send, answers).await,
            Err(error) => {
                let reason = error.to_string();
                write_message(&mut send, &FolderAnswer::Refused(reason)).await
            }
        };
        if answered.is_ok() {
            let _ = send.finish();
        }
    };
    tokio::select! {
        () = answering => {}
        _ = session.over() => {}
    }
}

async fn answer(
    shared: &Arc<Shared>,
    session: &Session,
    ask: FolderAsk,
) -> Result<Vec<FolderAnswer>> {
    let allowed = || session.rights.borrow().browse;
    if !allowed() {
        return Ok(vec![FolderAnswer::NotAllowed]);
    }
    if !session.browsed.swap(true, Ordering::Relaxed) {
        let name = shared.store.device(session.device).map(|it| it.name);
        shared.events.notice(format!(
            "{} is looking through the files on this device.",
            name.as_deref().unwrap_or("Another device")
        ));
    }
    let backend = Arc::clone(&shared.backend);
    let data_dir = shared.store.folder().to_owned();
    let open = move || Disk::new(backend.places()?, &data_dir);
    match ask {
        FolderAsk::List(path) => {
            let listing = on_disk(move || open()?.list(&path)).await?;
            // It took a while.
            if !allowed() {
                return Ok(vec![FolderAnswer::NotAllowed]);
            }
            let mut answers = vec![FolderAnswer::Folder {
                path: listing.path,
                parent: listing.parent,
            }];
            answers.extend(parts(listing.entries).map(FolderAnswer::Entries));
            answers.push(FolderAnswer::End { cut: listing.cut });
            Ok(answers)
        }
        FolderAsk::Fetch(paths) => {
            if shared.transfers.waiting(session.device) > MOST_WAITING {
                return Err(Error::Refused(String::from(
                    "Too many files are waiting already. Try again when they are through.",
                )));
            }
            let files = on_disk(move || open()?.find(&paths)).await?;
            // It took a while.
            if !allowed() {
                return Ok(vec![FolderAnswer::NotAllowed]);
            }
            let sent = transfers::send(shared, session.device, files)?;
            let count = u32::try_from(sent.len()).unwrap_or(u32::MAX);
            Ok(vec![FolderAnswer::Coming(count)])
        }
    }
}

async fn on_disk<T: Send + 'static>(
    work: impl FnOnce() -> Result<T> + Send + 'static,
) -> Result<T> {
    tokio::task::spawn_blocking(work)
        .await
        .unwrap_or_else(|_| Err(Error::File(String::from("reading the disk failed"))))
}

async fn write(send: &mut SendStream, answers: Vec<FolderAnswer>) -> Result<(), FrameError> {
    for answer in answers {
        write_message(send, &answer).await?;
    }
    Ok(())
}

/// The entries in parts that each fit into a message.
fn parts(entries: Vec<FolderEntry>) -> impl Iterator<Item = Vec<FolderEntry>> {
    let mut entries = entries.into_iter().peekable();
    std::iter::from_fn(move || {
        let mut part = Vec::new();
        let mut room = MAX_MESSAGE / 2;
        while let Some(entry) = entries.next_if(|entry| part.is_empty() || size(entry) <= room) {
            room = room.saturating_sub(size(&entry));
            part.push(entry);
        }
        (!part.is_empty()).then_some(part)
    })
}

#[cfg(test)]
#[path = "serve_tests.rs"]
mod tests;
