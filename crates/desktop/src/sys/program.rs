//! Where this program is, for whoever starts it again later.

use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};

/// An AppImage opens itself in a folder that is gone when it ends, and has
/// another name the next time. What stays is the AppImage.
pub fn program() -> io::Result<PathBuf> {
    let var = |name| std::env::var_os(name);
    std::env::current_exe().map(|exe| lasting(exe, var("APPIMAGE"), var("APPDIR")))
}

/// Programs that another AppImage starts have its names too, so they count
/// only for one that is in that folder.
fn lasting(exe: PathBuf, image: Option<OsString>, folder: Option<OsString>) -> PathBuf {
    match (image, folder) {
        (Some(image), Some(folder))
            if Path::new(&image).is_absolute() && exe.starts_with(&folder) =>
        {
            image.into()
        }
        _ => exe,
    }
}

#[cfg(test)]
#[path = "program_tests.rs"]
mod tests;
