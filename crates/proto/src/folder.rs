use serde::{Deserialize, Serialize};

/// What a device that may browse asks for. Looking and fetching are all there
/// is: nothing here changes a file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum FolderAsk {
    /// A folder by its path there. An empty one stands for the places that
    /// everything else is in, such as the disks.
    List(String),
    /// Files and folders by their paths. They come like files that a person
    /// there sent.
    Fetch(Vec<String>),
}

/// A list is one `Folder`, its `Entries` in as many messages as it takes, and
/// the `End`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum FolderAnswer {
    Folder {
        path: String,
        /// The folder around it, or an empty path for the places. `None` for
        /// the places themselves.
        parent: Option<String>,
    },
    Entries(Vec<FolderEntry>),
    End {
        /// There is more in the folder than was sent.
        cut: bool,
    },
    /// So many files are in line now.
    Coming(u32),
    /// In words for people.
    Refused(String),
    /// The device that asks lacks the right to browse.
    NotAllowed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FolderEntry {
    pub name: String,
    pub path: String,
    pub folder: bool,
    /// In bytes. 0 for a folder.
    pub size: u64,
}
