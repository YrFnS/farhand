use std::cell::RefCell;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::AsHandle;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use interprocess::ConnectWaitMode;
use interprocess::os::windows::named_pipe::{
    DuplexPipeStream, PipeListener, PipeListenerOptions, pipe_mode,
};
use interprocess::os::windows::security_descriptor::SecurityDescriptor;
use widestring::U16CString;

use super::{Answer, Handler, Request, serve, talk};
use crate::sys::owner;

type Listener = PipeListener<pipe_mode::Bytes, pipe_mode::Bytes>;
type Stream = DuplexPipeStream<pipe_mode::Bytes>;

/// Held by the farhand that runs: only the first can make the pipe.
pub struct Instance {
    pipe: RefCell<Option<Listener>>,
}

const FILE_NOT_FOUND: i32 = 2;
const ACCESS_DENIED: i32 = 5;
const PIPE_BUSY: i32 = 231;

/// For a farhand that starts at the same moment.
const TRIES: u32 = 10;
const BUSY: Duration = Duration::from_millis(50);

/// A farhand that runs picks up at once. A stranger may never.
const PICKS_UP: Duration = Duration::from_secs(3);

/// Pipe names are the whole machine's, so it carries the account's name, in
/// numbers because a name may hold a backslash.
fn path() -> String {
    let user = std::env::var_os("USERNAME").unwrap_or_default();
    let user: String = user
        .encode_wide()
        .map(|unit| format!("{unit:04x}"))
        .collect();
    format!(r"\\.\pipe\farhand-{user}")
}

/// The other end is this account's farhand, or this is an error. `None` when
/// there is nobody.
fn call() -> io::Result<Option<Stream>> {
    match Stream::connect_by_path_with_wait_mode(path(), ConnectWaitMode::Timeout(PICKS_UP)) {
        // Or it could say that everything was stopped when nothing was, and
        // read which files are sent.
        Ok(stream) if owner::is_ours(stream.as_handle()) => Ok(Some(stream)),
        Ok(_) => Err(foreign()),
        Err(error) if error.raw_os_error() == Some(FILE_NOT_FOUND) => Ok(None),
        Err(error) if error.raw_os_error() == Some(ACCESS_DENIED) => Err(foreign()),
        Err(error) => Err(error),
    }
}

fn foreign() -> io::Error {
    io::Error::other(
        "another account on this PC, or a farhand started as administrator, holds its name. Sign \
         that account out, or restart the PC",
    )
}

impl Instance {
    /// `None` when another farhand already runs.
    pub fn claim() -> Result<Option<Self>, String> {
        let odd = |error: io::Error| format!("farhand's own channel can't be opened: {error}");
        for _ in 0..TRIES {
            // Making the pipe fails too when there is one, but Wine lets two
            // programs make it.
            match call() {
                Ok(Some(_)) => return Ok(None),
                Ok(None) => {}
                Err(error) => return Err(odd(error)),
            }
            // Full access for the account that made it, and an entry for
            // nobody else. Callers over the network are refused by default.
            // What an administrator's program makes would belong to all
            // administrators, and this account's other programs couldn't
            // call it.
            let account = owner::account().ok_or("Windows doesn't say whose account this is.")?;
            let owner_only = U16CString::from_str(format!("O:{account}D:P(A;;GA;;;OW)"))
                .map_err(|error| error.to_string())
                .and_then(|text| SecurityDescriptor::deserialize(&text).map_err(odd))?;
            let made = PipeListenerOptions::new()
                .path(path())
                .security_descriptor(Some(owner_only))
                .create_duplex::<pipe_mode::Bytes>();
            match made {
                Ok(pipe) => {
                    return Ok(Some(Self {
                        pipe: RefCell::new(Some(pipe)),
                    }));
                }
                // Another one was made since, by a farhand that starts at the
                // same moment or by a stranger. The next look tells which.
                Err(error) if matches!(error.raw_os_error(), Some(ACCESS_DENIED | PIPE_BUSY)) => {
                    thread::sleep(BUSY);
                }
                Err(error) => return Err(odd(error)),
            }
        }
        Err(foreign().to_string())
    }

    /// Answers other farhands from now on.
    pub fn listen(&self, handler: Handler) -> io::Result<()> {
        let Some(pipe) = self.pipe.take() else {
            return Ok(());
        };
        let handler = Arc::new(handler);
        thread::Builder::new()
            .name("farhand-control".into())
            .spawn(move || {
                for stream in pipe.incoming().flatten() {
                    // Pipes have no time limit, so a caller that says nothing
                    // gets a thread of its own to wait on.
                    let handler = Arc::clone(&handler);
                    let _ = thread::Builder::new().spawn(move || serve(&stream, &handler));
                }
            })?;
        Ok(())
    }
}

/// Asks the farhand that runs. `None` when there is none.
pub fn ask(request: &Request) -> Result<Option<Answer>, String> {
    match call() {
        Ok(Some(stream)) => talk(&stream, request).map(Some),
        Ok(None) => Ok(None),
        Err(error) => Err(format!("The running farhand can't be reached: {error}")),
    }
}
