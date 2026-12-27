//! Looking through another device's files, and fetching some. Whoever is
//! looked at guards itself: it checks the right and every path, and the
//! files that are fetched leave as its own transfers.

mod browser;
mod disk;
mod serve;

pub use browser::{Browser, Folder};
pub(crate) use serve::serve;

/// Lists at a time in each direction of a connection.
pub(crate) const STREAMS: u32 = 1;

/// What is shown of one folder.
const MOST_ENTRIES: usize = 10_000;
