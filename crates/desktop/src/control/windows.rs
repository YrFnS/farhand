use std::cell::RefCell;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::sync::Arc;
use std::thread;

use interprocess::os::windows::named_pipe::{
    DuplexPipeStream, PipeListener, PipeListenerOptions, pipe_mode,
};
use interprocess::os::windows::security_descriptor::SecurityDescriptor;
use widestring::u16cstr;

use super::{Answer, Handler, Request, serve, talk};

type Listener = PipeListener<pipe_mode::Bytes, pipe_mode::Bytes>;

/// Held by the farhand that runs: only the first can make the pipe.
pub struct Instance {
    pipe: RefCell<Option<Listener>>,
}

const FILE_NOT_FOUND: i32 = 2;
const ACCESS_DENIED: i32 = 5;
const PIPE_BUSY: i32 = 231;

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

impl Instance {
    /// `None` when another farhand already runs.
    pub fn claim() -> Result<Option<Self>, String> {
        let odd = |error: io::Error| format!("farhand's own channel can't be opened: {error}");
        // Making the pipe fails too when there is one, but Wine lets two
        // programs make it.
        if DuplexPipeStream::<pipe_mode::Bytes>::connect_by_path(path()).is_ok() {
            return Ok(None);
        }
        // Full access for the account that made it, and an entry for nobody
        // else. Callers over the network are refused by default.
        let owner_only =
            SecurityDescriptor::deserialize(u16cstr!("D:P(A;;GA;;;OW)")).map_err(odd)?;
        let made = PipeListenerOptions::new()
            .path(path())
            .security_descriptor(Some(owner_only))
            .create_duplex::<pipe_mode::Bytes>();
        match made {
            Ok(pipe) => Ok(Some(Self {
                pipe: RefCell::new(Some(pipe)),
            })),
            Err(error) if matches!(error.raw_os_error(), Some(ACCESS_DENIED | PIPE_BUSY)) => {
                Ok(None)
            }
            Err(error) => Err(odd(error)),
        }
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
    match DuplexPipeStream::<pipe_mode::Bytes>::connect_by_path(path()) {
        Ok(stream) => talk(&stream, request).map(Some),
        Err(error) if error.raw_os_error() == Some(FILE_NOT_FOUND) => Ok(None),
        Err(error) => Err(format!("The running farhand can't be reached: {error}")),
    }
}
