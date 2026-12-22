use std::fmt;
use std::net::Ipv4Addr;

use serde::{Deserialize, Serialize};

/// How to find a device that is away, and how to wake it. Each device tells
/// the ones it is paired with, when they pair and in each session, so nobody
/// else has to be asked.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reach {
    /// The relays it waits at.
    pub relays: Vec<String>,
    /// Its network cards that can wake it. None for a phone.
    pub wake: Vec<WakeTarget>,
}

/// One network card of a sleeping device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WakeTarget {
    pub mac: MacAddress,
    /// What reaches everyone on the networks the card is in.
    pub broadcast: Vec<Ipv4Addr>,
}

/// A network card's own address.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct MacAddress(pub [u8; 6]);

impl MacAddress {
    /// Whether one card can have it: not nothing, and not an address for
    /// many.
    pub fn is_of_one_card(self) -> bool {
        self.0 != [0; 6] && self.0[0] & 1 == 0
    }
}

impl fmt::Display for MacAddress {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [a, b, c, d, e, g] = self.0;
        write!(f, "{a:02x}:{b:02x}:{c:02x}:{d:02x}:{e:02x}:{g:02x}")
    }
}
