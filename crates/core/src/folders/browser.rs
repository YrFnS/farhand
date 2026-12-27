use std::sync::{Arc, Weak};
use std::time::Duration;

use farhand_proto::{DeviceId, FolderAnswer, FolderAsk, FolderEntry, FrameError, StreamKind};
use iroh::endpoint::RecvStream;
use tokio::runtime::Handle;
use tokio::sync::Mutex;

use super::{MOST_BYTES, MOST_ENTRIES, size};
use crate::session::Session;
use crate::session::errand::connection;
use crate::session::handle::ViewerHandle;
use crate::shared::Shared;
use crate::transfers::linger;
use crate::util::clean_line;
use crate::wire::{open_bi, read_message, write_message};
use crate::{Error, Result};

/// Someone there may have to say yes first.
const TIME: Duration = Duration::from_secs(90);

const NOT_ALLOWED: &str = "This device may not look through the files there. Someone at that \
                           device has to allow it, among what this one may do.";

/// Longer than any name, and a line on a screen.
const MOST_SHOWN: usize = 255;

/// A folder on another device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Folder {
    /// Empty for the places that everything else is in.
    pub path: String,
    /// What [`Browser::list`] takes to go up. `None` at the places.
    pub parent: Option<String>,
    /// Folders first.
    pub entries: Vec<FolderEntry>,
    /// There is more in it than this.
    pub cut: bool,
}

/// Looks through the files of another device. It opens a connection when
/// there is none, and keeps it until this is dropped and the files that were
/// fetched are here. Its calls wait for the other device: they aren't for a
/// thread that draws.
pub struct Browser {
    shared: Weak<Shared>,
    runtime: Handle,
    device: DeviceId,
    own: Arc<Mutex<Option<Arc<ViewerHandle>>>>,
}

impl Browser {
    pub(crate) fn new(shared: &Arc<Shared>, device: DeviceId) -> Self {
        Self {
            shared: Arc::downgrade(shared),
            runtime: shared.runtime.clone(),
            device,
            own: Arc::default(),
        }
    }

    /// What is in a folder there. An empty path is where to start.
    pub fn list(&self, path: &str) -> Result<Folder> {
        let ask = FolderAsk::List(String::from(path));
        self.ask(ask, folder)
    }

    /// Fetches files, and folders with all that is in them, by the paths in
    /// a [`Folder`]. They arrive like files that a person there sent, and
    /// this says how many will.
    pub fn fetch(&self, paths: Vec<String>) -> Result<u32> {
        self.ask(FolderAsk::Fetch(paths), async |recv| {
            match read_message(recv).await.map_err(broke_off)? {
                FolderAnswer::Coming(count) => Ok(Some(count)),
                FolderAnswer::NotAllowed => Ok(None),
                FolderAnswer::Refused(reason) => Err(refused(&reason)),
                FolderAnswer::Folder { .. }
                | FolderAnswer::Entries(_)
                | FolderAnswer::End { .. } => Err(nonsense()),
            }
        })
    }

    fn ask<T>(
        &self,
        ask: FolderAsk,
        read: impl AsyncFnOnce(&mut RecvStream) -> Result<Option<T>>,
    ) -> Result<T> {
        let shared = self.shared.upgrade().ok_or(Error::Ended)?;
        let asking = async {
            let mut own = self.own.lock().await;
            let session = connection(&shared, self.device, &mut own, None)
                .await
                .map_err(|reason| Error::Refused(String::from(reason)))?;
            if matches!(ask, FolderAsk::Fetch(_)) {
                may_arrive(&shared, &session)?;
            }
            let (mut send, mut recv) = open_bi(&session.conn, StreamKind::Folder)
                .await
                .map_err(broke_off)?;
            write_message(&mut send, &ask).await.map_err(broke_off)?;
            if let Some(answer) = read(&mut recv).await? {
                return Ok(answer);
            }
            // An open connection can hold control, and while it does nobody
            // there may give this device the right that it lacks.
            if let Some(own) = own.take() {
                if *session.files.borrow() == 0 {
                    // At once, or the next question would still go over it.
                    own.end();
                } else {
                    shared.spawn(let_go(own));
                }
            }
            Err(Error::Refused(String::from(NOT_ALLOWED)))
        };
        self.runtime.block_on(async {
            tokio::time::timeout(TIME, asking)
                .await
                .unwrap_or_else(|_| Err(Error::Network(String::from("no answer came in time"))))
        })
    }
}

impl Drop for Browser {
    fn drop(&mut self) {
        let Some(shared) = self.shared.upgrade() else {
            return;
        };
        let own = Arc::clone(&self.own);
        shared.spawn(async move {
            if let Some(own) = own.lock().await.take() {
                let_go(own).await;
            }
        });
    }
}

/// Ends the connection once the files that were fetched are here.
async fn let_go(own: Arc<ViewerHandle>) {
    linger(&own).await;
    own.end();
}

/// The other device sends what was asked for, and this one has to let it.
fn may_arrive(shared: &Shared, session: &Session) -> Result<()> {
    if !session.rights.borrow().files {
        return Err(Error::Refused(String::from(
            "That device may not send files here. Allow it first, among what it may do here.",
        )));
    }
    if shared.store.settings().download_dir.as_os_str().is_empty() {
        return Err(Error::File(String::from(
            "There is no folder for received files. Pick one in the settings.",
        )));
    }
    Ok(())
}

/// `None` when it isn't allowed.
async fn folder(recv: &mut RecvStream) -> Result<Option<Folder>> {
    let mut found: Option<Folder> = None;
    let mut bytes = 0;
    loop {
        let answer = read_message(recv).await.map_err(broke_off)?;
        match (answer, &mut found) {
            (FolderAnswer::Folder { path, parent }, None) => {
                found = Some(Folder {
                    path,
                    parent,
                    entries: Vec::new(),
                    cut: false,
                });
            }
            (FolderAnswer::Entries(entries), Some(folder)) => {
                bytes += entries.iter().map(size).sum::<usize>();
                if entries.is_empty()
                    || folder.entries.len() + entries.len() > MOST_ENTRIES
                    || bytes > MOST_BYTES
                {
                    return Err(nonsense());
                }
                folder.entries.extend(entries.into_iter().map(clean));
            }
            (FolderAnswer::End { cut }, Some(_)) => {
                let folder = found.take().ok_or_else(nonsense)?;
                return Ok(Some(Folder { cut, ..folder }));
            }
            (FolderAnswer::NotAllowed, None) => return Ok(None),
            (FolderAnswer::Refused(reason), _) => return Err(refused(&reason)),
            (
                FolderAnswer::Folder { .. }
                | FolderAnswer::Entries(_)
                | FolderAnswer::End { .. }
                | FolderAnswer::Coming(_)
                | FolderAnswer::NotAllowed,
                _,
            ) => return Err(nonsense()),
        }
    }
}

/// The name is for people. The path goes back as it came.
fn clean(entry: FolderEntry) -> FolderEntry {
    FolderEntry {
        name: clean_line(&entry.name, MOST_SHOWN),
        ..entry
    }
}

fn refused(reason: &str) -> Error {
    Error::Refused(clean_line(reason, 500))
}

fn nonsense() -> Error {
    Error::Network(String::from(
        "the other device gave an answer that makes no sense",
    ))
}

fn broke_off(error: FrameError) -> Error {
    match error {
        FrameError::TooLarge(_) => Error::File(String::from(
            "That is too much at once. Pick the folder instead.",
        )),
        FrameError::Io(_) | FrameError::Malformed(_) => {
            Error::Network(String::from("the connection ended before the answer came"))
        }
    }
}
