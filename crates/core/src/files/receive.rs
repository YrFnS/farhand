use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};

use farhand_proto::{FileAnswer, FileOffer, FileOutcome, MAX_MESSAGE};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite};
use tokio::task::JoinHandle;

use super::names::SafePath;
use super::partial::Partial;
use super::wire::{broken, read_message, write_message};
use super::{CHUNK, blocking, hash_up_to, place};
use crate::{Error, Result};

/// Left free on the disk: a full one breaks other programs.
const SPARE_ROOM: u64 = 32 * 1024 * 1024;

/// Below this, bytes wait for more before they go to the disk. It is also
/// about what a transfer that is dropped loses.
const FEW: usize = 64 * 1024;

/// Takes one offered file and says where it is now.
///
/// `on_offer` is called once the offer's name is known to be safe, and
/// `progress` with the bytes that are here, those of an earlier try too.
/// Dropping the future stops it and keeps what arrived for the next try. The
/// caller ends both streams, and gives the last answer time to leave.
pub(crate) async fn receive_file<W, R>(
    folder: &Path,
    to: &mut W,
    from: &mut R,
    on_offer: &mut (dyn FnMut(&FileOffer) + Send),
    progress: &mut (dyn FnMut(u64) + Send),
) -> Result<PathBuf>
where
    W: AsyncWrite + Unpin + Send,
    R: AsyncRead + Unpin + Send,
{
    let offer: FileOffer = read_message(from, MAX_MESSAGE).await?;
    let path = match SafePath::parse(&offer.path) {
        Ok(path) => path,
        Err(flaw) => {
            answer(to, FileAnswer::Refused).await?;
            return Err(Error::File(format!("a file was refused: {flaw}")));
        }
    };
    on_offer(&offer);
    let storage = |source| Error::Storage {
        path: folder.display().to_string(),
        source,
    };

    let ready = match prepare(folder, &path, &offer).await {
        Ok(ready) => ready,
        Err(e) if e.kind() == io::ErrorKind::StorageFull => Ready::NoSpace,
        Err(e) => {
            answer(to, FileAnswer::Refused).await?;
            return Err(storage(e));
        }
    };
    let (partial, start) = match ready {
        Ready::Go(partial, start) => (partial, start),
        Ready::Have(kept) => {
            answer(to, FileAnswer::Have).await?;
            progress(offer.size);
            return Ok(kept);
        }
        Ready::NoSpace => {
            answer(to, FileAnswer::NoSpace).await?;
            return Err(Error::File(format!("there is no room for {}", path.name)));
        }
    };
    answer(to, FileAnswer::From(start)).await?;
    progress(start);

    let partial = match take_bytes(from, partial, start, offer.size, progress).await {
        Ok(partial) => partial,
        Err(Stopped::Network(e)) => return Err(e),
        Err(Stopped::Disk(e)) => {
            failed(to, &e).await;
            return Err(storage(e));
        }
    };
    if !partial.is(&offer) {
        let _ = blocking(move || partial.discard()).await;
        let _ = write_message(to, &FileOutcome::Damaged, MAX_MESSAGE).await;
        return Err(Error::File(format!(
            "{} arrived damaged and wasn't kept",
            path.name
        )));
    }
    let root = folder.to_owned();
    match blocking(move || partial.keep(&root, &path)).await.flatten() {
        Ok(kept) => {
            // It is here, whether or not the other side hears of it. If not,
            // it tries again and is told `Have`.
            let _ = write_message(to, &FileOutcome::Saved, MAX_MESSAGE).await;
            Ok(kept)
        }
        Err(e) => {
            failed(to, &e).await;
            Err(storage(e))
        }
    }
}

async fn answer<W: AsyncWrite + Unpin + Send>(to: &mut W, answer: FileAnswer) -> Result<()> {
    write_message(to, &answer, MAX_MESSAGE).await
}

/// Tells the sender what went wrong, without this device's paths.
async fn failed<W: AsyncWrite + Unpin + Send>(to: &mut W, error: &io::Error) {
    let outcome = FileOutcome::Failed(error.kind().to_string());
    let _ = write_message(to, &outcome, MAX_MESSAGE).await;
}

enum Ready {
    /// Bytes are wanted from this one on.
    Go(Partial, u64),
    Have(PathBuf),
    NoSpace,
}

