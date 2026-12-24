//! The system's own file dialogs. They wait for the person, so each gets a
//! thread, and what was picked comes back through a function.

use std::path::PathBuf;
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
pub fn show(file: &std::path::Path) -> std::io::Result<()> {
    let folder = file.parent().unwrap_or(file);
    let program = if cfg!(windows) {
        "explorer"
    } else {
        "xdg-open"
    };
    let mut child = std::process::Command::new(program).arg(folder).spawn()?;
    // Waited for elsewhere, so that no dead process is left behind.
    thread::spawn(move || child.wait());
    Ok(())
}
