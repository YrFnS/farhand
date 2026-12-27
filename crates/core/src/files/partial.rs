//! Files on their way in. Each is in the private folder under a name made
//! from the transfer, the hash and the size, so what is carried on is always
//! the same file.

use std::collections::BTreeSet;
use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::{self, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex, PoisonError};
use std::time::Duration;

use blake3::Hasher;
use farhand_proto::FileOffer;

use super::names::SafePath;
use super::place;

/// In the download folder, because a file can only be moved in one step
/// within a disk. It is there only while something is on its way.
pub(super) const PRIVATE_FOLDER: &str = ".farhand-partial";

/// Not carried on for this long, it is given up.
pub(super) const STALE: Duration = Duration::from_secs(7 * 24 * 60 * 60);

/// Left free on the disk: a full one breaks other programs, and keeps farhand
/// from saving its own settings.
pub(super) const SPARE_ROOM: u64 = 32 * 1024 * 1024;

/// Still being written, and good to carry on.
const PART: &str = "part";
/// All there and about to get its name. Never carried on: after a crash it
/// may be the same file as the one in the download folder.
const DONE: &str = "done";

/// How long to wait for a try that broke off to finish its last write.
const PATIENCE: Duration = Duration::from_secs(2);

/// The same file coming in several times at once.
const SLOTS: u32 = 8;

/// A partial file that this transfer alone writes to.
pub(super) struct Partial {
    file: File,
    base: PathBuf,
    /// Boxed because it is two kilobytes that would move with every write.
    hasher: Box<Hasher>,
    /// Always [`SPARE_ROOM`], but for a test.
    spare: u64,
    /// Last, so that the file is closed before another may open it.
    claim: Claim,
}

impl Partial {
    /// Opens what is there of the offered file, or starts it. Says how much
    /// is there.
    pub(super) fn open(root: &Path, offer: &FileOffer) -> io::Result<(Self, u64)> {
        let folder = root.join(PRIVATE_FOLDER);
        clean_up(&folder, STALE);
        let claim = Claim::for_offer(&folder, offer)?;
        let base = claim.0.clone();
        let path = base.with_extension(PART);
        let file = open_file(&folder, &path)?;
        let mut len = file.metadata()?.len();
        if len > offer.size {
            file.set_len(0)?;
            len = 0;
        }
        let partial = Self {
            file,
            base,
            hasher: Box::new(Hasher::new()),
            spare: SPARE_ROOM,
            claim,
        };
        Ok((partial, len))
    }

    /// A second handle, to hash what is there. It shares its place in the
    /// file with the first.
    pub(super) fn reader(&self) -> io::Result<File> {
        let mut file = self.file.try_clone()?;
        file.seek(SeekFrom::Start(0))?;
        Ok(file)
    }

    /// `hasher` has read all that is there.
    pub(super) fn carry_on(&mut self, hasher: Hasher) -> io::Result<()> {
        self.file.seek(SeekFrom::Start(hasher.count()))?;
        *self.hasher = hasher;
        Ok(())
    }

    /// Looks at the room each time: other files come in at the same moment,
    /// and each of them was let in for the same free room.
    pub(super) fn append(&mut self, bytes: &[u8]) -> io::Result<()> {
        if !bytes.is_empty() && room(&self.base) < self.spare.saturating_add(bytes.len() as u64) {
            return Err(io::ErrorKind::StorageFull.into());
        }
        self.file.write_all(bytes)?;
        self.hasher.update(bytes);
        Ok(())
    }

    pub(super) fn is(&self, offer: &FileOffer) -> bool {
        self.hasher.count() == offer.size && self.hasher.finalize() == offer.hash
    }

    /// Moves it to its place, where it never replaces anything. On an error
    /// it stays partial.
    pub(super) fn keep(self, root: &Path, path: &SafePath) -> io::Result<PathBuf> {
        let Self {
            file, base, claim, ..
        } = self;
        drop(file);
        let (part, done) = (base.with_extension(PART), base.with_extension(DONE));
        place::patiently(|| fs::rename(&part, &done))?;
        let kept = place::place(&done, root, path).inspect_err(|_| drop(fs::rename(&done, &part)));
        remove_if_empty(&base);
        drop(claim);
        kept
    }

    pub(super) fn discard(self) {
        let Self {
            file, base, claim, ..
        } = self;
        drop(file);
        // What can't be removed now is cleaned up later.
        let _ = place::patiently(|| fs::remove_file(base.with_extension(PART)));
        remove_if_empty(&base);
        drop(claim);
    }
}

