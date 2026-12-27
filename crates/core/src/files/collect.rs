use std::ffi::OsStr;
use std::fs::{self, DirEntry};
use std::io;
use std::path::{Path, PathBuf};

use super::fence::Own;
use super::names::{MAX_PARTS, MAX_PATH, clean, is_private};
use super::{Fence, Outgoing};
use crate::{Error, Result};

/// One drop on the window. More than this is a slip of the hand, such as a
/// whole disk.
const MAX_FILES: usize = 100_000;

/// The files at `paths`, and all that is in the folders among them, under
/// names that every system takes. Reads the disk, so call it where that may
/// take a while.
///
/// Links inside a folder count only when they lead to a file in the same
/// folder. Devices, pipes and sockets are left out, and so are empty folders:
/// only files travel.
pub(crate) fn collect(paths: &[PathBuf]) -> Result<Vec<Outgoing>> {
    collect_up_to(paths, MAX_FILES, None)
}

/// The same, without what the fence closes, however it is reached. A file's
/// second name shows only when it is opened.
pub(crate) fn collect_outside(paths: &[PathBuf], fence: &Fence) -> Result<Vec<Outgoing>> {
    collect_up_to(paths, MAX_FILES, Some(fence))
}

pub(super) fn collect_up_to(
    paths: &[PathBuf],
    most: usize,
    fence: Option<&Fence>,
) -> Result<Vec<Outgoing>> {
    let own = |fence: &Fence| fence.own().map_err(|e| storage(Path::new("farhand"), e));
    let mut found = Found {
        files: Vec::new(),
        most,
        own: fence.map(own).transpose()?,
        fence,
    };
    for path in paths {
        let info = fs::metadata(path).map_err(|e| storage(path, e))?;
        if !(info.is_dir() || info.is_file()) || found.is_closed(path) {
            continue;
        }
        if info.is_dir() {
            found.folder(path)?;
        } else if info.is_file() {
            found.add(path.clone(), own_name(path)?, info.len())?;
        }
    }
    if found.files.is_empty() {
        return Err(Error::File(String::from("there are no files to send")));
    }
    Ok(found.files)
}

struct Found<'a> {
    files: Vec<Outgoing>,
    most: usize,
    fence: Option<&'a Fence>,
    own: Option<Own>,
}

impl Found<'_> {
    fn add(&mut self, path: PathBuf, relative: String, size: u64) -> Result<()> {
        if self.files.len() == self.most {
            return Err(Error::File(format!(
                "that is more than {} files; send them in parts or as an archive",
                self.most
            )));
        }
        check_depth(&path, &relative)?;
        self.files.push(Outgoing {
            path,
            relative,
            size,
            fence: None,
        });
        Ok(())
    }

    fn folder(&mut self, root: &Path) -> Result<()> {
        let real_root = fs::canonicalize(root).map_err(|e| storage(root, e))?;
        let mut open = vec![(root.to_owned(), own_name(root)?)];
        while let Some((folder, relative)) = open.pop() {
            if self.is_closed(&folder) {
                continue;
            }
            let list = fs::read_dir(&folder).and_then(Iterator::collect::<io::Result<Vec<_>>>);
            let mut entries: Vec<DirEntry> = list.map_err(|e| storage(&folder, e))?;
            entries.sort_by_key(DirEntry::file_name);
            let mut below = Vec::new();
            for entry in entries {
                let name = entry.file_name();
                if name.to_str().is_some_and(is_private) {
                    continue;
                }
                let path = entry.path();
                let relative = format!("{relative}/{}", clean(&name));
                let kind = entry.file_type().map_err(|e| storage(&path, e))?;
                if kind.is_dir() {
                    check_depth(&path, &relative)?;
                    below.push((path, relative));
                } else if kind.is_file() || self.leads_inside(&path, &real_root) {
                    match fs::metadata(&path) {
                        Ok(info) if info.is_file() => self.add(path, relative, info.len())?,
                        Ok(_) => {}
                        // Deleted since the folder was read.
                        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                        Err(e) => return Err(storage(&path, e)),
                    }
                }
            }
            open.extend(below.into_iter().rev());
        }
        Ok(())
    }

    /// Whether a link's end is inside the folder. A link that goes nowhere
    /// isn't.
    fn leads_inside(&self, path: &Path, real_root: &Path) -> bool {
        fs::canonicalize(path).is_ok_and(|end| end.starts_with(real_root) && !self.holds(&end))
    }

    fn is_closed(&self, path: &Path) -> bool {
        self.fence.is_some()
            && (fs::canonicalize(path).map_or(true, |real| self.holds(&real))
                || self.own.as_ref().is_some_and(|own| own.has(path)))
    }

    fn holds(&self, real: &Path) -> bool {
        self.fence.is_some_and(|fence| fence.closes(real))
    }
}

/// The receiver takes no more than this.
fn check_depth(path: &Path, relative: &str) -> Result<()> {
    if relative.len() > MAX_PATH || relative.split('/').count() > MAX_PARTS {
        return Err(Error::File(format!(
            "{} is too deep inside folders to send; send it as an archive",
            path.display()
        )));
    }
    Ok(())
}

/// The last name of a path a person picked, also for "." and "..".
fn own_name(path: &Path) -> Result<String> {
    if let Some(name) = path.file_name() {
        return Ok(clean(name));
    }
    let real = fs::canonicalize(path).map_err(|e| storage(path, e))?;
    // A whole disk has no name.
    Ok(clean(real.file_name().unwrap_or(OsStr::new("disk"))))
}

fn storage(path: &Path, source: io::Error) -> Error {
    Error::Storage {
        path: path.display().to_string(),
        source,
    }
}

#[cfg(test)]
#[path = "collect_tests.rs"]
mod tests;
