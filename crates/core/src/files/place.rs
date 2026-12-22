//! Where a file goes under the download folder. Nothing here follows a link
//! or writes over what is there.

use std::fs::{self, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use super::names::{SafePath, numbered};

/// "name (9999)" is as far as it goes.
const MAX_SAME_NAME: u32 = 10_000;

/// Files that might be the offered one and have to be hashed to know.
const MAX_LOOKALIKES: usize = 16;

/// Gives a finished file its name, making its folders. The path is the first
/// of "name", "name (1)" and so on that was free.
pub(super) fn place(finished: &Path, root: &Path, path: &SafePath) -> io::Result<PathBuf> {
    let mut folder = root.to_owned();
    for name in &path.folders {
        folder = enter(&folder, name, true)?.ok_or(io::ErrorKind::NotFound)?;
    }
    for n in 0..MAX_SAME_NAME {
        let target = folder.join(numbered(&path.name, n));
        match name_it(finished, &target) {
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            done => return done.map(|()| target),
        }
    }
    Err(too_many(&path.name))
}

/// Moves a file to a name nothing has, or says `AlreadyExists`.
fn name_it(finished: &Path, target: &Path) -> io::Result<()> {
    // A second name for the same file: both systems do this in one step and
    // never over something else. What is left of the first one is cleaned up
    // later if it can't be removed now.
    match fs::hard_link(finished, target) {
        Ok(()) => {
            let _ = patiently(|| fs::remove_file(finished));
            return Ok(());
        }
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => return Err(e),
        Err(_) => {}
    }
    claim_name(finished, target)
}

/// For memory cards and Android's shared storage, which have no second names.
/// An empty file takes the name, in one step too, and is then replaced.
pub(super) fn claim_name(finished: &Path, target: &Path) -> io::Result<()> {
    let claim = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(target)?;
    drop(claim);
    patiently(|| fs::rename(finished, target)).inspect_err(|_| {
        // Still the empty one, so nothing is lost.
        if fs::symlink_metadata(target).is_ok_and(|m| m.is_file() && m.len() == 0) {
            let _ = fs::remove_file(target);
        }
    })
}

/// Files of the offered name, or numbered ones, that have its size.
pub(super) fn lookalikes(root: &Path, path: &SafePath, size: u64) -> io::Result<Vec<PathBuf>> {
    let mut found = Vec::new();
    let mut folder = root.to_owned();
    for name in &path.folders {
        match enter(&folder, name, false)? {
            Some(next) => folder = next,
            None => return Ok(found),
        }
    }
    for n in 0..MAX_SAME_NAME {
        let candidate = folder.join(numbered(&path.name, n));
        match fs::symlink_metadata(&candidate) {
            Ok(info) if info.is_file() && info.len() == size => found.push(candidate),
            Ok(_) => {}
            Err(_) => break,
        }
        if found.len() == MAX_LOOKALIKES {
            break;
        }
    }
    Ok(found)
}

/// The folder `name` in `parent`. A file or a link of that name is passed
/// over for "name (1)", the same one for each file of a sent folder. `None`
/// when it isn't there and `make` is off.
fn enter(parent: &Path, name: &str, make: bool) -> io::Result<Option<PathBuf>> {
    for n in 0..MAX_SAME_NAME {
        let folder = parent.join(numbered(name, n));
        match fs::symlink_metadata(&folder) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                if !make {
                    return Ok(None);
                }
                match fs::create_dir(&folder) {
                    Ok(()) => return Ok(Some(folder)),
                    // Someone else made it just now: look what it is.
                    Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                        if fs::symlink_metadata(&folder)?.is_dir() {
                            return Ok(Some(folder));
                        }
                    }
                    Err(e) => return Err(e),
                }
            }
            // False for links, and for Windows' junctions too.
            Ok(info) if info.is_dir() => return Ok(Some(folder)),
            Ok(_) => {}
            Err(e) => return Err(e),
        }
    }
    Err(too_many(name))
}

fn too_many(name: &str) -> io::Error {
    io::Error::new(
        io::ErrorKind::AlreadyExists,
        format!("there are too many files called {name}"),
    )
}

/// On Windows a virus scanner may hold a new file for a moment.
pub(super) fn patiently(mut work: impl FnMut() -> io::Result<()>) -> io::Result<()> {
    let tries = if cfg!(windows) { 10 } else { 1 };
    for _ in 1..tries {
        match work() {
            Ok(()) => return Ok(()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Err(e),
            Err(_) => std::thread::sleep(Duration::from_millis(50)),
        }
    }
    work()
}
