use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;
use std::time::SystemTime;

use farhand_proto::{FileAnswer, FileOffer, FileOutcome, MAX_MESSAGE};
use tokio::io::{AsyncRead, AsyncWrite, AsyncWriteExt};

use super::wire::{broken, read_message, write_message};
use super::{CHUNK, Fence, Outgoing, blocking, hash_up_to};
use crate::{Error, Result};

/// Offers one file and sends what the other device lacks of it.
///
/// `progress` gets the bytes that are over there or on their way, those of
/// an earlier try too. Dropping the future stops it; sending the same file
/// again carries on. The caller ends both streams.
pub(crate) async fn send_file<W, R>(
    file: &Outgoing,
    to: &mut W,
    from: &mut R,
    progress: &mut (dyn FnMut(u64) + Send),
) -> Result<()>
where
    W: AsyncWrite + Unpin + Send,
    R: AsyncRead + Unpin + Send,
{
    let storage = |source| Error::Storage {
        path: file.path.display().to_string(),
        source,
    };
    let (path, fence) = (file.path.clone(), file.fence.clone());
    let mut source = blocking(move || Source::open(&path, fence.as_deref()))
        .await
        .flatten()
        .map_err(storage)?;
    let hasher;
    (source.file, hasher) = hash_up_to(source.file, source.size)
        .await
        .map_err(storage)?;
    if hasher.count() != source.size {
        return Err(changed(file));
    }
    let size = source.size;
    let hash = *hasher.finalize().as_bytes();
    let offer = FileOffer {
        transfer: transfer_id(file, &hash),
        path: file.relative.clone(),
        size,
        hash,
    };
    write_message(to, &offer, MAX_MESSAGE).await?;
    let start = match read_message(from, MAX_MESSAGE).await? {
        FileAnswer::From(start) if start <= size => start,
        FileAnswer::From(_) => {
            return Err(Error::File(String::from(
                "the other device's answer makes no sense",
            )));
        }
        FileAnswer::Have => {
            progress(size);
            return Ok(());
        }
        FileAnswer::Refused => {
            return Err(Error::File(format!(
                "the other device refused {}",
                file.relative
            )));
        }
        FileAnswer::NoSpace => {
            return Err(Error::File(format!(
                "the other device has no room for {}",
                file.relative
            )));
        }
    };
    progress(start);

    source.left = size - start;
    let source = blocking(move || source.skip_to(start).map(|()| source))
        .await
        .flatten()
        .map_err(storage)?;
    // The other device may give up half way, and says why.
    let outcome = read_message::<FileOutcome, R>(from, MAX_MESSAGE);
    tokio::pin!(outcome);
    let sent = {
        let sending = send_bytes(source, to, start, progress);
        tokio::pin!(sending);
        tokio::select! {
            biased;
            sent = &mut sending => sent,
            early = &mut outcome => return judge(file, early?),
        }
    };
    match sent {
        Ok(()) => judge(file, outcome.await?),
        // Its answer may have come in just before it closed the stream.
        Err(Stopped::Network(e)) => judge(file, outcome.await.map_err(|_| e)?),
        Err(Stopped::Changed) => Err(changed(file)),
        Err(Stopped::Disk(e)) => Err(storage(e)),
    }
}

fn judge(file: &Outgoing, outcome: FileOutcome) -> Result<()> {
    match outcome {
        FileOutcome::Saved => Ok(()),
        FileOutcome::Damaged => Err(Error::File(format!(
            "{} arrived damaged; send it again",
            file.relative
        ))),
        FileOutcome::Failed(why) => {
            // The other device's words: one short line of them.
            let why: String = why.chars().filter(|c| !c.is_control()).take(200).collect();
            Err(Error::File(format!(
                "the other device couldn't save {}: {why}",
                file.relative
            )))
        }
    }
}

fn changed(file: &Outgoing) -> Error {
    Error::File(format!(
        "{} changed while it was being sent; send it again",
        file.relative
    ))
}

