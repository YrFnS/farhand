//! Everything farhand does that is the same on every device: its identity,
//! pairing, the network, sessions, the clipboard's and the files' rules. No
//! operating system code and no `unsafe`; the system comes in through
//! `farhand-platform`.
//!
//! An app makes one [`Node`] and keeps it. Calls return at once. What comes
//! of them arrives later through [`Events`] and [`ViewerEvents`].
#![forbid(unsafe_code)]

mod api;
#[allow(dead_code, reason = "the session's streams call it")]
mod clipboard;
mod error;
#[allow(dead_code, unused_imports, reason = "the session's streams call it")]
mod files;
mod node;
mod settings;

pub use api::{
    ApprovalId, Direction, Event, Events, NearbyDevice, PairedDevice, PairingOffer, Role,
    SessionId, SessionStatus, Stats, TransferId, TransferState, TransferStatus, ViewerEvents,
};
pub use error::{Error, Result};
pub use node::{Node, NodeConfig, Viewer};
pub use settings::{RelayMode, Settings};
