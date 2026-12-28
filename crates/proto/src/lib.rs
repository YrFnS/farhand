//! What farhand devices say to each other. Types and bytes only: no sockets,
//! no files, no operating system.
//!
//! A change to a type here is a change to the wire. Bump [`PROTOCOL`] with it,
//! because two devices only talk when their versions match.

mod clipboard;
mod control;
mod device;
mod file;
mod folder;
mod frame;
mod input;
mod keys;
mod media;
mod pointer;
mod reach;

pub use clipboard::ClipboardContent;
pub use control::{EndReason, HostMessage, PowerAct, StreamKind, ViewerMessage};
pub use device::{
    DeviceId, DeviceInfo, ParseDeviceIdError, Platform, Rights, Screen, ScreenId, ScreenShape,
};
pub use file::{CopiedFile, CopiedFiles, FileAnswer, FileOffer, FileOutcome};
pub use folder::{FolderAnswer, FolderAsk, FolderEntry};
pub use frame::{FrameError, MAX_MESSAGE, decode, encode, read_frame, write_frame};
pub use input::{InputEvent, PointerButton, SystemKey, TouchPhase};
pub use keys::Key;
pub use media::{AudioParams, Codec, PacketHeader, VideoParams, VideoRequest};
pub use pointer::{PointerLook, PointerPicture};
pub use reach::{MacAddress, Reach, WakeTarget};

/// Raised with every change to a message.
pub const PROTOCOL: u16 = 8;

/// The name a control session is asked for by. A device answers it only to a
/// key it is paired with.
pub const ALPN_SESSION: &[u8] = b"farhand/session/1";

/// The name pairing is asked for by. A device answers it only while its owner
/// has pairing open.
pub const ALPN_PAIR: &[u8] = b"farhand/pair/1";

/// The name a knock is asked for by, which only shows where a device can be
/// called back. A device answers it only to a key it is paired with. An older
/// farhand doesn't know it and hangs up.
pub const ALPN_KNOCK: &[u8] = b"farhand/knock/1";

#[cfg(test)]
mod hostile_tests;
