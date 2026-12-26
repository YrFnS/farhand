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
mod tests {
    use super::*;

    #[test]
    fn an_appimage_is_named_and_not_the_folder_it_opens() {
        let exe = |path: &str| PathBuf::from(path);
        let var = |text: &str| Some(OsString::from(text));
        let inside = "/tmp/.mount_farhan1/usr/bin/farhand";
        let image = "/home/me/farhand";
        let folder = "/tmp/.mount_farhan1";
        assert_eq!(lasting(exe(inside), var(image), var(folder)), exe(image));
        assert_eq!(lasting(exe(inside), None, None), exe(inside));
        // Started from a terminal that is an AppImage itself.
        let own = "/usr/bin/farhand";
        assert_eq!(lasting(exe(own), var(image), var(folder)), exe(own));
    }
}
