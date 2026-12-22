//! One farhand runs for each person. Later ones hand it what they were asked
//! to do, over a channel only that person's account can open.

use std::io::{Read, Write};
use std::path::PathBuf;

use farhand_proto::{read_frame, write_frame};
use serde::{Deserialize, Serialize};

#[cfg(unix)]
#[path = "unix.rs"]
mod channel;
#[cfg(windows)]
#[path = "windows.rs"]
mod channel;

pub use channel::{Instance, ask};

/// Room for a long list of files.
const LIMIT: usize = 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Request {
    /// Bring the window up.
    Show,
    Stop,
    Status,
    /// The whole ids, which a relay's list needs.
    Ids,
    Wake {
        device: String,
    },
    Connect {
        device: String,
    },
    Send {
        device: String,
        paths: Vec<PathBuf>,
    },
    /// End the app, as its own button does. For whoever installs a new one.
    Quit,
}

/// In words for people, and whether it worked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Answer {
    pub ok: bool,
    pub text: String,
}

impl Answer {
    pub fn yes(text: impl Into<String>) -> Self {
        Self {
            ok: true,
            text: text.into(),
        }
    }

    pub fn no(text: impl Into<String>) -> Self {
        Self {
            ok: false,
            text: text.into(),
        }
    }
}

/// Called for each request, on the channel's own thread. It may wait.
pub type Handler = Box<dyn Fn(Request) -> Answer + Send + Sync>;

/// One caller, one question, one answer. Whatever else comes is dropped.
fn serve(mut stream: impl Read + Write, handler: &Handler) {
    let answer = match read_frame::<Request>(&mut stream, LIMIT) {
        Ok(request) => handler(request),
        Err(error) => Answer::no(format!("The running farhand didn't understand: {error}")),
    };
    // A caller that has gone needs no answer.
    let _ = write_frame(&mut stream, &answer, LIMIT);
    let _ = stream.flush();
}

fn talk(mut stream: impl Read + Write, request: &Request) -> Result<Answer, String> {
    let odd = |error: farhand_proto::FrameError| {
        format!("The running farhand didn't answer: {error}. Close it and try again.")
    };
    write_frame(&mut stream, request, LIMIT).map_err(odd)?;
    stream
        .flush()
        .map_err(|error| format!("The running farhand went away: {error}"))?;
    read_frame(&mut stream, LIMIT).map_err(odd)
}

/// The one device a person means by a name: the whole name in any case, or
/// the start of exactly one.
pub fn find<'a, T>(
    devices: &'a [T],
    name: impl Fn(&T) -> &str,
    said: &str,
) -> Result<&'a T, String> {
    let said = said.trim().to_lowercase();
    let is = |device: &&T| name(device).to_lowercase() == said;
    let starts = |device: &&T| name(device).to_lowercase().starts_with(&said);
    let whole: Vec<&T> = devices.iter().filter(is).collect();
    let found = if whole.is_empty() {
        devices.iter().filter(starts).collect()
    } else {
        whole
    };
    match found.as_slice() {
        [one] => Ok(one),
        [] => Err(format!("No paired device is called \"{said}\".")),
        many => {
            let names: Vec<&str> = many.iter().map(|device| name(device)).collect();
            Err(format!("More than one device fits: {}.", names.join(", ")))
        }
    }
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
