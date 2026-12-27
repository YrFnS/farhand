//! What there is on this device's disk for one that may browse.

use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use farhand_platform::Place;
use farhand_proto::FolderEntry;

use super::{MOST_BYTES, MOST_ENTRIES, size};
use crate::files::{Fence, Files};
use crate::{Error, Result};

/// The part of the disk that is open.
pub(super) struct Disk {
    /// Each with its real path.
    places: Vec<(Place, PathBuf)>,
    fence: Arc<Fence>,
}

#[derive(Debug)]
pub(super) struct Listing {
    pub path: String,
    pub parent: Option<String>,
    pub entries: Vec<FolderEntry>,
    pub cut: bool,
}

impl Disk {
    pub(super) fn new(places: Vec<Place>, data_dir: &Path) -> Result<Self> {
        let real = |place: Place| Some((fs::canonicalize(&place.path).ok()?, place));
        // A drive without a disk in it is none.
        let places: Vec<(Place, PathBuf)> = places
            .into_iter()
            .filter_map(real)
            .map(|(real, place)| (place, real))
            .collect();
        let open = places.iter().map(|(_, real)| real.clone()).collect();
        let fence = Fence::new(open, data_dir).map_err(|e| storage(data_dir, e))?;
        Ok(Self {
            places,
            fence: Arc::new(fence),
        })
    }

    /// Reads the disk. An empty path stands for the places.
    pub(super) fn list(&self, path: &str) -> Result<Listing> {
        if path.is_empty() {
            return Ok(Listing {
                path: String::new(),
                parent: None,
                entries: self.start(),
                cut: false,
            });
        }
        let folder = self.open(path)?;
        let inside = |place: &Path| folder != place && folder.starts_with(place);
        let parent = if self.places.iter().any(|(_, real)| inside(real)) {
            folder.parent().and_then(shown)
        } else {
            None
        };
        let mut entries = Vec::new();
        let (mut cut, mut bytes) = (false, 0);
        for entry in fs::read_dir(&folder).map_err(|e| storage(&folder, e))? {
            let entry = entry.map_err(|e| storage(&folder, e))?;
            let Some(entry) = self.entry(&entry) else {
                continue;
            };
            bytes += size(&entry);
            if entries.len() == MOST_ENTRIES || bytes > MOST_BYTES {
                cut = true;
                break;
            }
            entries.push(entry);
        }
        entries.sort_by_cached_key(|entry| (!entry.folder, entry.name.to_lowercase()));
        Ok(Listing {
            path: shown(&folder).unwrap_or_default(),
            parent: Some(parent.unwrap_or_default()),
            entries,
            cut,
        })
    }

    /// The files at these paths, and in the folders among them.
    pub(super) fn find(&self, paths: &[String]) -> Result<Files> {
        let paths: Vec<PathBuf> = paths
            .iter()
            .map(|path| self.open(path))
            .collect::<Result<_>>()?;
        Files::find_outside(&paths, &self.fence)
    }

    fn start(&self) -> Vec<FolderEntry> {
        let places = self.places.iter();
        places
            .filter_map(|(place, real)| {
                Some(FolderEntry {
                    name: place.name.clone(),
                    path: shown(real)?,
                    folder: true,
                    size: 0,
                })
            })
            .collect()
    }

    /// The real path of what the other device named, if it is open to it.
    /// Outside of that it doesn't hear what there is and what not.
    fn open(&self, path: &str) -> Result<PathBuf> {
        let refused = || {
            Error::Refused(String::from(
                "farhand doesn't open that folder to other devices.",
            ))
        };
        let named = Path::new(path);
        let inside = |(place, real): &(Place, PathBuf)| {
            let as_shown = shown(real).is_some_and(|real| named.starts_with(real));
            as_shown || named.starts_with(&place.path) || named.starts_with(real)
        };
        let up = named.components().any(|part| part == Component::ParentDir);
        if !named.is_absolute() || up || !self.places.iter().any(inside) {
            return Err(refused());
        }
        let real = fs::canonicalize(named).map_err(|e| storage(named, e))?;
        // Opening a pipe would wait for its other end.
        let info = fs::metadata(&real).map_err(|e| storage(named, e))?;
        let known = info.is_dir() || info.is_file();
        if !known || !self.fence.lets(&real).map_err(|e| storage(named, e))? {
            return Err(refused());
        }
        Ok(real)
    }

    /// `None` for what can't be fetched: devices, links to nowhere, and what
    /// is closed.
    ///
    /// shortcut: names that aren't Unicode are left out, until paths travel
    /// as bytes.
    fn entry(&self, entry: &fs::DirEntry) -> Option<FolderEntry> {
        let path = entry.path();
        let info = fs::metadata(&path).ok()?;
        // Not even the size of what a link leads to, where that is closed.
        let real = fs::canonicalize(&path).ok()?;
        if !(info.is_dir() || info.is_file()) || self.fence.closes(&real) {
            return None;
        }
        Some(FolderEntry {
            name: entry.file_name().into_string().ok()?,
            path: shown(&path)?,
            folder: info.is_dir(),
            size: if info.is_dir() { 0 } else { info.len() },
        })
    }
}

/// Windows writes a real path as `\\?\C:\folder`, which nobody knows.
fn shown(path: &Path) -> Option<String> {
    let path = path.to_str()?;
    let plain = path.strip_prefix(r"\\?\").filter(|rest| {
        let mut rest = rest.chars();
        rest.next().is_some_and(|c| c.is_ascii_alphabetic()) && rest.next() == Some(':')
    });
    Some(plain.unwrap_or(path).to_owned())
}

fn storage(path: &Path, source: io::Error) -> Error {
    Error::Storage {
        path: path.display().to_string(),
        source,
    }
}

#[cfg(test)]
#[path = "disk_tests.rs"]
mod tests;
