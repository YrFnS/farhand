//! Everything farhand does that is the same on every device: its identity,
//! pairing, the network, sessions, the clipboard's and the files' rules. No
//! operating system code and no `unsafe`; the system comes in through
//! `farhand-platform`.
//!
//! An app makes one [`Node`] and keeps it, or a [`Door`] for a PC that nobody
//! has signed in to. Calls return at once. What comes of them arrives later
//! through [`Events`] and [`ViewerEvents`].
#![forbid(unsafe_code)]

mod accept;
mod addresses;
mod api;
mod audio;
mod clipboard;
mod clock;
mod congestion;
mod copy;
mod dark_screen;
mod disk;
mod door;
mod endpoint;
mod error;
mod events;
mod files;
mod folders;
mod gate;
mod guard;
mod identity;
mod input;
mod kind;
mod knock;
mod line;
mod nearby;
mod node;
mod own_screen;
mod pairing;
mod reach;
mod relays;
mod round_trip;
mod running;
mod session;
mod settings;
mod settings_check;
mod shared;
mod stats;
mod store;
mod sync;
#[cfg(test)]
mod tests;
mod transfers;
mod util;
mod video;
mod viewer;
mod wake;
mod wanted;
mod wire;

pub use api::{
    ApprovalId, Direction, Event, Events, NearbyDevice, PairedDevice, PairingOffer, Rates, Role,
    SessionId, SessionStatus, Stats, TransferId, TransferState, TransferStatus, ViewerEvents,
};
pub use door::Door;
pub use error::{Error, Result};
pub use files::Files;
pub use folders::{Browser, Folder};
pub use node::{Node, NodeConfig};
pub use settings::{RelayMode, Settings};
pub use viewer::Viewer;