async fn prepare(folder: &Path, path: &SafePath, offer: &FileOffer) -> io::Result<Ready> {
    if let Some(kept) = already_here(folder, path, offer).await? {
        return Ok(Ready::Have(kept));
    }
    let (root, wanted) = (folder.to_owned(), offer.clone());
    let (partial, len, room) = blocking(move || {
        fs::create_dir_all(&root)?;
        let (partial, len) = Partial::open(&root, &wanted)?;
        // A system that can't say how much room there is gets to try.
        let room = fs4::available_space(&root).unwrap_or(u64::MAX);
        io::Result::Ok((partial, len, room))
    })
    .await??;
    if (offer.size - len).saturating_add(SPARE_ROOM) > room {
        if len == 0 {
            blocking(move || partial.discard()).await?;
        }
        return Ok(Ready::NoSpace);
    }
    if len == 0 {
        return Ok(Ready::Go(partial, 0));
    }
    let (_, hasher) = hash_up_to(partial.reader()?, len).await?;
    let start = hasher.count();
    let partial = blocking(move || {
        let mut partial = partial;
        partial.carry_on(hasher).map(|()| partial)
    })
    .await??;
    Ok(Ready::Go(partial, start))
}

/// The same file under the same name, from an earlier try whose answer was
/// lost, or sent twice.
async fn already_here(
    folder: &Path,
    path: &SafePath,
    offer: &FileOffer,
) -> io::Result<Option<PathBuf>> {
    let (root, path, size) = (folder.to_owned(), path.clone(), offer.size);
    let found = blocking(move || place::lookalikes(&root, &path, size)).await??;
    for candidate in found {
        let opening = candidate.clone();
        // One that can't be read isn't known to be the same.
        let Ok(file) = blocking(move || File::open(opening)).await? else {
            continue;
        };
        if let Ok((_, hasher)) = hash_up_to(file, size).await
            && hasher.finalize() == offer.hash
        {
            return Ok(Some(candidate));
        }
    }
    Ok(None)
}

enum Stopped {
    Network(Error),
    Disk(io::Error),
}

type Writing = JoinHandle<io::Result<(Partial, Vec<u8>)>>;

/// Reads the rest of the file and nothing after it. One buffer fills while
/// the other is hashed and written.
async fn take_bytes<R: AsyncRead + Unpin + Send>(
    from: &mut R,
    partial: Partial,
    start: u64,
    size: u64,
    progress: &mut (dyn FnMut(u64) + Send),
) -> Result<Partial, Stopped> {
    let mut got = start;
    let chunk = usize::try_from(size - start).map_or(CHUNK, |left| left.min(CHUNK));
    let mut filling = Vec::with_capacity(chunk);
    let mut writing = write(partial, Vec::new());
    let mut lost = None;
    while got < size {
        let most = (size - got).min((CHUNK - filling.len()) as u64);
        let read = (&mut *from).take(most).read_buf(&mut filling).await;
        match read {
            Ok(0) => {
                lost = Some(broken(io::Error::from(io::ErrorKind::UnexpectedEof)));
                break;
            }
            Ok(n) => got += n as u64,
            Err(e) => {
                lost = Some(broken(e));
                break;
            }
        }
        progress(got);
        if filling.len() == CHUNK || (filling.len() >= FEW && writing.is_finished()) {
            let (partial, mut empty) = finished(writing).await?;
            empty.clear();
            empty.reserve(chunk);
            writing = write(partial, std::mem::replace(&mut filling, empty));
        }
    }
    // Also after a break: the next try then starts right where this ended.
    let (partial, _) = finished(writing).await?;
    let (partial, _) = finished(write(partial, filling)).await?;
    lost.map_or(Ok(partial), |e| Err(Stopped::Network(e)))
}

fn write(mut partial: Partial, bytes: Vec<u8>) -> Writing {
    tokio::task::spawn_blocking(move || match partial.append(&bytes) {
        Ok(()) => Ok((partial, bytes)),
        Err(e) => {
            if e.kind() == io::ErrorKind::StorageFull {
                partial.discard();
            }
            Err(e)
        }
    })
}

async fn finished(writing: Writing) -> Result<(Partial, Vec<u8>), Stopped> {
    writing
        .await
        .map_err(io::Error::other)
        .flatten()
        .map_err(Stopped::Disk)
}

#[cfg(test)]
#[path = "receive_tests.rs"]
mod tests;
