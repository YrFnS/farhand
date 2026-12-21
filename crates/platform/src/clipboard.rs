use farhand_proto::ClipboardContent;

use crate::Result;

pub type OnClipboard = Box<dyn Fn(ClipboardContent) + Send + Sync>;

pub trait Clipboard: Send + Sync {
    /// Calls `on_change` for each copy made on this device from now on, from
    /// any thread. A later call replaces the function. What `set` puts there
    /// may be reported too: the core knows its own and doesn't send it back.
    ///
    /// What a program marks as secret, as password managers do, is never
    /// reported.
    fn watch(&self, on_change: OnClipboard) -> Result<()>;

    fn set(&self, content: &ClipboardContent) -> Result<()>;
}
