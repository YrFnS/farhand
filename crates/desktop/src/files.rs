//! The system's own file dialogs. They wait for the person, so each gets a
//! thread, and what was picked comes back through a function.

use std::io;
use std::path::{Path, PathBuf};
use std::thread;

use farhand_core::Files;
use rfd::FileDialog;

fn ask<T: Send + 'static>(
    show: impl FnOnce(FileDialog) -> Option<T> + Send + 'static,
    done: impl FnOnce(T) + Send + 'static,
) {
    // Without a thread there is no dialog, as if it was closed.
    let _ = thread::Builder::new()
        .name("farhand-dialog".into())
        .spawn(move || {
            if let Some(picked) = show(FileDialog::new()) {
                done(picked);
            }
        });
}

pub fn pick_files(done: impl FnOnce(Vec<PathBuf>) + Send + 'static) {
    ask(
        |dialog| dialog.set_title("Files to send").pick_files(),
        done,
    );
}

/// A folder that is sent goes with all that is in it.
pub fn pick_folders(done: impl FnOnce(Vec<PathBuf>) + Send + 'static) {
    ask(
        |dialog| dialog.set_title("Folder to send").pick_folders(),
        done,
    );
}

/// For a device that controls this PC. Whoever sits there works the window,
/// so it has to be on the screen.
pub fn pick_files_for(name: &str, done: impl FnOnce(Vec<PathBuf>) + Send + 'static) {
    let title = format!("Files for {name}");
    ask(
        move |dialog| {
            #[cfg(windows)]
            crate::sys::in_front::bring_next_dialog();
            dialog.set_title(title).pick_files()
        },
        done,
    );
}

pub fn pick_folder(start: PathBuf, done: impl FnOnce(PathBuf) + Send + 'static) {
    ask(
        move |dialog| {
            dialog
                .set_title("Where received files go")
                .set_directory(start)
                .pick_folder()
        },
        done,
    );
}

/// Looks for all that is in `paths`. A large folder or a slow disk takes a
/// while, and the windows, with the button that stops a session, don't wait.
pub fn find(paths: Vec<PathBuf>, done: impl FnOnce(Result<Files, String>) + Send + 'static) {
    let look = move || done(Files::find(&paths).map_err(|error| error.to_string()));
    // Without a thread nothing would come of it at all.
    if let Err(error) = thread::Builder::new()
        .name("farhand-files".into())
        .spawn(look)
    {
        crate::app::say(format!("The files can't be looked for: {error}"), true);
    }
}

/// Opens the folder that holds a file.
pub fn show(file: &Path) -> io::Result<()> {
    open(file.parent().unwrap_or(file))
}

/// Whether a press on a file that arrived may open it. A program would run,
/// and that a person should do from its folder, where they see what it is.
pub fn may_open(file: &Path) -> bool {
    let Some(kind) = file.extension().and_then(|kind| kind.to_str()) else {
        return false;
    };
    #[cfg(windows)]
    let runs = crate::sys::kinds::runs(kind);
    #[cfg(not(windows))]
    let runs = ["desktop", "appimage", "run", "sh", "jar"]
        .iter()
        .any(|other| kind.eq_ignore_ascii_case(other));
    !runs
}

/// Opens a file or a folder with the program that the person uses for it.
pub fn open(path: &Path) -> io::Result<()> {
    let program = if cfg!(windows) {
        "explorer"
    } else {
        "xdg-open"
    };
    let mut child = std::process::Command::new(program).arg(path).spawn()?;
    // Waited for elsewhere, so that no dead process is left behind.
    thread::spawn(move || child.wait());
    Ok(())
}

#[cfg(test)]
#[test]
fn what_would_run_is_not_opened() {
    for name in ["holiday.jpg", "notes.txt", "Bericht 2026.PDF"] {
        assert!(may_open(Path::new(name)), "{name}");
    }
    let runs = if cfg!(windows) {
        ["setup.exe", "a.BAT", "b.lnk", "no-kind"]
    } else {
        ["a.desktop", "b.AppImage", "c.sh", "no-kind"]
    };
    for name in runs {
        assert!(!may_open(Path::new(name)), "{name}");
    }
}
