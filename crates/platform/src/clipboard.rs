use std::path::PathBuf;

use farhand_proto::ClipboardContent;

use crate::{Error, Result};

/// What someone copied.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Copied {
    Content(ClipboardContent),
    /// Files and folders, as a file manager copies them.
    Files(Vec<PathBuf>),
}

pub type OnClipboard = Box<dyn Fn(Copied) + Send + Sync>;

pub trait Clipboard: Send + Sync {
    /// Calls `on_change` for each copy made on this device from now on, from
    /// any thread. A later call replaces the function. What `set` puts there
    /// may be reported too: the core knows its own and doesn't send it back.
    ///
    /// What a program marks as secret, as password managers do, is never
    /// reported.
    fn watch(&self, on_change: OnClipboard) -> Result<()>;

    fn set(&self, content: &ClipboardContent) -> Result<()>;

    /// Offers files and folders for pasting. They stay where they are until
    /// something else has been copied twice.
    fn set_files(&self, _files: &[PathBuf]) -> Result<()> {
        Err(Error::Unsupported("this device can't paste files".into()))
    }
}
