//! Which of the two farhands a node is. What differs is decided here.

use farhand_proto::{ALPN_KNOCK, ALPN_PAIR, ALPN_SESSION, Rights};

use crate::Settings;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    /// A person's own device: it pairs, looks at others and is looked at.
    Device,
    /// A PC before anyone has signed in. See [`crate::Door`].
    Door,
}

/// All that a door ever lets a device do. Nobody is there to say yes, so that
/// was done when the device was put on the list.
const AT_A_DOOR: Rights = Rights {
    view: true,
    control: true,
    unattended: true,
    ..Rights::NONE
};

impl Kind {
    /// What a caller may come for. With anything else the handshake fails.
    pub(crate) fn alpns(self) -> Vec<Vec<u8>> {
        let all: &[&[u8]] = match self {
            Self::Device => &[ALPN_SESSION, ALPN_PAIR, ALPN_KNOCK],
            Self::Door => &[ALPN_SESSION, ALPN_KNOCK],
        };
        all.iter().map(|alpn| alpn.to_vec()).collect()
    }

    /// The file with the devices that may come in. A door has a name of its
    /// own for it, so that a list of paired devices never opens one.
    pub(crate) fn list(self) -> &'static str {
        match self {
            Self::Device => "devices.json",
            Self::Door => "allowed.json",
        }
    }

    pub(crate) fn list_was_damaged(self) -> &'static str {
        match self {
            Self::Device => {
                "The list of paired devices was damaged, so every device has to pair again."
            }
            Self::Door => {
                "The list of devices that may use this PC before anyone has signed in was \
                 damaged, so each has to be allowed again."
            }
        }
    }

    /// What a device may do that was just put on the list.
    pub(crate) fn first_rights(self, settings: &Settings) -> Rights {
        match self {
            Self::Device => settings.new_device_rights,
            Self::Door => AT_A_DOOR,
        }
    }

    /// The most that an entry of the list can give, whatever the file says.
    pub(crate) fn most(self) -> Rights {
        match self {
            Self::Device => Rights::ALL,
            Self::Door => AT_A_DOOR,
        }
    }
}