/// The same for the same file, so that a second try finds what the first
/// one brought over. The path itself stays here.
fn transfer_id(file: &Outgoing, hash: &[u8; 32]) -> [u8; 16] {
    let mut id = blake3::Hasher::new_derive_key("farhand 2026-12-22 transfer id");
    let path = std::path::absolute(&file.path).unwrap_or_else(|_| file.path.clone());
    for part in [
        path.as_os_str().as_encoded_bytes(),
        file.relative.as_bytes(),
        hash,
    ] {
        id.update(&(part.len() as u64).to_le_bytes());
        id.update(part);
    }
    let mut short = [0; 16];
    id.finalize_xof().fill(&mut short);
    short
}

pub(super) enum Stopped {
    Network(Error),
    Changed,
    Disk(io::Error),
}

/// Writes one chunk to the network while the next is read from the disk.
pub(super) async fn send_bytes<W: AsyncWrite + Unpin + Send>(
    source: Source,
    to: &mut W,
    start: u64,
    progress: &mut (dyn FnMut(u64) + Send),
) -> Result<(), Stopped> {
    let read = |mut source: Source, mut buffer: Vec<u8>| {
        tokio::task::spawn_blocking(move || {
            source.fill(&mut buffer)?;
            Ok((source, buffer))
        })
    };
    let mut sent = start;
    let mut spare = Vec::new();
    let mut reading = read(source, Vec::new());
    loop {
        let (source, chunk) = reading
            .await
            .map_err(|e| Stopped::Disk(io::Error::other(e)))
            .flatten()?;
        if chunk.is_empty() {
            break;
        }
        reading = read(source, spare);
        let mut rest = chunk.as_slice();
        while !rest.is_empty() {
            let n = to
                .write(rest)
                .await
                .and_then(|n| match n {
                    0 => Err(io::Error::from(io::ErrorKind::WriteZero)),
                    n => Ok(n),
                })
                .map_err(|e| Stopped::Network(broken(e)))?;
            rest = &rest[n..];
            sent += n as u64;
            progress(sent);
        }
        spare = chunk;
    }
    to.flush().await.map_err(|e| Stopped::Network(broken(e)))
}

/// The file being sent, and how it was when it was opened.
pub(super) struct Source {
    file: File,
    pub(super) size: u64,
    modified: Option<SystemTime>,
    left: u64,
}

impl Source {
    pub(super) fn open(path: &Path, fence: Option<&Fence>) -> io::Result<Self> {
        // Opening a pipe would wait for its other end.
        if !fs::metadata(path)?.is_file() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "it isn't a file any more",
            ));
        }
        let file = match fence {
            Some(fence) => fence.open(path)?,
            None => File::open(path)?,
        };
        let info = file.metadata()?;
        Ok(Self {
            size: info.len(),
            modified: info.modified().ok(),
            left: info.len(),
            file,
        })
    }

    fn skip_to(&mut self, start: u64) -> io::Result<()> {
        self.file.seek(SeekFrom::Start(start)).map(drop)
    }

    /// The next bytes, none at the end. Looks for changes each time, so that
    /// a changed file never arrives whole.
    fn fill(&mut self, buffer: &mut Vec<u8>) -> Result<(), Stopped> {
        buffer.clear();
        let most = self.left.min(CHUNK as u64);
        buffer.reserve_exact(usize::try_from(most).unwrap_or(CHUNK));
        let n = Read::by_ref(&mut self.file)
            .take(most)
            .read_to_end(buffer)
            .map_err(Stopped::Disk)?;
        let info = self.file.metadata().map_err(Stopped::Disk)?;
        if n as u64 != most || info.len() != self.size || info.modified().ok() != self.modified {
            return Err(Stopped::Changed);
        }
        self.left -= n as u64;
        Ok(())
    }
}

#[cfg(test)]
#[path = "send_tests.rs"]
mod tests;
