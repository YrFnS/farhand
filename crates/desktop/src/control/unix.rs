use std::fs::{self, File, TryLockError};
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use super::{Answer, Handler, Request, serve, talk};

/// Held by the farhand that runs. The system lets go of the lock when the
/// process ends, however it ends.
pub struct Instance {
    socket: PathBuf,
    _lock: File,
}

/// `$XDG_RUNTIME_DIR` is this person's alone (mode 0700) and is emptied at
/// logout.
fn folder() -> Result<PathBuf, String> {
    std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .ok_or_else(|| {
            String::from("XDG_RUNTIME_DIR isn't set. Start farhand from your desktop session.")
        })
}

impl Instance {
    /// `None` when another farhand already runs.
    pub fn claim() -> Result<Option<Self>, String> {
        Self::claim_in(&folder()?)
    }

    pub(super) fn claim_in(folder: &Path) -> Result<Option<Self>, String> {
        let path = folder.join("farhand.lock");
        let lock = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&path)
            .map_err(|error| format!("{} can't be opened: {error}", path.display()))?;
        match lock.try_lock() {
            Ok(()) => Ok(Some(Self {
                socket: folder.join("farhand.sock"),
                _lock: lock,
            })),
            Err(TryLockError::WouldBlock) => Ok(None),
            Err(TryLockError::Error(error)) => {
                Err(format!("{} can't be locked: {error}", path.display()))
            }
        }
    }

    /// Answers other farhands from now on.
    pub fn listen(&self, handler: Handler) -> io::Result<()> {
        // With the lock held, a socket that is there belongs to nobody.
        match fs::remove_file(&self.socket) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
            Ok(()) | Err(_) => {}
        }
        let handler = Arc::new(handler);
        let listener = UnixListener::bind(&self.socket)?;
        fs::set_permissions(&self.socket, fs::Permissions::from_mode(0o600))?;
        thread::Builder::new()
            .name("farhand-control".into())
            .spawn(move || {
                for stream in listener.incoming().flatten() {
                    // A caller that says nothing holds up nobody for long.
                    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                    let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
                    // Some requests wait for the windows, and a stop can't
                    // wait behind them.
                    let handler = Arc::clone(&handler);
                    let _ = thread::Builder::new().spawn(move || serve(stream, &handler));
                }
            })?;
        Ok(())
    }
}

impl Drop for Instance {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.socket);
    }
}

/// Asks the farhand that runs. `None` when there is none.
pub fn ask(request: &Request) -> Result<Option<Answer>, String> {
    ask_in(&folder()?, request)
}

pub(super) fn ask_in(folder: &Path, request: &Request) -> Result<Option<Answer>, String> {
    match UnixStream::connect(folder.join("farhand.sock")) {
        Ok(stream) => {
            let _ = stream.set_read_timeout(Some(Duration::from_secs(20)));
            talk(stream, request).map(Some)
        }
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused
            ) =>
        {
            Ok(None)
        }
        Err(error) => Err(format!("The running farhand can't be reached: {error}")),
    }
}
