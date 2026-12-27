//! Sending and receiving files, over whatever stream the caller has open.
//!
//! The sender offers a file with its hash. The receiver says from where, the
//! bytes follow, and the receiver says how it went. What arrives is written
//! to a partial file in a private folder. It gets its name only once all of
//! it is there and matches the hash, so a break leaves nothing half done in
//! sight, and a second try carries on from the partial file.

mod collect;
mod copied;
mod fence;
mod names;
mod partial;
mod place;
mod receive;
mod send;
pub(crate) mod wire;

use std::fs::File;
use std::io::{self, Read};
use std::path::PathBuf;
use std::sync::Arc;

use collect::{collect, collect_outside};
pub(crate) use copied::{came_here, forget, receive_copied, send_copied, sendable};
pub(crate) use fence::Fence;
pub(crate) use receive::receive_file;
pub(crate) use send::send_file;

use crate::Result;

/// One file to send.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Outgoing {
    pub path: PathBuf,
    /// What the other device calls it: names separated by `/`.
    pub relative: String,
    /// Its size when it was found, for the lists.
    pub size: u64,
    /// Set for one that the other device asked for.
    pub fence: Option<Arc<Fence>>,
}

/// What a person picked to send, with all that is in the folders among it.
#[derive(Debug)]
pub struct Files(Vec<Outgoing>);

impl Files {
    /// Reads the disk, which may take a while: not for a thread that draws.
    pub fn find(paths: &[PathBuf]) -> Result<Self> {
        collect(paths).map(Self)
    }

    /// The same for another device, which gets only what the fence lets
    /// through.
    pub(crate) fn find_outside(paths: &[PathBuf], fence: &Arc<Fence>) -> Result<Self> {
        let mut found = collect_outside(paths, fence)?;
        for file in &mut found {
            file.fence = Some(Arc::clone(fence));
        }
        Ok(Self(found))
    }

    /// The names that the other device gets to see, and the sizes.
    pub fn list(&self) -> impl Iterator<Item = (&str, u64)> {
        self.0
            .iter()
            .map(|file| (file.relative.as_str(), file.size))
    }

    pub(crate) fn into_outgoing(self) -> Vec<Outgoing> {
        self.0
    }
}

/// What is read and written at once. A transfer holds two of these.
const CHUNK: usize = 512 * 1024;

/// How much is hashed before a dropped future is noticed.
const HASH_STEP: u64 = 32 * 1024 * 1024;

/// Runs disk work away from the async threads. When the future is dropped
/// the work still ends by itself, so it has to be short.
async fn blocking<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> io::Result<T> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(io::Error::other)
}

/// Hashes the file from where it stands until its end or until `most` bytes.
/// The hasher's count says how many there were.
async fn hash_up_to(mut file: File, most: u64) -> io::Result<(File, blake3::Hasher)> {
    let mut hasher = blake3::Hasher::new();
    loop {
        let before = hasher.count();
        let step = HASH_STEP.min(most - before);
        (file, hasher) = blocking(move || {
            hasher.update_reader(Read::by_ref(&mut file).take(step))?;
            io::Result::Ok((file, hasher))
        })
        .await??;
        if hasher.count() == before || hasher.count() == most {
            return Ok((file, hasher));
        }
    }
}

#[cfg(test)]
#[path = "round_trip_tests.rs"]
mod tests;
