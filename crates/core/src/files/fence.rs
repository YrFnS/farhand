//! What a device that looks through this one's files gets, and what not.
//!
//! farhand's own files stay closed by what they are and not only by their
//! path: a folder can be mounted a second time, a file can have two names,
//! and what was checked can be exchanged before it is opened.

use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};

use same_file::Handle;

/// Where Linux and Android show the insides of running programs as files.
/// farhand's own hold its key.
const PROGRAMS: &str = "/proc";

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Fence {
    /// The real paths of the folders that are open.
    open: Vec<PathBuf>,
    /// The real path of farhand's own folder, with its key.
    own: PathBuf,
}

/// farhand's own folder and the files in it, by what they are. It holds them
/// open, so it is only for the moment.
pub(super) struct Own(Vec<Handle>);

impl Own {
    /// `path` has to be a file or a folder: opening a pipe would wait for its
    /// other end. One that can't be opened isn't farhand's.
    pub(super) fn has(&self, path: &Path) -> bool {
        Handle::from_path(path).is_ok_and(|it| self.0.contains(&it))
    }
}

impl Fence {
    pub(crate) fn new(open: Vec<PathBuf>, own: &Path) -> io::Result<Self> {
        let own = fs::canonicalize(own)?;
        Ok(Self { open, own })
    }

    pub(super) fn own(&self) -> io::Result<Own> {
        let mut own = vec![Handle::from_path(&self.own)?];
        for entry in fs::read_dir(&self.own)? {
            let entry = entry?;
            // Copied files have a folder in there. They are no secret.
            if !entry.file_type()?.is_file() {
                continue;
            }
            match Handle::from_path(entry.path()) {
                Ok(file) => own.push(file),
                // farhand saves by exchanging its files.
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => {
                    let why = format!("farhand can't read its own {}: {e}", entry.path().display());
                    return Err(io::Error::new(e.kind(), why));
                }
            }
        }
        Ok(Own(own))
    }

    /// By the path alone.
    pub(crate) fn closes(&self, real: &Path) -> bool {
        real.starts_with(&self.own) || real.starts_with(PROGRAMS)
    }

    /// Whether the file or folder with this real path is open to others.
    pub(crate) fn lets(&self, real: &Path) -> io::Result<bool> {
        if self.closes(real) || !self.open.iter().any(|open| real.starts_with(open)) {
            return Ok(false);
        }
        let own = self.own()?;
        Ok(!real.ancestors().any(|around| own.has(around)))
    }

    /// Opens a file that was let through some time ago.
    pub(super) fn open(&self, path: &Path) -> io::Result<File> {
        let refused = || {
            io::Error::new(
                io::ErrorKind::PermissionDenied,
                "farhand doesn't open it to other devices",
            )
        };
        let real = fs::canonicalize(path)?;
        if !self.lets(&real)? {
            return Err(refused());
        }
        let file = File::open(&real)?;
        // The one that is open now can't be exchanged any more.
        let opened = Handle::from_file(file.try_clone()?)?;
        if self.own()?.0.contains(&opened) {
            return Err(refused());
        }
        Ok(file)
    }
}

#[cfg(test)]
#[path = "fence_tests.rs"]
mod tests;
