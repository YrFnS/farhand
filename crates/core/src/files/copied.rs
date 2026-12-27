//! Copied files, which go over in one piece and wait in a folder of their own
//! until they are pasted. They are few and small, as they go without anyone
//! asking for them. The rest is for a transfer.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use farhand_proto::{CopiedFile, CopiedFiles, MAX_MESSAGE};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite};

use super::collect::collect_up_to;
use super::names::SafePath;
use super::send::{Source, Stopped, send_bytes};
use super::wire::{broken, read_message, write_message};
use super::{CHUNK, Outgoing, blocking, place};
use crate::{Error, Result};

const MOST_FILES: usize = 1000;

/// In the app's own folder.
const FOLDER: &str = "copied";
/// While a file is still coming. It lies beside the folder of those that are
/// here, as they can have any name.
const PART: &str = "part";
const WHOLE: &str = "files";

/// What is sent of these. `None` when that is nothing, too much, or can't be
/// read.
pub(crate) fn sendable(paths: &[PathBuf], most: u64) -> Option<Vec<Outgoing>> {
    let files = collect_up_to(paths, MOST_FILES, None).ok()?;
    (total(files.iter().map(|file| file.size))? <= most).then_some(files)
}

fn total(mut sizes: impl Iterator<Item = u64>) -> Option<u64> {
    sizes.try_fold(0_u64, u64::checked_add)
}

/// Whether these came from another device.
pub(crate) fn came_here(data: &Path, paths: &[PathBuf]) -> bool {
    let folder = data.join(FOLDER);
    paths.iter().any(|path| path.starts_with(&folder))
}

/// The caller ends the stream.
pub(crate) async fn send_copied<W: AsyncWrite + Unpin + Send>(
    to: &mut W,
    files: &[Outgoing],
) -> Result<()> {
    let list = files.iter().map(|file| CopiedFile {
        path: file.relative.clone(),
        size: file.size,
    });
    write_message(to, &CopiedFiles(list.collect()), MAX_MESSAGE).await?;
    for file in files {
        let storage = |source| Error::Storage {
            path: file.path.display().to_string(),
            source,
        };
        let changed = || Error::File(format!("{} changed", file.relative));
        let path = file.path.clone();
        let source = blocking(move || Source::open(&path, None)).await.flatten();
        let source = source.map_err(storage)?;
        if source.size != file.size {
            return Err(changed());
        }
        let sent = send_bytes(source, to, 0, &mut |_| {}).await;
        sent.map_err(|stopped| match stopped {
            Stopped::Network(error) => error,
            Stopped::Changed => changed(),
            Stopped::Disk(error) => storage(error),
        })?;
    }
    Ok(())
}

/// Takes in copied files. Gives what to paste: the files and folders at the
/// top. `most` is checked before anything is written.
pub(crate) async fn receive_copied<R: AsyncRead + Unpin + Send>(
    from: &mut R,
    data: &Path,
    most: u64,
) -> Result<Vec<PathBuf>> {
    let refused = |why: &str| Error::File(format!("copied files were refused: {why}"));
    let CopiedFiles(list) = read_message(from, MAX_MESSAGE).await?;
    if list.is_empty() || list.len() > MOST_FILES {
        return Err(refused("too many, or none"));
    }
    if total(list.iter().map(|file| file.size)).is_none_or(|total| total > most) {
        return Err(refused("they are larger than allowed"));
    }
    let safe = |file: &CopiedFile| SafePath::parse(&file.path).map(|path| (path, file.size));
    let files: Vec<_> = list
        .iter()
        .map(safe)
        .collect::<Result<_, _>>()
        .map_err(refused)?;

    let storage = |source| Error::Storage {
        path: data.join(FOLDER).display().to_string(),
        source,
    };
    let root = data.join(FOLDER);
    let folder = blocking(move || fresh(&root)).await.flatten();
    let folder = folder.map_err(storage)?;
    let whole = folder.join(WHOLE);
    let mut top: Vec<PathBuf> = Vec::new();
    for (path, size) in files {
        let part = folder.join(PART);
        take(from, &part, size, &storage).await?;
        let root = whole.clone();
        let placed = blocking(move || place::place(&part, &root, &path)).await;
        let placed = placed.flatten().map_err(storage)?;
        let below = placed.strip_prefix(&whole).ok();
        if let Some(first) = below.and_then(|below| below.components().next()) {
            let first = whole.join(first);
            if !top.contains(&first) {
                top.push(first);
            }
        }
    }
    Ok(top)
}

async fn take<R: AsyncRead + Unpin + Send>(
    from: &mut R,
    to: &Path,
    size: u64,
    storage: &impl Fn(io::Error) -> Error,
) -> Result<()> {
    let to = to.to_owned();
    let file = blocking(move || File::create_new(to)).await.flatten();
    let mut file = file.map_err(storage)?;
    let mut left = size;
    let mut bytes = Vec::new();
    while left > 0 {
        bytes.clear();
        let most = left.min(CHUNK as u64);
        let mut piece = (&mut *from).take(most);
        while (bytes.len() as u64) < most {
            if piece.read_buf(&mut bytes).await.map_err(broken)? == 0 {
                return Err(broken(io::Error::from(io::ErrorKind::UnexpectedEof)));
            }
        }
        left -= most;
        let written = blocking(move || file.write_all(&bytes).map(|()| (file, bytes))).await;
        (file, bytes) = written.flatten().map_err(storage)?;
    }
    Ok(())
}

/// A new folder. The one before it stays, as somebody may just be pasting
/// from it, and older ones go.
fn fresh(root: &Path) -> io::Result<PathBuf> {
    fs::create_dir_all(root)?;
    let found = fs::read_dir(root)?.collect::<io::Result<Vec<_>>>()?;
    let mut old: Vec<PathBuf> = found.iter().map(fs::DirEntry::path).collect();
    old.sort();
    old.pop();
    for folder in old {
        // One that is still in use goes the next time.
        _ = fs::remove_dir_all(folder);
    }
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    let folder = root.join(format!("{:020}", now.map_or(0, |now| now.as_nanos())));
    fs::create_dir(&folder)?;
    fs::create_dir(folder.join(WHOLE))?;
    Ok(folder)
}

/// At a new start nobody pastes them any more.
pub(crate) fn forget(data: &Path) {
    _ = fs::remove_dir_all(data.join(FOLDER));
}

#[cfg(test)]
#[path = "copied_tests.rs"]
mod tests;
