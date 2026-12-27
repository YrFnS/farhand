use serde::{Deserialize, Serialize};

/// Opens a file's stream. The bytes follow once the other side answers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileOffer {
    /// Picked by the sender, the same when it tries again after a break.
    pub transfer: [u8; 16],
    /// Where it goes under the receiver's folder: names separated by `/`.
    /// The receiver checks every part and never leaves its folder.
    pub path: String,
    pub size: u64,
    /// BLAKE3 of the whole file.
    pub hash: [u8; 32],
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum FileAnswer {
    /// Send from here. It is more than 0 when part of it already arrived.
    From(u64),
    /// The same file is already here.
    Have,
    Refused,
    NoSpace,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum FileOutcome {
    Saved,
    /// The bytes don't match the hash. Nothing was kept.
    Damaged,
    Failed(String),
}

/// Files that someone copied, to be pasted on the other device. The bytes of
/// each follow, one after the other.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CopiedFiles(pub Vec<CopiedFile>);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CopiedFile {
    /// As in a [`FileOffer`].
    pub path: String,
    pub size: u64,
}