/// Free bytes on the disk that `path`, or its folder, is on. A system that
/// can't say gets to try.
pub(super) fn room(path: &Path) -> u64 {
    let folder = if path.is_dir() {
        Some(path)
    } else {
        path.parent()
    };
    folder.map_or(u64::MAX, |folder| {
        fs4::available_space(folder).unwrap_or(u64::MAX)
    })
}

/// Makes the private folder and opens the file in it for reading and
/// writing. Neither may be a link.
fn open_file(folder: &Path, path: &Path) -> io::Result<File> {
    let mut last = io::Error::from(io::ErrorKind::NotFound);
    // Another transfer that ends may remove the empty folder in between.
    for turn in 0..20 {
        if turn > 0 && cfg!(windows) {
            // There the folder goes once nobody has it open any more, and
            // until then nothing can be made in it, nor one of its name.
            std::thread::sleep(Duration::from_millis(10));
        }
        match make_private(folder) {
            Err(e) if is_going(&e) => {
                last = e;
                continue;
            }
            made => made?,
        }
        let mut options = OpenOptions::new();
        options.read(true).write(true);
        match fs::symlink_metadata(path) {
            Ok(info) if info.is_file() => {}
            Ok(_) => fs::remove_file(path)?,
            Err(_) => {}
        }
        if fs::symlink_metadata(path).is_err() {
            options.create_new(true);
        }
        match options.open(path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound || is_going(&e) => last = e,
            opened => return opened,
        }
    }
    Err(last)
}

/// What Windows says of a folder that is being removed, and also of one that
/// this account may not write to.
fn is_going(error: &io::Error) -> bool {
    cfg!(windows) && error.kind() == io::ErrorKind::PermissionDenied
}

fn make_private(folder: &Path) -> io::Result<()> {
    #[cfg_attr(windows, expect(unused_mut, reason = "there is no mode to set"))]
    let mut builder = DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    match builder.create(folder) {
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => match fs::symlink_metadata(folder) {
            Ok(info) if !info.is_dir() => Err(io::Error::new(
                io::ErrorKind::NotADirectory,
                format!("{} is in the way", folder.display()),
            )),
            // Gone again: the caller tries once more.
            _ => Ok(()),
        },
        made => made,
    }
}

/// `remove_dir` refuses when something is in it, which is what is wanted.
fn remove_if_empty(base: &Path) {
    if let Some(folder) = base.parent() {
        let _ = fs::remove_dir(folder);
    }
}

/// Removes what nobody carried on for `age`.
pub(super) fn clean_up(folder: &Path, age: Duration) {
    if !fs::symlink_metadata(folder).is_ok_and(|info| info.is_dir()) {
        return;
    }
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.extension().is_some_and(|e| e == PART || e == DONE) {
            continue;
        }
        let old = entry
            .metadata()
            .and_then(|info| info.modified())
            .is_ok_and(|at| at.elapsed().is_ok_and(|past| past >= age));
        if old && let Some(_claim) = Claim::take(path.with_extension(""), Duration::ZERO) {
            let _ = fs::remove_file(&path);
        }
    }
}

static CLAIMED: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());
static RELEASED: Condvar = Condvar::new();

/// Only one transfer at a time may use a partial file.
struct Claim(PathBuf);

impl Claim {
    fn for_offer(folder: &Path, offer: &FileOffer) -> io::Result<Self> {
        let mut key = Hasher::new_derive_key("farhand 2026-12-22 partial file");
        key.update(&offer.transfer);
        key.update(&offer.hash);
        key.update(&offer.size.to_le_bytes());
        let key = key.finalize().to_hex();
        let base = folder.join(&key[..32]);
        if let Some(claim) = Self::take(base, PATIENCE) {
            return Ok(claim);
        }
        (1..SLOTS)
            .find_map(|n| Self::take(folder.join(format!("{}-{n}", &key[..32])), Duration::ZERO))
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::ResourceBusy,
                    "the same file is already on its way",
                )
            })
    }

    fn take(base: PathBuf, patience: Duration) -> Option<Self> {
        let claimed = CLAIMED.lock().unwrap_or_else(PoisonError::into_inner);
        let (mut claimed, _) = RELEASED
            .wait_timeout_while(claimed, patience, |claimed| claimed.contains(&base))
            .unwrap_or_else(PoisonError::into_inner);
        // A `Claim` is only made when it is ours: dropping one lets go of it.
        if claimed.insert(base.clone()) {
            Some(Self(base))
        } else {
            None
        }
    }
}

impl Drop for Claim {
    fn drop(&mut self) {
        let mut claimed = CLAIMED.lock().unwrap_or_else(PoisonError::into_inner);
        claimed.remove(&self.0);
        RELEASED.notify_all();
    }
}

#[cfg(test)]
#[path = "partial_tests.rs"]
mod tests;
